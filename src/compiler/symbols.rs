use std::{
    backtrace::Backtrace,
    collections::{HashMap, HashSet, VecDeque},
};

use crate::{
    compiler::{
        abi,
        modules::Modules,
        patterns::{
            expressions::Expr,
            generic::{self, GenericFn, Instance},
            lambda::Arg,
            types::{CarlaType, Variadic},
        },
        probe,
        scanner::FileId,
    },
    morgana::MorganaType,
    utils::compiler_outputs::CompilerOutputs,
};

type Stack<T> = Vec<T>;

/// The names of a scope, in the order that they were declared. What was erased leaves a hole, so
/// the position of the others doesn't change.
#[derive(Debug, Clone, PartialEq, Default)]
struct Scope {
    names: Vec<Option<(String, Symbol)>>,
    /// Where the first one with each name is.
    first: HashMap<String, usize>,
}

impl Scope {
    fn push(&mut self, name: String, symbol: Symbol) {
        self.first.entry(name.clone()).or_insert(self.names.len());
        self.names.push(Some((name, symbol)));
    }

    fn get(&self, name: &str) -> Option<&Symbol> {
        self.names[*self.first.get(name)?].as_ref().map(|(_, symbol)| symbol)
    }

    fn has(&self, name: &str) -> bool {
        self.first.contains_key(name)
    }

    fn erase(&mut self, name: &str) -> bool {
        let Some(at) = self.first.remove(name) else {
            return false;
        };
        self.names[at] = None;
        let same = |n: &Option<(String, Symbol)>| n.as_ref().is_some_and(|(n, _)| n == name);
        if let Some(next) = self.names[at..].iter().position(same) {
            self.first.insert(name.to_string(), at + next);
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Symbol {
    BType(MorganaType),
    TypeAlias(Box<CarlaType>),
    Variable(Option<Box<CarlaType>>, bool, bool),
    ExternFunction(Box<CarlaType>, Vec<Arg>),
    UnfoldFunction(Box<CarlaType>, Vec<Arg>),
    /// A `const`: its value, the file that has it and if other files can see it (`our`).
    Const(Box<Expr>, FileId, bool),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Signature {
    pub fixed: Vec<CarlaType>,
    pub variadic: Option<Variadic>,
}

impl Signature {
    /// `dyn_len`: `args[0]` is the implicit `ulong N` and is skipped.
    pub fn new(args: &[Arg], dyn_len: bool) -> Self {
        let args = if dyn_len {
            args.get(1..).unwrap_or(&[])
        } else {
            args
        };

        let mut sig = Signature::default();
        for arg in args {
            if arg.variadic.is_some() {
                sig.variadic = arg.variadic.clone();
                continue;
            }

            for _ in &arg.ids {
                sig.fixed.push(arg.ty.as_ref().clone());
            }
        }
        sig
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Overload {
    pub symbol: String,
    pub ret: CarlaType,
    pub sig: Signature,
    pub at: String,
}

/// `set_symbol! b = io;` where `io` is a namespace.
#[derive(Debug, Clone, PartialEq)]
struct NamespaceAlias {
    /// `stack.len()` when it was created; it dies when the stack gets shorter than this.
    depth: usize,
    /// The REAL namespace path (never another alias).
    real: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Symbols {
    stack: Stack<Scope>,
    extending: Option<CarlaType>,
    namespacing: Vec<String>,
    namespaces: HashSet<Vec<String>>,
    /// full alias path (`[.., "b"]`) -> the namespace it stands for
    namespace_aliases: HashMap<Vec<String>, NamespaceAlias>,
    loops: usize,
    overloads: HashMap<String, Vec<Overload>>,
    exporting: bool,
    /// Symbol aliases. The key is the name as it is declared (already mangled with the
    /// current namespace, like any other symbol): key -> (scope index, real symbol name).
    aliases: HashMap<String, (usize, String)>,
    concepts: HashMap<String, ConceptDef>,
    /// The functions with type parameters, by the name of their symbol.
    generics: HashMap<String, Vec<GenericFn>>,
    type_vars: Vec<(String, CarlaType)>,
    instantiated: HashSet<String>,
    instances: VecDeque<Instance>,
    /// The declarations, for Morgana, of the functions that can be called above where they are.
    pub forwards: Vec<String>,
    pub modules: Modules,
}

/// `(ret) T.name` or `(ret) T.name(args)`
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    pub name: String,
    pub ret: CarlaType,
    pub args: Option<Vec<CarlaType>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConceptDef {
    pub name: String,
    /// The `T` of the definition, which can also be in the types of the methods.
    pub var: String,
    pub required_methods: Vec<Requirement>,
}

impl Symbols {
    pub fn new() -> Self {
        Self {
            stack: vec![],
            ..Default::default()
        }
    }

    pub fn extending(&self) -> Option<&CarlaType> {
        self.extending.as_ref()
    }

    pub fn enter_extension(&mut self, ty: CarlaType) {
        self.extending = Some(ty);
    }

    pub fn get_extended(&self) -> Option<CarlaType> {
        self.extending.clone()
    }

    pub fn define_concept(&mut self, def: ConceptDef) {
        self.concepts.insert(def.name.clone(), def);
    }

    /// The function `f`, which has type parameters. More than one can have the same name.
    pub fn define_generic(&mut self, f: GenericFn) -> Result<(), String> {
        let all = self.generics.entry(f.base.clone()).or_default();
        // a statement can be parsed more than once
        all.retain(|old| !old.same_place(&f));
        all.push(f);
        Ok(())
    }

    pub fn generics_of(&self, name: &str) -> Option<Vec<GenericFn>> {
        self.generics.get(&self.canonical(name)).filter(|all| !all.is_empty()).cloned()
    }

    /// A version of a generic function that has to be compiled, once.
    pub fn add_instance(&mut self, name: &str, new: Instance, limit: usize) -> Result<(), String> {
        if !self.instantiated.insert(name.to_string()) {
            return Ok(());
        }
        if self.instantiated.len() > limit {
            return Err(format!("`{name}`: too many versions of generic functions ({limit})"));
        }
        // whatever the scope of the call is, the others find it too
        if let Some(global) = self.stack.first_mut() {
            let ret = Some(Box::new(new.ret().clone()));
            global.push(name.to_string(), Symbol::Variable(ret, true, true));
        }
        self.instances.push_back(new);
        Ok(())
    }

    pub fn next_instance(&mut self) -> Option<Instance> {
        self.instances.pop_front()
    }

    /// What `T` is in the generic function that is being compiled.
    pub fn type_var(&self, name: &str) -> Option<&CarlaType> {
        self.type_vars.iter().find(|(v, _)| v == name).map(|(_, ty)| ty)
    }

    /// Returns the ones it had before.
    pub fn set_type_vars(&mut self, vars: Vec<(String, CarlaType)>) -> Vec<(String, CarlaType)> {
        std::mem::replace(&mut self.type_vars, vars)
    }

    pub fn get_concept(&self, name: &str) -> Option<&ConceptDef> {
        self.concepts.get(name)
    }

    pub fn check_concept(&self, name: &str, ty: &CarlaType) -> Result<(), String> {
        let def = self.concepts.get(name).ok_or_else(|| format!("Unknown concept `{name}`"))?;
        let me = [(def.var.clone(), ty.clone())];

        for need in &def.required_methods {
            let method = &need.name;
            let full = abi::extension_symbol(ty, method);
            let found: Vec<(CarlaType, Option<Signature>)> = match self.overloads_of(&full) {
                all if !all.is_empty() => all.into_iter().map(|o| (o.ret, Some(o.sig))).collect(),
                _ => match self.lookup(&full) {
                    Some(Symbol::Variable(Some(ret), _, true)) => vec![(*ret.clone(), None)],
                    Some(Symbol::ExternFunction(ret, args) | Symbol::UnfoldFunction(ret, args)) => {
                        vec![(*ret.clone(), Some(Signature::new(args, false)))]
                    }
                    _ => vec![],
                },
            };

            let fail = |why: String| {
                Err(format!("Type `{}` does not satisfy concept `{name}`: {why}", ty.to_string()))
            };
            if found.is_empty() {
                return fail(format!("missing extended method `.{method}`"));
            }

            let ret = generic::substitute(&need.ret, &me).to_string();
            let args: Option<Vec<_>> = need.args.as_ref().map(|args| {
                args.iter().map(|t| generic::substitute(t, &me).to_string()).collect()
            });
            let fits = found.iter().any(|(got, sig)| {
                let same = |want: &Vec<String>| match sig {
                    Some(sig) => sig.fixed.iter().map(CarlaType::to_string).eq(want.iter().cloned()),
                    None => true,
                };
                got.to_string() == ret && args.as_ref().is_none_or(same)
            });
            if !fits {
                let args = args.map(|a| format!("({})", a.join(", "))).unwrap_or_default();
                return fail(format!("it has a `.{method}`, but not a `({ret}) .{method}{args}`"));
            }
        }
        Ok(())
    }

    /// The innermost namespace we are in.
    pub fn namespacing(&self) -> Option<&String> {
        self.namespacing.last()
    }

    /// The full path, `a.b` style.
    pub fn get_namespace(&self) -> Option<String> {
        (!self.namespacing.is_empty()).then(|| self.namespacing.join("."))
    }

    pub fn namespace_path(&self) -> &[String] {
        &self.namespacing
    }

    /// Namespaces nest and can be reopened (`namespace a {..}` twice adds to the same `a`).
    pub fn enter_namespace(&mut self, name: String) {
        self.namespacing.push(name);
        self.namespaces.insert(self.namespacing.clone());
    }

    pub fn leave_namespace(&mut self) {
        self.namespacing.pop();
    }

    /// Runs `f` as if we were inside the namespace `path` (and only there), then restores the
    /// namespace we were in. For the stages that compile a body after the `namespace { }` block
    /// was already parsed (e.g. `Lambda::Scope`), so sibling names still resolve.
    pub fn with_namespace<T>(
        &mut self,
        path: &[String],
        f: impl FnOnce(&mut Symbols) -> T,
    ) -> T {
        let saved = std::mem::replace(&mut self.namespacing, path.to_vec());
        let out = f(self);
        self.namespacing = saved;
        out
    }

    // ------------------------------------------------------------ namespaces + aliases

    /// The namespace `name` names from here: inside `a`, `b` is `a.b` if that exists,
    /// otherwise the top-level `b`. Aliases give back the REAL namespace path.
    pub fn resolve_namespace(&self, name: &str) -> Option<Vec<String>> {
        (0..=self.namespacing.len()).rev().find_map(|k| {
            let mut path = self.namespacing[..k].to_vec();
            path.push(name.to_string());

            if self.namespaces.contains(&path) {
                Some(path)
            } else {
                self.namespace_aliases.get(&path).map(|a| a.real.clone())
            }
        })
        // `const io := @import(...)`, which is only of this file
        .or_else(|| self.modules.space(name).cloned())
    }

    /// Walks `rest` starting at the real namespace `cur`; each step can be a
    /// sub-namespace or an alias of one (`io.b` where `b` is an alias inside `io`).
    fn walk_namespace(&self, mut cur: Vec<String>, rest: &[String]) -> Option<Vec<String>> {
        for seg in rest {
            cur.push(seg.clone());

            if self.namespaces.contains(&cur) {
                continue;
            }
            cur = self.namespace_aliases.get(&cur)?.real.clone();
        }
        Some(cur)
    }

    /// One step down from the REAL namespace `real`: `member` as a sub-namespace or as an
    /// alias of one (`set_symbol! xyz = abc;` inside `krl` makes `child_namespace([krl], xyz)`
    /// be `[abc]`). Gives back the REAL path, never the alias path.
    pub fn child_namespace(&self, real: &[String], member: &str) -> Option<Vec<String>> {
        self.walk_namespace(real.to_vec(), &[member.to_string()])
    }

    /// A whole path as written in the source (`b.sub`, relative to where we are)
    /// to the real namespace path (`io.sub`). `None` if it isn't a namespace.
    pub fn resolve_namespace_path(&self, path: &[String]) -> Option<Vec<String>> {
        let (first, rest) = path.split_first()?;
        let head = self.resolve_namespace(first)?;
        self.walk_namespace(head, rest)
    }

    /// Like `resolve_namespace_path`, but a path that isn't a namespace comes back unchanged.
    pub fn canonical_namespace(&self, path: &[String]) -> Vec<String> {
        self.resolve_namespace_path(path)
            .unwrap_or_else(|| path.to_vec())
    }

    /// Accepts both absolute paths and paths as written in the source, aliases included.
    pub fn is_namespace(&self, path: &[String]) -> bool {
        self.namespaces.contains(path) || self.resolve_namespace_path(path).is_some()
    }

    /// `set_symbol! name = <namespace>;` — `real` is the REAL namespace path.
    pub fn alias_namespace(&mut self, name: &str, real: Vec<String>) -> Result<(), String> {
        let mut path = self.namespacing.clone();
        path.push(name.to_string());

        if path == real {
            return Ok(());
        }
        if self.namespaces.contains(&path) {
            return Err(format!("`{name}` is already a namespace"));
        }
        if self.lookup(self.declared_name(name)).is_some() {
            return Err(format!("`{name}` is already declared as a symbol"));
        }

        if let Some(cur) = self.namespace_aliases.get(&path) {
            if cur.real == real {
                return Ok(()); // repetido: tudo bem
            }
            return Err(format!(
                "`{name}` is already an alias of the namespace `{}`",
                cur.real.join(".")
            ));
        }

        let depth = self.stack.len();
        self.namespace_aliases
            .insert(path, NamespaceAlias { depth, real });
        Ok(())
    }

    /// The names declared in the namespace where we are (not the ones of the namespaces inside
    /// it) since the innermost scope had `since` of them.
    pub fn declared_since(&self, since: usize) -> Vec<String> {
        let prefix = self.declared_name("");
        let scope = self.stack.last().map_or(&[][..], |s| s.names.as_slice());
        let new = scope.get(since..).unwrap_or_default();
        new.iter().flatten().filter_map(|(name, _)| name.strip_prefix(&prefix)).map(Into::into).collect()
    }

    /// How many names the innermost scope has.
    pub fn declared(&self) -> usize {
        self.stack.last().map_or(0, |s| s.names.len())
    }

    /// The namespaces and the aliases of namespaces that are directly inside the one where we are,
    /// with their real paths.
    pub fn inner_namespaces(&self) -> Vec<(String, Vec<String>)> {
        let here = &self.namespacing;
        let inside = |path: &Vec<String>| path.len() == here.len() + 1 && path.starts_with(here);
        let real = self.namespaces.iter().filter(|p| inside(p)).map(|p| (p, p));
        let aliased = self.namespace_aliases.iter().map(|(p, a)| (p, &a.real));
        real.chain(aliased.filter(|(p, _)| inside(p)))
            .map(|(p, real)| (p[here.len()].clone(), real.clone()))
            .collect()
    }

    /// Makes `name`, declared in the namespace `path`, also a name of the one where we are.
    pub fn bring(&mut self, path: &[String], name: &str) -> Result<(), String> {
        let target = abi::namespace_symbol(path, name);
        if let Some(Symbol::Const(_, _, our)) = self.lookup(&target) {
            // at the top only its file and who imports it know a constant (see `Modules`)
            if !our || self.namespacing.is_empty() {
                return Ok(());
            }
        }
        self.alias(&self.declared_name(name), &target)
    }

    // ------------------------------------------------------------ symbols + aliases

    /// The name `name` gets when declared here (mangled with the current namespace).
    fn declared_name(&self, name: &str) -> String {
        if self.namespacing.is_empty() {
            name.to_string()
        } else {
            abi::namespace_symbol(&self.namespacing, name)
        }
    }

    pub fn resolve(&self, id: &str) -> Option<String> {
        let mut best: Option<(usize, String)> = None;
        let consider = |name: String, best: &mut Option<(usize, String)>| {
            if let Some(depth) = self.depth_of(&name) {
                if best.as_ref().map_or(true, |(d, _)| depth > *d) {
                    *best = Some((depth, name));
                }
            }
        };

        for k in (1..=self.namespacing.len()).rev() {
            consider(abi::namespace_symbol(&self.namespacing[..k], id), &mut best);
        }
        consider(id.to_string(), &mut best);

        // um alias resolve para o símbolo original: é ele que vai para o código gerado
        best.map(|(_, name)| self.canonical(&name))
    }

    /// O nome real de `name`: se for um alias (`set_symbol! b = a;`), o de `a`.
    pub fn real_name(&self, name: &str) -> String {
        self.canonical(name)
    }

    pub fn find<T: ToString>(&self, id: T) -> Option<&Symbol> {
        let id = id.to_string();
        let name = self.resolve(&id).unwrap_or(id);
        self.lookup(name)
    }

    /// Index of the innermost scope that declares `id`, either as a real
    /// symbol or as an alias (`set_symbol!`).
    fn depth_of(&self, id: &str) -> Option<usize> {
        let declared = self.scope_depth_of(id);
        let aliased = self.aliases.get(id).map(|(depth, _)| *depth);

        declared.max(aliased) // None < Some: pega o mais interno
    }

    /// `set_symbol! key = target;` for a symbol (function, variable, type).
    ///
    /// `key` is the name exactly as it is declared (use `abi::sym_name_by_abi`), so it is
    /// registered like any other symbol and `resolve`/`find`/`lookup` see it. `target` is a
    /// symbol name (looked up from where we are); an alias of an alias is followed down to
    /// the original, so the alias always stands for the real symbol.
    pub fn alias(&mut self, key: &str, target: &str) -> Result<(), String> {
        let real = self
            .resolve(target)
            .unwrap_or_else(|| self.canonical(target));

        if self.lookup_raw(&real).is_none() {
            return Err(format!("`{}` is not a declared symbol", abi::display_name(target)));
        }

        if real == key {
            return Ok(());
        }

        let depth = self
            .stack
            .len()
            .checked_sub(1)
            .ok_or_else(|| String::from("there is no scope to declare the alias in"))?;

        if self.stack[depth].has(key) {
            return Err(format!(
                "`{}` is already declared in this scope",
                abi::display_name(key)
            ));
        }

        if let Some((d, cur)) = self.aliases.get(key) {
            if *d == depth {
                if *cur == real {
                    return Ok(()); // repetido: tudo bem
                }
                return Err(format!(
                    "`{}` is already an alias of `{}`",
                    abi::display_name(key),
                    abi::display_name(cur)
                ));
            }
        }

        self.aliases.insert(key.to_string(), (depth, real));
        Ok(())
    }

    /// Follows the alias chain of `id` down to the original name. An alias is
    /// ignored if a real declaration of the same name lives in a deeper scope
    /// (shadowing).
    fn canonical(&self, id: &str) -> String {
        let mut name = id.to_string();
        for _ in 0..32 {
            let Some((depth, target)) = self.aliases.get(&name) else {
                break;
            };
            if self.scope_depth_of(&name).is_some_and(|d| d > *depth) {
                break;
            }
            name = target.clone();
        }
        name
    }

    /// Index of the innermost scope that declares `id` as a real symbol.
    fn scope_depth_of(&self, id: &str) -> Option<usize> {
        self.stack.iter().rposition(|scope| scope.has(id))
    }

    /// The names of the types that exist here.
    pub fn type_names(&self) -> Vec<String> {
        let all = self.stack.iter().flat_map(|s| s.names.iter().flatten());
        all.filter(|(_, s)| matches!(s, Symbol::BType(_) | Symbol::TypeAlias(_)))
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// How many scopes are open.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// `true` if `name` was declared inside the function we are in.
    pub fn is_local_name(&self, name: &str) -> bool {
        // the index of the scope of the top level is one less than how many are open in it
        self.depth_of(name).is_some_and(|d| d + 1 > self.depth_of_top())
    }

    /// Puts a `const` in the table, as a name of the namespace `path` (none inside a function).
    pub fn push_constant(
        &mut self,
        path: &[String],
        name: &str,
        value: Expr,
        our: bool,
    ) -> Result<(), String> {
        let file = self.modules.file();
        let local = self.is_local();
        if path.is_empty() && !local {
            return Ok(()); // only its file knows it (see `Modules`)
        }

        let key = if local { name.to_string() } else { abi::namespace_symbol(path, name) };
        match self.stack.last().and_then(|scope| scope.get(&key)) {
            None => {}
            // two files of the same namespace can have private ones with the same name
            Some(Symbol::Const(_, other, shown)) if *other != file => {
                if *shown || !our {
                    return Ok(());
                }
                self.erase(&key);
            }
            Some(_) => return Err(format!("`{name}` is already known")),
        }
        self.push(key, Symbol::Const(Box::new(value), file, our));
        Ok(())
    }

    pub fn temporary<T>(
        &mut self,
        vars: &[(String, CarlaType)],
        f: impl FnOnce(&mut Symbols) -> T,
    ) -> T {
        self.push_scope();
        for (name, ty) in vars {
            self.push(
                name,
                Symbol::Variable(Some(Box::new(ty.clone())), true, false),
            );
        }
        let out = f(self);
        self.pop_scope();
        out
    }

    pub fn mark_export(&mut self) {
        self.exporting = true;
    }

    pub fn exporting(&self) -> bool {
        self.exporting
    }

    pub fn clear_export(&mut self) {
        self.exporting = false;
    }

    /// The overloads of `base`. If `base` is an alias, the ones of the original.
    pub fn overloads_of(&self, base: &str) -> Vec<Overload> {
        let real = self.canonical(base);

        self.overloads
            .get(&real)
            .or_else(|| self.overloads.get(base))
            .map(|all| {
                all.iter()
                    .filter(|o| self.lookup(&o.symbol).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn add_overload(&mut self, base: &str, overload: Overload) {
        self.overloads
            .entry(base.to_string())
            .or_default()
            .push(overload);
    }

    pub fn remove_overload(&mut self, base: &str, symbol: &str) {
        if let Some(all) = self.overloads.get_mut(base) {
            all.retain(|o| o.symbol != symbol);
        }
    }

    pub fn enter_loop(&mut self) {
        self.loops += 1;
    }

    pub fn leave_loop(&mut self) {
        self.loops = self.loops.saturating_sub(1);
    }

    pub fn in_loop(&self) -> bool {
        self.loops > 0
    }

    pub fn leave_extension(&mut self) {
        self.extending = None;
    }

    pub fn push_scope(&mut self) {
        self.stack.push(Scope::default());
    }

    /// Pops the innermost scope and drops the aliases (symbol and namespace)
    /// that were created in it.
    pub fn pop_scope(&mut self) {
        self.stack.pop();

        let len = self.stack.len();
        self.aliases.retain(|_, (depth, _)| *depth < len);
        self.namespace_aliases.retain(|_, a| a.depth <= len);
    }

    /// Looks `id` up in the stack. If `id` is an alias (`set_symbol! a = b;`),
    /// returns the original symbol, the one of `b`.
    pub fn lookup<T: ToString>(&self, id: T) -> Option<&Symbol> {
        let real = self.canonical(&id.to_string());
        self.lookup_raw(&real)
    }

    /// The plain lookup, without looking at aliases.
    fn lookup_raw(&self, id: &str) -> Option<&Symbol> {
        self.stack.iter().rev().find_map(|scope| scope.get(id))
    }

    pub fn push<T: ToString>(&mut self, id: T, sym: Symbol) {
        if let Symbol::Variable(Some(ty), _, false) = &sym {
            if probe::on() {
                probe::typed(&id.to_string(), ty);
            }
        }

        let Some(top) = self.stack.last_mut() else {
            eprintln!("Stack trace:\n{}", Backtrace::force_capture());

            CompilerOutputs::fatal_internal(format!(
                "Can't reach the symbol stack top ({})",
                id.to_string()
            ));

            unreachable!()
        };

        top.push(id.to_string(), sym);
    }

    /// Removes the innermost declaration of `id`. If there is none but `id` is
    /// an alias, removes the alias (never the symbol it points to).
    ///
    /// Inside of a function, what is outside of all of them stays.
    pub fn erase<T: ToString>(&mut self, id: T) {
        let id = id.to_string();
        let top = if self.is_local() { self.depth_of_top() } else { 0 };

        for scope in self.stack.iter_mut().skip(top).rev() {
            if scope.erase(&id) {
                return;
            }
        }

        self.aliases.remove(&id);
    }
}
