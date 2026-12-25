//! `T max = fn<T: Ord>(T a, b) { ... }`: a function that is compiled once for each group of types
//! that it is called with.
//!
//! ```text
//! int f = fn<T>(T: Eq a, b)         `a` and `b` have the same type, which satisfies `Eq`
//! int f = fn<T, U>(T: Eq a, U: Eq b)      two types, the same concept
//! T   f = fn<T: Eq && Ord>(T* list, ulong n)
//! ```
//!
//! The parameters are normal types with `T` in them, so what `T` is comes from the arguments.
//! Inside the body `T` is that type and nothing else: methods are direct calls, operators work, and
//! a value of any size (a float, a tuple) can go in. There is no table of functions at run time.

use crate::compiler::{
    abi,
    codegen::Codegen,
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    panic,
    patterns::{
        expressions::{self, Expr},
        lambda::{self, Modifiers},
        types::{self, Base, CarlaType, ANY_DIM},
    },
    probe::{self, What},
    scanner::{
        BinOP::{Greater, Less},
        Keywords::Fn,
        PBB::{Brace, Paren},
        Token,
        TokenKind::{And, BinaryOperator, Colon, Comma, Identifier, Keyword, Semi, Sign, Walrus},
    },
    symbols::{
        Symbol::{self, BType},
        Symbols,
    },
    visitor,
};
use crate::morgana::{self, MorganaType};

/// How many versions of generic functions a program can have. A function that calls itself with a
/// bigger type each time would never end.
const LIMIT: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub struct GenericFn {
    pub base: String,
    /// The type parameters and the concepts of each one.
    pub vars: Vec<(String, Vec<String>)>,
    pub params: Vec<(String, CarlaType)>,
    pub ret: CarlaType,
    pub modifiers: Modifiers,
    pub body: Vec<Context>,
    namespace: Vec<String>,
    at: probe::Loc,
}

/// A version that was called and still has to be compiled.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    symbol: String,
    vars: Vec<(String, CarlaType)>,
    params: Vec<(String, CarlaType)>,
    ret: CarlaType,
    modifiers: Modifiers,
    body: Vec<Context>,
    namespace: Vec<String>,
}

impl Instance {
    pub fn ret(&self) -> &CarlaType {
        &self.ret
    }
}

/// The type `T` while nobody knows what it is.
pub fn placeholder(name: &str) -> CarlaType {
    CarlaType {
        base: Some(Base { id: name.to_string(), symbol: BType(MorganaType::Void) }),
        ..Default::default()
    }
}

fn common(ctx: Option<&Context>) -> Option<&Token> {
    match ctx {
        Some(Common(token)) => Some(token),
        _ => None,
    }
}

/// With the iterator after the first token of a declaration: how far the `<` of `= fn<` is.
fn find(iterator: &ContextIterator<'_>) -> Option<usize> {
    let mut i = 0;
    loop {
        match iterator.peek_nth(i)? {
            Common(t) if t.kind == Sign => break,
            Common(t) if matches!(t.kind, Semi | Walrus) => return None,
            Block(Brace, _) => return None,
            _ => i += 1,
        }
    }
    let is = |n: usize, f: &dyn std::ops::Fn(&Token) -> bool| common(iterator.peek_nth(n)).is_some_and(f);
    (is(i + 1, &|t| t.kind == Keyword(Fn)) && is(i + 2, &|t| t.kind == BinaryOperator(Less)))
        .then_some(i + 2)
}

pub fn follows(iterator: &ContextIterator<'_>) -> bool {
    find(iterator).is_some()
}

/// `Eq && Ord`, after the `:`.
fn concepts(it: &mut ContextIterator<'_>) -> Result<Vec<String>, String> {
    let mut names = vec![];
    loop {
        match common(it.next()).map(|t| &t.kind) {
            Some(Identifier(name)) => names.push(name.clone()),
            _ => return Err("Expected the name of a concept after `:`".into()),
        }
        if !matches!(common(it.peek()), Some(t) if t.kind == And) {
            return Ok(names);
        }
        it.next();
    }
}

fn colon(it: &mut ContextIterator<'_>) -> bool {
    let found = matches!(common(it.peek()), Some(t) if t.kind == Colon);
    if found {
        it.next();
    }
    found
}

/// The `T, U: Eq` of `fn<T, U: Eq>`, after the `<`.
fn type_params(it: &mut ContextIterator<'_>) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut vars: Vec<(String, Vec<String>)> = vec![];
    loop {
        let Some(Identifier(name)) = common(it.next()).map(|t| &t.kind) else {
            return Err("Expected the name of a type parameter in `fn<...>`".into());
        };
        if vars.iter().any(|(v, _)| v == name) {
            return Err(format!("the type parameter `{name}` is there twice"));
        }
        let needs = if colon(it) { concepts(it)? } else { vec![] };
        vars.push((name.clone(), needs));

        match common(it.next()).map(|t| &t.kind) {
            Some(Comma) => continue,
            Some(BinaryOperator(Greater)) => return Ok(vars),
            _ => return Err("Expected `,` or `>` in `fn<...>`".into()),
        }
    }
}

fn mentions(ty: &CarlaType, var: &str) -> bool {
    ty.tuple.iter().any(|t| mentions(t, var)) || ty.tuple.is_empty() && ty.base_id() == Some(var)
}

fn parameters(
    body: &[Context],
    vars: &mut [(String, Vec<String>)],
    syms: &mut Symbols,
) -> Result<Vec<(String, CarlaType)>, String> {
    let mut it = ContextIterator::new(body, 0);
    let mut params: Vec<(String, CarlaType)> = vec![];

    while let Some(first) = it.next() {
        let Common(first) = first else {
            return Err("Expected the type of a parameter in `fn<...>(...)`".into());
        };

        let backup = it.position();
        let (name, ty) = match types::work(first, syms, &mut it) {
            Ok(Node::InternalType(ty)) => {
                if colon(&mut it) {
                    let var = ty.base_id().filter(|_| ty.tuple.is_empty()).map(str::to_string);
                    let Some((_, needs)) =
                        vars.iter_mut().find(|(v, _)| Some(v) == var.as_ref())
                    else {
                        return Err(format!(
                            "`{}` isn't a type parameter, so it can't have a concept",
                            ty.to_string()
                        ));
                    };
                    for name in concepts(&mut it)? {
                        if !needs.contains(&name) {
                            needs.push(name);
                        }
                    }
                }
                match common(it.next()) {
                    Some(t @ Token { kind: Identifier(name), .. }) => {
                        probe::declare(What::Parameter, t, Some(&ty), syms);
                        (name.clone(), ty)
                    }
                    _ => return Err("Expected the name of a parameter in `fn<...>(...)`".into()),
                }
            }
            // `T a, b`: `b` has the type of `a`
            error => match (&first.kind, params.last()) {
                (Identifier(name), Some((_, ty))) => {
                    it.def(backup);
                    (name.clone(), ty.clone())
                }
                _ => return Err(error.err().unwrap_or("Expected a type".into())),
            },
        };

        if params.iter().any(|(n, _)| *n == name) {
            return Err(format!("Duplicated parameter '{name}'"));
        }
        params.push((name, ty));

        match common(it.next()).map(|t| &t.kind) {
            Some(Comma) => {}
            None if it.remaining() == 0 => {}
            _ => return Err("Expected `,` between parameters in `fn<...>(...)`".into()),
        }
    }
    Ok(params)
}

/// `RET name = fn<...>(...) { ... }`. `token` is the first one of `RET`.
pub fn declare(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    if syms.extending().is_some() {
        return Err("a method can't have type parameters: write it as a function".into());
    }
    if syms.exporting() {
        return Err("a function with type parameters has no symbol of its own to `export`".into());
    }

    let at = find(iterator).ok_or("Expected `= fn<...>`")?;
    let start = iterator.position();
    iterator.def(start + at + 1);
    let mut vars = type_params(iterator)?;
    let after = iterator.position();
    iterator.def(start);

    let bound = vars.iter().map(|(v, _)| (v.clone(), placeholder(v))).collect();
    let before = syms.set_type_vars(bound);
    let header = (|| {
        let Node::InternalType(ret) = types::work(token, syms, iterator)? else { unreachable!() };
        let Some(name) = common(iterator.next()) else {
            return Err("A identifier is needed in a declaration".into());
        };
        if !matches!(common(iterator.peek()), Some(t) if t.kind == Sign) {
            return Err("Expected `=` after the name of the function".to_string());
        }
        iterator.def(after);
        let Some(Block(Paren, body)) = iterator.next() else {
            return Err("Expected `(...)` after `fn<...>`".into());
        };
        Ok((ret, name, parameters(body, &mut vars, syms)?))
    })();
    syms.set_type_vars(before);
    let (ret, token, params) = header?;

    let Identifier(name) = &token.kind else {
        return Err("A identifier is needed in a declaration".into());
    };
    for (var, _) in &vars {
        if !params.iter().any(|(_, ty)| mentions(ty, var)) {
            return Err(format!(
                "no parameter of `{name}` has the type `{var}`, so a call can't say what it is"
            ));
        }
    }

    let modifiers = lambda::modifiers(iterator)?;
    let Some(Block(Brace, body)) = iterator.next() else {
        return Err("Expected `{ ... }` body for `fn<...>`".into());
    };

    let base = syms.real_name(&abi::sym_name_by_abi(syms, name));
    match syms.lookup(&base) {
        None => syms.push(&base, Symbol::Variable(Some(Box::new(ret.clone())), true, true)),
        Some(Symbol::Variable(_, _, true) | Symbol::UnfoldFunction(..)) => {}
        Some(_) => return Err(format!("{name} is already known")),
    }
    if probe::on() {
        let params: Vec<_> = params.iter().map(|(n, t)| format!("{} {n}", t.to_string())).collect();
        probe::declare(What::Function, token, Some(&ret), syms);
        probe::last(|d| d.params = params.join(", "));
    }

    let namespace = syms.namespace_path().to_vec();
    let generic = GenericFn { base, vars, params, ret, modifiers, body: body.clone(), namespace, at: token.into() };
    syms.define_generic(generic)?;
    Ok(Node::Nop)
}

impl GenericFn {
    pub fn same_place(&self, other: &Self) -> bool {
        self.at == other.at && self.base == other.base
    }

    fn describe(&self, label: &str) -> String {
        let vars: Vec<_> = self
            .vars
            .iter()
            .map(|(v, needs)| match needs.is_empty() {
                true => v.clone(),
                false => format!("{v}: {}", needs.join(" && ")),
            })
            .collect();
        let params: Vec<_> = self.params.iter().map(|(_, t)| t.to_string()).collect();
        format!("{label}<{}>({})", vars.join(", "), params.join(", "))
    }
}

/// `ty` with what is known of its type parameters.
pub fn substitute(ty: &CarlaType, bound: &[(String, CarlaType)]) -> CarlaType {
    if !ty.tuple.is_empty() {
        let mut out = ty.clone();
        out.tuple = ty.tuple.iter().map(|t| substitute(t, bound)).collect();
        return out;
    }
    match bound.iter().find(|(v, _)| ty.base_id() == Some(v)) {
        Some((_, real)) => {
            let mut out = real.clone();
            out.dim = [&ty.dim[..], &real.dim[..]].concat();
            out.levels += ty.levels;
            out
        }
        None => ty.clone(),
    }
}

/// Finds out what the type parameters of `param` are when it receives a `given`.
fn unify(
    param: &CarlaType,
    given: &CarlaType,
    vars: &[(String, Vec<String>)],
    bound: &mut Vec<(String, CarlaType)>,
) -> Result<(), String> {
    let differ = |want: &CarlaType| {
        Err(format!("expected `{}`, got `{}`", want.to_string(), given.to_string()))
    };

    if !param.tuple.is_empty() {
        let items = match given.levels == param.levels && given.dim == param.dim {
            true => CarlaType { levels: 0, dim: vec![], ..given.clone() },
            false => return differ(param),
        };
        return match items.tuple_items() {
            Some(items) if items.len() == param.tuple.len() => {
                param.tuple.iter().zip(items).try_for_each(|(p, g)| unify(p, g, vars, bound))
            }
            _ => differ(param),
        };
    }

    let Some((var, _)) = vars.iter().find(|(v, _)| param.base_id() == Some(v)) else {
        return if param.to_string() == given.to_string() { Ok(()) } else { differ(param) };
    };

    let mut real = given.clone();
    if real.levels < param.levels || real.dim.len() < param.dim.len() {
        // `c_strz` is a `byte*` with a name
        let inner = match &given.base {
            Some(Base { symbol: Symbol::TypeAlias(inner), .. })
                if given.levels == 0 && given.dim.is_empty() && inner.levels > 0 =>
            {
                inner.as_ref().clone()
            }
            _ => return differ(param),
        };
        return unify(param, &inner, vars, bound);
    }
    real.levels -= param.levels;
    for size in &param.dim {
        let got = real.dim.remove(0);
        if *size != ANY_DIM && got != *size {
            return differ(param);
        }
    }
    if real.base.is_none() && real.tuple.is_empty()
        || real.levels == 0 && real.dim.is_empty() && real.to_string() == "void"
    {
        return Err(format!("a `{}` doesn't say what `{var}` is", given.to_string()));
    }

    match bound.iter().find(|(v, _)| v == var) {
        Some((_, before)) if before.to_string() != real.to_string() => Err(format!(
            "`{var}` can't be `{}` and `{}` at the same time",
            before.to_string(),
            real.to_string()
        )),
        Some(_) => Ok(()),
        None => {
            bound.push((var.clone(), real));
            Ok(())
        }
    }
}

/// A number without an `as`, or `nil`: it can still be of another type.
fn is_literal(e: &Expr) -> bool {
    match e {
        Expr::Integer(_, ty) | Expr::Big(_, ty) => ty.to_string() == "int",
        Expr::Float(_, _, ty) => ty.to_string() == "float64",
        Expr::Nil => true,
        _ => false,
    }
}

/// The types of `f` for these arguments, the arguments with the type of their parameters, and how much
/// they had to change (as in `arg_cost`): the smallest is the one that is called.
fn fit(
    f: &GenericFn,
    args: &[Expr],
    syms: &Symbols,
) -> Result<(Vec<(String, CarlaType)>, Vec<Expr>, u32), String> {
    if args.len() != f.params.len() {
        return Err(format!("expects {} arguments, got {}", f.params.len(), args.len()));
    }

    let mut bound = vec![];
    let depends = |ty: &CarlaType| f.vars.iter().any(|(v, _)| mentions(ty, v));

    // a literal takes the type of the others, so it goes last: `max(x, 3)`
    for literals in [false, true] {
        for (arg, (name, ty)) in args.iter().zip(&f.params) {
            if is_literal(arg) != literals || !depends(ty) {
                continue;
            }
            let known = substitute(ty, &bound);
            if literals && !depends(&known) {
                continue; // `adapt_value` says if it fits
            }
            unify(ty, &arg.ty(), &f.vars, &mut bound).map_err(|e| format!("`{name}`: {e}"))?;
        }
    }

    let mut out = vec![];
    let mut cost = 0;
    for (arg, (name, declared)) in args.iter().zip(&f.params) {
        let ty = substitute(declared, &bound);
        let change = expressions::arg_cost(arg, &ty);
        if !depends(declared) {
            cost += change.unwrap_or_default();
        }
        if change.is_none() && !(depends(declared) && !is_literal(arg)) {
            return Err(format!(
                "`{name}`: expected `{}`, got `{}`",
                ty.to_string(),
                arg.ty().to_string()
            ));
        }
        out.push(match is_literal(arg) {
            true => expressions::adapt_value(arg.clone(), &ty)?,
            false => arg.clone(),
        });
    }

    for (var, needs) in &f.vars {
        let Some((_, real)) = bound.iter().find(|(v, _)| v == var) else { continue };
        for concept in needs {
            syms.check_concept(concept, real)?;
        }
    }
    Ok((bound, out, cost))
}

/// The call of a generic function: the version for these arguments, which is compiled later.
/// `None` when no generic function has that name.
pub fn call(
    name: &str,
    label: &str,
    args: &[Expr],
    syms: &mut Symbols,
) -> Option<Result<Expr, String>> {
    let all = syms.generics_of(name)?;
    // a function with these exact types is a better choice
    if expressions::accepts(syms, name, args) {
        return None;
    }

    let mut found = vec![];
    let mut errors = vec![];
    for f in &all {
        match fit(f, args, syms) {
            Ok((types, args, cost)) => found.push((f, (types, args), cost)),
            Err(e) => errors.push(format!("  {}: {e}", f.describe(label))),
        }
    }

    let least = found.iter().map(|(_, _, cost)| *cost).min();
    found.retain(|(_, _, cost)| Some(*cost) == least);

    match found.len() {
        0 => return Some(Err(format!("can't call `{label}`:\n{}", errors.join("\n")))),
        1 => {}
        _ => {
            let names: Vec<_> = found.iter().map(|(f, ..)| format!("  {}", f.describe(label))).collect();
            return Some(Err(format!("the call `{label}` is ambiguous:\n{}", names.join("\n"))));
        }
    }

    let (f, (vars, args), _) = found.remove(0);
    Some(version(f, &all, vars, syms).map(|(symbol, ret)| Expr::Call(symbol, args, ret)))
}

/// The function that `f` is with these types, which is compiled later: its symbol and what it returns.
fn version(
    f: &GenericFn,
    all: &[GenericFn],
    mut vars: Vec<(String, CarlaType)>,
    syms: &mut Symbols,
) -> Result<(String, CarlaType), String> {
    vars.sort_by_key(|(v, _)| f.vars.iter().position(|(name, _)| name == v));
    let names: Vec<_> = vars.iter().map(|(_, ty)| ty.abi_name()).collect();
    let place = all.iter().position(|g| g.same_place(f)).unwrap_or_default();
    let number = if place > 0 { place.to_string() } else { String::new() };
    let symbol = format!("{}__gen{number}_{}", f.base, names.join("__"));
    let ret = substitute(&f.ret, &vars);

    let instance = Instance {
        symbol: symbol.clone(),
        params: f.params.iter().map(|(n, ty)| (n.clone(), substitute(ty, &vars))).collect(),
        ret: ret.clone(),
        modifiers: f.modifiers,
        body: f.body.clone(),
        namespace: f.namespace.clone(),
        vars,
    };
    syms.add_instance(&symbol, instance, LIMIT)?;
    Ok((symbol, ret))
}

/// `::name<int, byte*>`, after the name: the version for these types. `None` when no generic function has
/// that name, or no types were given.
pub fn address(
    name: &str,
    label: &str,
    it: &mut ContextIterator<'_>,
    syms: &mut Symbols,
) -> Option<Result<(String, CarlaType), String>> {
    if !matches!(common(it.peek()), Some(t) if t.kind == BinaryOperator(Less)) {
        return None;
    }
    let all = syms.generics_of(name)?;
    it.next();
    Some(given_types(label, it, syms).and_then(|types| {
        let mut same = all.iter().filter(|f| f.vars.len() == types.len());
        let f = match (same.next(), same.next()) {
            (Some(f), None) => f,
            (None, _) => return Err(format!("no `{label}` has {} type parameters", types.len())),
            _ => return Err(format!("`::{label}` is ambiguous: more than one has {} type parameters", types.len())),
        };
        for ((_, needs), real) in f.vars.iter().zip(&types) {
            for concept in needs {
                syms.check_concept(concept, real)?;
            }
        }
        let vars = f.vars.iter().map(|(v, _)| v.clone()).zip(types).collect();
        version(f, &all, vars, syms)
    }))
}

fn given_types(label: &str, it: &mut ContextIterator<'_>, syms: &mut Symbols) -> Result<Vec<CarlaType>, String> {
    let err = || format!("Expected types in `::{label}<...>` (e.g. `::{label}<int>`)");
    let mut out = vec![];
    loop {
        let first = common(it.next()).ok_or_else(err)?;
        let Node::InternalType(ty) = types::work(first, syms, it)? else {
            return Err(err());
        };
        out.push(ty);
        match common(it.next()).map(|t| &t.kind) {
            Some(Comma) => continue,
            Some(BinaryOperator(Greater)) => return Ok(out),
            _ => return Err(err()),
        }
    }
}

/// The whole program: its nodes, and then the generic functions that they call.
pub fn program(nodes: Vec<Node>, syms: &mut Symbols) -> String {
    let mut out = Codegen::new(nodes);
    out.generate(syms, None);

    // each one can call others
    while let Some(next) = syms.next_instance() {
        let body = syms.with_namespace(&next.namespace, |syms| {
            let before = syms.set_type_vars(next.vars);
            syms.push_scope();
            for (name, ty) in &next.params {
                syms.push(name, Symbol::Variable(Some(Box::new(ty.clone())), true, false));
            }
            let mut code = Codegen::new(visitor::work(&next.body, syms));
            let body = code.function_body(syms, next.ret.clone(), next.modifiers);
            syms.pop_scope(); // the one of `visitor::work`
            syms.pop_scope();
            syms.set_type_vars(before);
            body
        });
        let args: Vec<_> = next.params.iter().map(|(n, ty)| (n.clone(), ty.to_morgana())).collect();
        let types = args.iter().map(|(_, ty)| ty.clone()).collect();
        syms.forwards.push(morgana::forward(next.ret.to_morgana(), &next.symbol, types));
        morgana::function(&mut out, next.ret.to_morgana(), next.symbol, args, body);
    }
    // Morgana wants to know a function before the first call
    panic::finish(std::mem::take(&mut syms.forwards).concat() + &out.code)
}
