//! `T* biggest = fn<T: Ordered>(T* items, ulong n) { ... }`: a function for any type that has what the
//! concepts of `T` ask for.
//!
//! ```text
//! int f = fn<T: Eq + Ord>(T a, T* b, T c)        what `T` needs is said once, and holds in all of `f`
//! int f = fn<T>(T: Eq a, T* b, T c)              the same, in the first parameter that uses it
//! int f = fn<T: Eq, U: Eq>(T a, U b)             two types
//! ```
//!
//! It is compiled only once, whatever the types that call it are. Each `T` is a hidden parameter, the
//! address of a table that the caller has in its stack:
//!
//! ```text
//! | size of T | first method | second method | ...        in the order of the concepts
//! ```
//!
//! Inside the body `T` is opaque: a value of it is the address of its bytes, a method is a call through
//! the table, and `p[i]` and the copies read the size from there. A function that returns a `T` receives,
//! before the tables, the address where it goes.
//!
//! A method that has a `T` by value (`bool equals = fn(self, T other)`) has a [`Thunk`] for the table,
//! which takes the address and calls it. The others go in the table as they are.

use crate::compiler::{
    abi,
    codegen::Codegen,
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node::{self, Expression, STMTReturn},
    panic,
    patterns::{
        assign::{Assign, Target},
        expressions::{self, Compiled, Expr},
        lambda::{self, Modifiers},
        types::{self, Base, CarlaType, ANY_DIM},
    },
    probe::{self, What},
    scanner::{
        BinOP::{Greater, Less},
        Keywords::Fn,
        MathOp::Plus,
        PBB::{Brace, Paren},
        Token,
        TokenKind::{
            And, BinaryOperator, Colon, Comma, Identifier, Keyword, MathOperator, Semi, Sign, Walrus,
        },
    },
    symbols::{Requirement, Signature, Symbol, Symbols},
    visitor,
};
use crate::{
    morgana::{self, MorganaType},
    utils::compiler_outputs::CompilerOutputs,
};
use std::{collections::HashMap, rc::Rc};

/// What the type of a concept is called in its requirements, whatever its name there.
pub const SELF: &str = "Self";
/// Where a function that returns a `T` writes it.
pub const OUT: &str = "__out";
const COPY: &str = "__carla_copy";
const ZERO: &str = "__carla_zero";
/// The room for a `T` in the code, until all the types that reach the function are known.
const ROOM: &str = "{@room ";

/// The hidden parameter with the table of `var`.
pub fn table_name(var: &str) -> String {
    format!("__table_{var}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConceptFn {
    pub base: String,
    pub symbol: String,
    /// The type parameters and the concepts of each one.
    pub vars: Vec<(String, Vec<String>)>,
    pub params: Vec<(String, CarlaType)>,
    pub ret: CarlaType,
    pub modifiers: Modifiers,
    pub body: Vec<Context>,
    namespace: Vec<String>,
    /// Of a method: the type that it extends. Its `self` is the first one of `params`, if it has one.
    pub owner: Option<CarlaType>,
    at: probe::Loc,
}

/// The method `target` of `owner` as the table wants it: `self` first (even if it has none) and each
/// `T` by its address, the one that it returns too.
#[derive(Debug, Clone, PartialEq)]
pub struct Thunk {
    pub symbol: String,
    target: String,
    owner: CarlaType,
    takes_self: bool,
    need: Requirement,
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

/// `Eq + Ord`, after the `:`.
pub fn concepts(it: &mut ContextIterator<'_>) -> Result<Vec<String>, String> {
    let mut names = vec![];
    loop {
        match common(it.next()).map(|t| &t.kind) {
            Some(Identifier(name)) => names.push(name.clone()),
            _ => return Err("Expected the name of a concept after `:`".into()),
        }
        match common(it.peek()).map(|t| &t.kind) {
            Some(MathOperator(Plus)) => it.next(),
            Some(And) => return Err("concepts are joined with `+`: `A + B`".into()),
            _ => return Ok(names),
        };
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
        || ty.pointer_inside().is_some_and(|t| mentions(t, var))
}

fn parameters(
    body: &[Context],
    vars: &mut [(String, Vec<String>)],
    syms: &mut Symbols,
) -> Result<Vec<(String, CarlaType)>, String> {
    let mut it = ContextIterator::new(body, 0);
    let mut params: Vec<(String, CarlaType)> = vec![];

    // `fn<T: Eq>(self, T a)`, in an `extend`
    let has_self = |it: &ContextIterator, n: usize| matches!(common(it.peek_nth(n)), Some(t) if matches!(&t.kind, Identifier(id) if id == "self"));
    let is_mut = matches!(common(it.peek()), Some(t) if t.kind == Keyword(crate::compiler::scanner::Keywords::Mut));
    if has_self(&it, is_mut as usize) {
        let owner = syms.extending().ok_or("`self` is only allowed in functions inside an extend block")?;
        if owner.dim.first() == Some(&ANY_DIM) {
            return Err("a method of an array of any length can't have type parameters: write it as a function".into());
        }
        params.push(("self".into(), owner.pointer_to()));
        it.def(1 + is_mut as usize);
        match common(it.next()).map(|t| &t.kind) {
            Some(Comma) | None => {}
            _ => return Err("Expected , or ) after self".into()),
        }
    }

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
    if syms.exporting() {
        return Err("a function with type parameters has no symbol of its own to `export`".into());
    }

    let at = find(iterator).ok_or("Expected `= fn<...>`")?;
    let start = iterator.position();
    iterator.def(start + at + 1);
    let mut vars = type_params(iterator)?;
    let after = iterator.position();
    iterator.def(start);

    let bound = vars.iter().map(|(v, _)| (v.clone(), CarlaType::opaque(v))).collect();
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
    for (var, needs) in &mut vars {
        // who calls it can have other concepts with these names
        for need in needs.iter_mut() {
            *need = syms.concept_name(need)?;
        }
        if needs.is_empty() {
            return Err(format!(
                "`{var}` has no concept: say what it has to do, with `fn<{var}: Concept>` or \
                 `{var}: Concept` in a parameter (a `concept Any = T where _;` asks for nothing)"
            ));
        }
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

    let sig = Signature { fixed: params.iter().map(|(_, t)| t.clone()).collect(), variadic: None };
    let f = ConceptFn {
        symbol: format!("{base}__concept_{}", abi::signature_key(&sig)),
        namespace: syms.namespace_path().to_vec(),
        owner: syms.extending().cloned(),
        body: body.clone(),
        at: token.into(),
        base,
        vars,
        params,
        ret,
        modifiers,
    };
    syms.define_concept_fn(f).map_err(|e| format!("`{name}` {e}"))?;
    Ok(Node::Nop)
}

impl ConceptFn {
    pub fn same_place(&self, other: &Self) -> bool {
        self.at == other.at
    }

    fn describe(&self, label: &str) -> String {
        let vars: Vec<_> = self
            .vars
            .iter()
            .map(|(v, needs)| match needs.is_empty() {
                true => v.clone(),
                false => {
                    let names: Vec<_> = needs.iter().map(|n| abi::display_name(n)).collect();
                    format!("{v}: {}", names.join(" + "))
                }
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
    if let Some(pointer) = ty.pointer_inside() {
        let item = CarlaType { dim: vec![], levels: 0, ..substitute(pointer, bound).in_array(0) };
        return CarlaType { dim: ty.dim.clone(), levels: ty.levels, ..item };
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

    if let Some(pointer) = param.pointer_inside().filter(|p| vars.iter().any(|(v, _)| mentions(p, v))) {
        let fits = given.levels == param.levels
            && given.dim.len() == param.dim.len()
            && param.dim.iter().zip(&given.dim).all(|(want, got)| *want == ANY_DIM || want == got);
        if let Some(inner) = given.pointer_inside().filter(|_| fits) {
            return unify(pointer, inner, vars, bound);
        }
        // what `.[int*; 2] { a, b }` gives is the tuple with as many values
        let items = CarlaType { levels: 0, ..given.clone() };
        return match items.tuple_items().filter(|_| given.levels == param.levels) {
            Some(items) if matches!(param.dim[..], [n] if n == ANY_DIM || n == items.len() as i128) => {
                items.iter().try_for_each(|item| unify(pointer, item, vars, bound))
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
    let real = real.plain();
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
        Expr::If(c, _) => c.values().into_iter().all(is_literal),
        _ => false,
    }
}

/// The types of `f` for these arguments, the arguments with the type of their parameters, and how much
/// they had to change (as in `arg_cost`): the smallest is the one that is called.
fn fit(
    f: &ConceptFn,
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

/// The call of a function with concepts. `None` when none has that name, or when a function with these
/// exact types is a better choice.
pub fn call(
    name: &str,
    label: &str,
    args: &[Expr],
    syms: &mut Symbols,
) -> Option<Result<Expr, String>> {
    let all = syms.concept_fns_of(name);
    if all.is_empty() || expressions::accepts(syms, name, args) {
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

    let (f, (types, args), _) = found.remove(0);
    Some(emit(f, &types, args, syms))
}

fn emit(
    f: &ConceptFn,
    types: &[(String, CarlaType)],
    args: Vec<Expr>,
    syms: &mut Symbols,
) -> Result<Expr, String> {
    let ret = substitute(&f.ret, types);
    let mut all = vec![];
    if f.ret.is_opaque() {
        all.push(room(&ret, syms));
    }
    for (var, needs) in &f.vars {
        let Some((_, ty)) = types.iter().find(|(v, _)| v == var) else { unreachable!() };
        all.push(table(f, var, needs, ty, syms)?);
    }
    for (arg, (_, declared)) in args.into_iter().zip(&f.params) {
        // by address, and of a copy: the function can change it, or what it came from
        all.push(if !declared.is_opaque() {
            arg
        } else if arg.ty().is_opaque() {
            owned(arg, syms)
        } else {
            let ty = arg.ty().pointer_to();
            Expr::TempRef(Box::new(copied_tuple(arg)), ty)
        });
    }
    Ok(returned(Expr::Call(f.symbol.clone(), all, ret.clone()), &f.ret, ret))
}

/// The value of a call that returns a `T`, when `T` is `real`: what is in the room that it got.
fn returned(call: Expr, declared: &CarlaType, real: CarlaType) -> Expr {
    if !declared.is_opaque() || real.is_opaque() {
        return call;
    }
    let Expr::Call(symbol, args, _) = call else { unreachable!() };
    Expr::Deref(Box::new(Expr::Call(symbol, args, real.pointer_to())), real)
}

/// Reading a tuple gives its place: a variable has to be copied to be another one.
fn copied_tuple(value: Expr) -> Expr {
    match value {
        Expr::Var(name, ty) if matches!(ty.to_morgana(), MorganaType::Tuple(_)) => {
            Expr::Deref(Box::new(Expr::Pointer(name, ty.pointer_to())), ty)
        }
        other => other,
    }
}

fn room_key(symbol: &str, var: &str) -> String {
    format!("{symbol}.{var}")
}

/// The address of a new place for a `ty`.
pub fn room(ty: &CarlaType, syms: &Symbols) -> Expr {
    let key = match syms.concept_fn() {
        Some(f) if ty.is_opaque() => Some(room_key(&f.symbol, ty.base_id().unwrap_or_default())),
        _ => None,
    };
    Expr::Room(key, ty.pointer_to())
}

/// How the code asks for a place whose size `fill_rooms` finds out.
pub fn room_type(key: &str) -> String {
    format!("{ROOM}{key}@}}")
}

/// The table of `ty` for the parameter `var` of `f`.
fn table(
    f: &ConceptFn,
    var: &str,
    needs: &[String],
    ty: &CarlaType,
    syms: &mut Symbols,
) -> Result<Expr, String> {
    let (needs, _) = syms.requirements(needs)?;
    let to = room_key(&f.symbol, var);
    let generic = expressions::builtin(syms, "generic_ptr")?;
    let uint = expressions::builtin(syms, "uint")?;
    let fn_ref = expressions::builtin(syms, "fn_ref")?;

    let mut items = vec![];
    if ty.is_opaque() {
        let own = own_table(ty, syms)?;
        let from = syms.concept_fn().map(|f| room_key(&f.symbol, ty.base_id().unwrap_or_default()));
        syms.room_flows(from.unwrap_or_default(), to);
        if own.starts_with(&needs) {
            return table_of(ty, syms);
        }
        items.push(size_of(ty, syms)?);
        for need in &needs {
            let Some(at) = own.iter().position(|n| n == need) else {
                return Err(format!("`{}` has no `.{}`", ty.to_string(), need.name));
            };
            items.push(entry(ty, at, fn_ref.clone(), syms)?);
        }
    } else {
        let (size, _) = expressions::layout(ty)?;
        syms.room_for(to, size);
        items.push(Expr::Integer(size, uint));
        for need in &needs {
            let symbol = method(ty, need, syms)?;
            items.push(Expr::Pointer(symbol, fn_ref.clone()));
        }
    }
    let pack = expressions::tuple_value(items);
    Ok(Expr::TempRef(Box::new(pack), generic))
}

/// The address of the function that a table of `ty` has for `need`.
fn method(ty: &CarlaType, need: &Requirement, syms: &mut Symbols) -> Result<String, String> {
    let found = syms.method_for(ty, need)?;
    let by_value = |t: &CarlaType| t.is_opaque();
    let args = need.args.iter().any(by_value);
    syms.note_method(need, ty, found.takes_self);
    if found.takes_self && !args && !by_value(&need.ret) {
        return Ok(found.symbol);
    }
    // the same method can be `(int) T.f(T)` for a concept and `(T) T.f(int)` for another
    let shape = std::iter::once(&need.ret).chain(&need.args).map(|t| if by_value(t) { 'T' } else { '_' });
    let symbol = format!("{}__entry_{}", found.symbol, shape.collect::<String>());
    let ret = if by_value(&need.ret) { ty.pointer_to() } else { need.ret.clone() };
    syms.add_thunk(
        Thunk {
            symbol: symbol.clone(),
            target: found.symbol,
            owner: ty.clone(),
            takes_self: found.takes_self,
            need: need.clone(),
        },
        ret,
    );
    Ok(symbol)
}

fn own_table(ty: &CarlaType, syms: &Symbols) -> Result<Vec<Requirement>, String> {
    let var = ty.base_id().unwrap_or_default();
    let f = syms.concept_fn().ok_or_else(|| format!("`{var}` has no table here"))?;
    let needs = f.vars.iter().find(|(v, _)| v == var).map(|(_, needs)| needs.clone());
    Ok(syms.requirements(&needs.unwrap_or_default())?.0)
}

/// The address of the table of the opaque type `ty`, in the function that is being compiled.
pub fn table_of(ty: &CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let var = ty.base_id().unwrap_or_default();
    Ok(Expr::Var(table_name(var), expressions::builtin(syms, "generic_ptr")?))
}

/// What the function keeps of the table of `var`: its size, and the address of each method. It is read
/// once, when the function starts (see `kept`), because the table never changes.
fn size_name(var: &str) -> String {
    format!("__size_{var}")
}

fn method_name(var: &str, at: usize) -> String {
    format!("__method_{var}_{at}")
}

/// The function number `at` of the table of `ty`, as a `kind`.
fn entry(ty: &CarlaType, at: usize, kind: CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let name = method_name(ty.base_id().unwrap_or_default(), at);
    expressions::cast_value(Expr::Var(name, expressions::builtin(syms, "generic_ptr")?), &kind, syms)
}

/// `@sizeof(T)` of an opaque type, as a `uint`.
pub fn size_of(ty: &CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let name = size_name(ty.base_id().unwrap_or_default());
    Ok(Expr::Var(name, expressions::builtin(syms, "uint")?))
}

/// Reads from the tables, at the start of `body`, what it uses of them.
fn kept(f: &ConceptFn, methods: &[usize], body: String) -> String {
    let word = crate::compiler::charsert::word_bits() / 8;
    let uint = MorganaType::UInteger(word * 8).to_string();
    let mut out = String::new();
    for ((var, _), methods) in f.vars.iter().zip(methods) {
        let names = std::iter::once((size_name(var), uint.as_str()))
            .chain((0..*methods).map(|i| (method_name(var, i), "ptr")));
        for (i, (name, ty)) in names.enumerate() {
            if body.contains(&format!("load {name}\n")) {
                out += &format!(
                    "{name}t = load {}\n{name}p = add {name}t, {}\n{name}v = deref {ty} {name}p\n\
                     {name} = alloc {ty}\nstore {name} {name}v\n",
                    table_name(var),
                    i as i32 * word
                );
            }
        }
    }
    let at = if body.starts_with(panic::ROOT) { panic::ROOT.len() } else { 0 };
    format!("{}{out}{}", &body[..at], &body[at..])
}

/// The call `value` of something that returns a `T`, writing it in `to` and not in a new place. A method
/// reads all that it gets before it writes, so `to` can also be one of its arguments. A function can't
/// promise that: only when nobody else knows `to` (`alone`).
pub fn into_place(value: &Compiled, to: Expr, alone: bool) -> Option<Compiled> {
    let mut call = value.expr().clone();
    let args = match &mut call {
        Expr::CallIndirect(_, args, ty) if ty.is_opaque() => args,
        Expr::Call(name, args, ty) if alone && ty.is_opaque() && name != COPY => args,
        _ => return None,
    };
    let room = args.first_mut().filter(|a| matches!(a, Expr::Room(..)))?;
    *room = to;
    Some(Compiled::from_expr(call))
}

/// An opaque value that is only of who asks for it: a copy, unless a call has just made it.
pub fn owned(value: Expr, syms: &Symbols) -> Expr {
    let ty = value.ty();
    if !ty.is_opaque() || matches!(value, Expr::Call(..) | Expr::CallIndirect(..)) {
        return value;
    }
    match size_of(&ty, syms) {
        Ok(size) => Expr::Call(COPY.into(), vec![room(&ty, syms), value, size], ty),
        Err(e) => {
            CompilerOutputs::fatal(e);
            unreachable!()
        }
    }
}

/// `owned`, of what is already compiled.
pub fn owned_value(value: &Compiled, syms: &Symbols) -> Compiled {
    match value.expr().ty().is_opaque() {
        true => Compiled::from_expr(owned(value.expr().clone(), syms)),
        false => value.clone(),
    }
}

/// Is it the function that `ir_copy` calls?
pub fn is_copy(name: &str) -> bool {
    name == COPY
}

/// Copies a `T` of `size` bytes to the address `to`. Most of them are a number of 8 or a pointer: those
/// don't need the loop of the function.
pub fn ir_copy(id: &str, to: &str, value: &str, size: &str) -> String {
    let call = format!("{id}r = call {COPY}({to}, {value}, {size})\n");
    if crate::compiler::charsert::word_bits() != 64 {
        return call;
    }
    format!(
        "{id}c = eq {size}, 8\nbrez {id}c, L{id}\n{id}v = deref u64 {value}\nstorep u64 {to}, {id}v\n\
         br L{id}e\n::L{id}::\n{call}::L{id}e::\n"
    )
}

/// The name of the variable with the size of the opaque type `ty`.
pub fn size_variable(ty: &CarlaType) -> String {
    size_name(ty.base_id().unwrap_or_default())
}

/// Leaves zeros where the function had to write its `T`, and returns.
pub fn ir_nothing(id: &str, ty: &CarlaType) -> String {
    let size = size_variable(ty);
    format!(
        "{id}s = load {size}\n{id}o = load {OUT}\n\
         {id} = call {ZERO}({id}o, {id}s)\nret {id}\n"
    )
}

/// `value.method(args)` or `T.method(args)`, where the type is opaque: a call through its table.
pub fn method_call(
    owner: &CarlaType,
    receiver: Option<Expr>,
    member: &str,
    args: Vec<Expr>,
    syms: &mut Symbols,
) -> Result<Expr, String> {
    let label = format!("{}.{member}", owner.to_string());
    let own = own_table(owner, syms)?;
    let me = [(SELF.to_string(), owner.clone())];

    // `T.method(&value, args)`: the receiver is the first one
    let mut found: Vec<(u32, usize, Option<Expr>, Vec<Expr>)> = vec![];
    for (at, need) in own.iter().enumerate().filter(|(_, n)| n.name == member) {
        let mut this = receiver.clone();
        let mut given = &args[..];
        if this.is_none() && args.len() == need.args.len() + 1 {
            if args[0].ty().to_string() == owner.pointer_to().to_string() {
                this = Some(args[0].clone());
                given = &args[1..];
            }
        }
        if given.len() != need.args.len() {
            continue;
        }
        let params: Vec<_> = need.args.iter().map(|t| substitute(t, &me)).collect();
        let costs = given.iter().zip(&params).map(|(a, p)| expressions::arg_cost(a, p));
        let Some(cost) = costs.sum::<Option<u32>>() else { continue };
        let given = given.iter().zip(&params).map(|(a, p)| expressions::adapt_value(a.clone(), p));
        found.push((cost, at, this, given.collect::<Result<_, _>>()?));
    }

    let Some((_, at, this, given)) = found.into_iter().min_by_key(|(cost, ..)| *cost) else {
        let have: Vec<_> = own.iter().filter(|n| n.name == member).map(|n| n.describe(owner)).collect();
        if have.is_empty() {
            return Err(format!(
                "the concepts of `{}` have no `.{member}`: add one that has it (`{0}: ... + Other`)",
                owner.to_string()
            ));
        }
        let given: Vec<_> = args.iter().map(|a| a.ty().to_string()).collect();
        return Err(format!("can't call `{label}` with ({}): it is {}", given.join(", "), have.join(" or ")));
    };

    let need = &own[at];
    if this.is_none() {
        syms.note_static(need);
    }
    let mut all = vec![];
    if need.ret.is_opaque() {
        all.push(room(owner, syms));
    }
    all.push(this.unwrap_or(Expr::Nil));
    all.extend(given);
    // the type of its address says that the arguments have to go with their exact types
    let callee = entry(owner, at, expressions::builtin(syms, "generic_ptr")?, syms)?;
    Ok(Expr::CallIndirect(Box::new(callee), all, substitute(&need.ret, &me)))
}

/// `::name<T>`, inside of a function where `T` is opaque: the address of `name`, which receives the table
/// of `T` first (`@vtable(T)`). `None` when no function with concepts has that name, or no types were given.
pub fn address(
    name: &str,
    label: &str,
    it: &mut ContextIterator<'_>,
    syms: &mut Symbols,
) -> Option<Result<(String, CarlaType), String>> {
    if !matches!(common(it.peek()), Some(t) if t.kind == BinaryOperator(Less)) {
        return None;
    }
    let all = syms.concept_fns_of(name);
    if all.is_empty() {
        return None;
    }
    it.next();
    Some(given_types(label, it, syms).and_then(|types| {
        let mut same = all.iter().filter(|f| f.vars.len() == types.len());
        let f = match (same.next(), same.next()) {
            (Some(f), None) => f,
            (None, _) => return Err(format!("no `{label}` has {} type parameters", types.len())),
            _ => return Err(format!("`::{label}` is ambiguous: more than one has {} type parameters", types.len())),
        };
        if f.ret.is_opaque() {
            return Err(format!("can't take `::{label}`: it returns a `{}`", f.ret.to_string()));
        }
        for ((var, needs), real) in f.vars.iter().zip(&types) {
            if !real.is_opaque() {
                return Err(format!(
                    "`::{label}<{}>`: `{label}` is one function for every type, and needs the table of its \
                     `{var}`. Take it where `{var}` is also a type parameter, and give it `@vtable({var})`",
                    real.to_string()
                ));
            }
            for concept in needs {
                syms.check_concept(concept, real)?;
            }
            let (needs, _) = syms.requirements(needs)?;
            if !own_table(real, syms)?.starts_with(&needs) {
                return Err(format!(
                    "`::{label}<{}>`: `{var}` needs the same concepts there, in the same order",
                    real.to_string()
                ));
            }
            let from = syms.concept_fn().map(|f| room_key(&f.symbol, real.base_id().unwrap_or_default()));
            syms.room_flows(from.unwrap_or_default(), room_key(&f.symbol, var));
        }
        Ok((f.symbol.clone(), f.ret.clone()))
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

/// The whole program: its nodes, and then the functions with concepts, each one once.
pub fn program(nodes: Vec<Node>, syms: &mut Symbols) -> String {
    for (name, args) in [(COPY, "ptr, ptr, uint"), (ZERO, "ptr, uint")] {
        let ret = Some(Box::new(CarlaType::from_basic("generic_ptr")));
        syms.push_global(name, Symbol::Variable(ret, true, true));
        syms.forwards.push(format!("unfold ptr {name}({args})\n"));
    }
    let mut out = Codegen::new(nodes);
    out.generate(syms, None);

    for f in syms.all_concept_fns() {
        probe::here(f.at);
        if probe::in_user_code() {
            // an error in this function doesn't hide the ones of the next functions
            let before = syms.clone();
            if probe::attempt(|| compile(&f, &mut out, syms)).is_none() {
                *syms = before;
            }
        } else {
            compile(&f, &mut out, syms);
        }
    }
    for thunk in syms.take_thunks() {
        thunk.compile(&mut out, syms);
    }
    if let Err(e) = syms.check_statics() {
        CompilerOutputs::fatal(e);
    }

    // Morgana wants to know a function before the first call
    let code = std::mem::take(&mut syms.forwards).concat() + &fill_rooms(&out.code, &syms.rooms());
    panic::finish(code + &helpers())
}

fn compile(f: &Rc<ConceptFn>, out: &mut Codegen, syms: &mut Symbols) {
    let generic = CarlaType::from_basic("generic_ptr");
    let mut params: Vec<(String, CarlaType)> = vec![];
    if f.ret.is_opaque() {
        params.push((OUT.into(), generic.clone()));
    }
    params.extend(f.vars.iter().map(|(var, _)| (table_name(var), generic.clone())));
    params.extend(f.params.iter().cloned());

    let body = syms.with_namespace(&f.namespace, |syms| {
        let vars = f.vars.iter().map(|(v, _)| (v.clone(), CarlaType::opaque(v))).collect();
        let before = syms.set_type_vars(vars);
        if let Some(owner) = &f.owner {
            syms.enter_extension(owner.clone());
        }
        syms.set_concept_fn(Some(f.clone()));
        syms.push_scope();
        for (name, ty) in &params {
            syms.push(name, Symbol::Variable(Some(Box::new(ty.clone())), true, false));
        }
        let mut methods = vec![];
        for (var, needs) in &f.vars {
            let count = syms.requirements(needs).map_or(0, |(needs, _)| needs.len());
            let variable = |ty: &str| Symbol::Variable(Some(Box::new(CarlaType::from_basic(ty))), true, false);
            syms.push(&size_name(var), variable("uint"));
            for i in 0..count {
                syms.push(&method_name(var, i), variable("generic_ptr"));
            }
            methods.push(count);
        }
        let outside = syms.set_unsafe(f.modifiers.unsafe_names);
        let nodes = visitor::work(&f.body, syms);
        let falls = crate::compiler::codegen::falls(&f.ret, &nodes, &f.body, &f.base);
        let mut code = Codegen::new(nodes);
        code.falls = falls;
        code.extending = f.owner.clone();
        let body = code.function_body(syms, f.ret.clone(), f.modifiers);
        syms.set_unsafe(outside);
        syms.pop_scope(); // the one of `visitor::work`
        syms.pop_scope();
        syms.set_concept_fn(None);
        syms.leave_extension();
        syms.set_type_vars(before);
        kept(f, &methods, body)
    });
    write(out, syms, &f.symbol, &f.ret, &params, body);
}

fn write(
    out: &mut Codegen,
    syms: &mut Symbols,
    symbol: &str,
    ret: &CarlaType,
    params: &[(String, CarlaType)],
    body: String,
) {
    let mut args: Vec<_> = params.iter().map(|(n, ty)| (n.clone(), ty.to_morgana())).collect();
    let body = crate::compiler::codegen::own_arguments(&mut args, body);
    let types = args.iter().map(|(_, ty)| ty.clone()).collect();
    syms.forwards.push(morgana::forward(ret.to_morgana(), symbol, types));
    morgana::function(out, ret.to_morgana(), symbol.into(), args, body);
}

impl Thunk {
    fn compile(&self, out: &mut Codegen, syms: &mut Symbols) {
        let me = [(SELF.to_string(), self.owner.clone())];
        let pointer = self.owner.pointer_to();
        let ret = substitute(&self.need.ret, &me);
        let writes = self.need.ret.is_opaque();

        let mut params: Vec<(String, CarlaType)> = vec![];
        if writes {
            params.push((OUT.into(), pointer.clone()));
        }
        params.push(("self".into(), pointer.clone()));
        let mut args = vec![];
        if self.takes_self {
            args.push(Expr::Var("self".into(), pointer.clone()));
        }
        for (i, ty) in self.need.args.iter().enumerate() {
            let name = format!("a{i}");
            if ty.is_opaque() {
                let at = Expr::Var(name.clone(), pointer.clone());
                args.push(Expr::Deref(Box::new(at), self.owner.clone()));
                params.push((name, pointer.clone()));
            } else {
                let ty = substitute(ty, &me);
                args.push(Expr::Var(name.clone(), ty.clone()));
                params.push((name, ty));
            }
        }

        let call = Compiled::from_expr(Expr::Call(self.target.clone(), args, ret.clone()));
        let to = || Compiled::from_expr(Expr::Var(OUT.into(), pointer.clone()));
        let nodes = if writes {
            let assign = Assign { target: Target::Deref(to()), ty: ret.clone(), value: call };
            vec![Node::Assign(assign), STMTReturn(to())]
        } else if ret.to_morgana() == MorganaType::Void {
            vec![Expression(call, false)]
        } else {
            vec![STMTReturn(call)]
        };
        let ret = if writes { pointer.clone() } else { ret };
        let body = syms.temporary(&params, |syms| {
            Codegen::new(nodes).function_body(syms, ret.clone(), Modifiers::default())
        });
        write(out, syms, &self.symbol, &ret, &params, body);
    }
}

/// Gives each `{@room f.T@}` the size of the biggest type that `T` is in `f`.
fn fill_rooms(code: &str, sizes: &HashMap<String, i128>) -> String {
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find(ROOM) {
        out += &rest[..at];
        rest = &rest[at + ROOM.len()..];
        let end = rest.find("@}").unwrap_or(rest.len() - 2);
        let size = sizes.get(&rest[..end]).copied().unwrap_or(1).max(1);
        let (item, bytes) = if crate::compiler::charsert::word_bits() < 32 { ("u8", 1) } else { ("u64", 8) };
        out += &format!("{{ {} }}", vec![item; ((size + bytes - 1) / bytes) as usize].join(", "));
        rest = &rest[end + 2..];
    }
    out + rest
}

/// What moves the bytes of a value whose size is only known at run time: a word at a time where it can,
/// and then the bytes that are left.
fn helpers() -> String {
    let word = crate::compiler::charsert::word_bits() as i128 / 8;
    let one = |copy: bool| {
        let (name, params, names) = match copy {
            true => (COPY, "ptr, ptr, uint", "to, from, n"),
            false => (ZERO, "ptr, uint", "to, n"),
        };
        let step = |k: &str, ty: &str| {
            let to = format!("{k}x = load to\n{k}p = add {k}x, {k}a\n");
            let value = match copy {
                true => format!("{k}y = load from\n{k}q = add {k}y, {k}a\n{k}v = deref {ty} {k}q\n"),
                false => format!("{k}v = alloc {ty}\nstore {k}v 0\n"),
            };
            to + &value + &format!("storep {ty} {k}p, {k}v\n")
        };
        let mut out = format!("\nptr {name}({params}) {{\n@_ : {names}\ni = alloc uint\nstore i 0\n");
        if word >= 4 {
            if word == 4 {
                // there are processors that only read a word from an address that is a multiple of 4
                out += "mt = load to\nmu = cast uint mt\n";
                let both = if copy { "mf = load from\nmg = cast uint mf\nmo = or mu, mg\n" } else { "mo = or mu, 0\n" };
                out += &format!("{both}mm = and mo, 3\nbrnz mm, LBYTES\n");
            }
            out += &format!(
                "::LWORDS::\nwa = load i\nwb = add wa, {word}\nws = load n\nwc = ugt wb, ws\n\
                 brnz wc, LBYTES\n{}store i wb\nbr LWORDS\n",
                step("w", &format!("u{}", word * 8))
            );
        }
        out + &format!(
            "::LBYTES::\nba = load i\nbs = load n\nbc = uge ba, bs\nbrnz bc, LEND\n{}\
             bb = add ba, 1\nstore i bb\nbr LBYTES\n::LEND::\nr = load to\nret r\n}}\n",
            step("b", "u8")
        )
    };
    one(true) + &one(false)
}
