use std::{
    backtrace::Backtrace,
    collections::{HashMap, HashSet},
};

use crate::{
    compiler::{
        abi,
        modules::Modules,
        patterns::{
            expressions::Expr,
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
    stack: Stack<Vec<(String, Symbol)>>,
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
    concept_fns: HashMap<String, ConceptFn>,
    last_declared_fn: Option<String>,
    concept_instantiations: Vec<(String, Vec<(String, CarlaType)>)>,
    pub modules: Modules,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConceptDef {
    pub name: String,
    pub required_methods: Vec<(String, CarlaType)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConceptParam {
    pub type_var: Option<String>,
    pub concept: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConceptFn {
    pub type_params: Vec<String>,
    pub params: Vec<ConceptParam>,
    pub body: Vec<crate::compiler::nesting::Context>,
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

    pub fn define_concept_fn(&mut self, name: String, func: ConceptFn) {
        self.concept_fns.insert(name, func);
    }

    pub fn get_concept_fn(&self, name: &str) -> Option<&ConceptFn> {
        self.concept_fns.get(name)
    }

    pub fn set_last_declared_fn(&mut self, name: String) {
        self.last_declared_fn = Some(name);
    }

    pub fn take_last_declared_fn(&mut self) -> Option<String> {
        self.last_declared_fn.take()
    }

    pub fn record_concept_instantiation(
        &mut self,
        name: String,
        params: Vec<(String, CarlaType)>,
    ) {
        if !self.concept_instantiations.iter().any(|(n, _)| n == &name) {
            self.concept_instantiations.push((name, params));
        }
    }

    pub fn take_concept_instantiations(&mut self) -> Vec<(String, Vec<(String, CarlaType)>)> {
        std::mem::take(&mut self.concept_instantiations)
    }

    pub fn get_concept(&self, name: &str) -> Option<&ConceptDef> {
        self.concepts.get(name)
    }

    pub fn has_concept_method(&self, method: &str) -> bool {
        self.concepts
            .values()
            .any(|c| c.required_methods.iter().any(|(m, _)| m == method))
    }

    pub fn check_concept(&self, concept_name: &str, ty: &CarlaType) -> Result<(), String> {
        let Some(def) = self.concepts.get(concept_name) else {
            return Err(format!("Unknown concept `{concept_name}`"));
        };
        for (method, _) in &def.required_methods {
            let full = crate::compiler::abi::extension_symbol(ty, method);
            if self.lookup(&full).is_none() {
                return Err(format!(
                    "Type `{}` does not satisfy concept `{concept_name}`: missing extended method `.{method}`",
                    ty.to_string()
                ));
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
        let scope = self.stack.last().map_or(&[][..], Vec::as_slice);
        let new = scope.get(since..).unwrap_or_default();
        new.iter().filter_map(|(name, _)| name.strip_prefix(&prefix)).map(Into::into).collect()
    }

    /// How many names the innermost scope has.
    pub fn declared(&self) -> usize {
        self.stack.last().map_or(0, Vec::len)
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

        if self.stack[depth].iter().any(|(n, _)| n == key) {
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
        self.stack
            .iter()
            .enumerate()
            .rev()
            .find(|(_, scope)| scope.iter().any(|(name, _)| name == id))
            .map(|(depth, _)| depth)
    }

    /// The names of the types that exist here.
    pub fn type_names(&self) -> Vec<String> {
        let all = self.stack.iter().flatten();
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
        let scope = self.stack.last().map_or(&[][..], Vec::as_slice);
        match scope.iter().find(|(n, _)| *n == key) {
            None => {}
            // two files of the same namespace can have private ones with the same name
            Some((_, Symbol::Const(_, other, shown))) if *other != file => {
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
        self.stack.push(vec![]);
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
        for scope in self.stack.iter().rev() {
            for (name, symbol) in scope {
                if name == id {
                    return Some(symbol);
                }
            }
        }
        None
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

        top.push((id.to_string(), sym));
    }

    /// Removes the innermost declaration of `id`. If there is none but `id` is
    /// an alias, removes the alias (never the symbol it points to).
    pub fn erase<T: ToString>(&mut self, id: T) {
        let id = id.to_string();

        for scope in self.stack.iter_mut().rev() {
            if let Some(pos) = scope.iter().position(|(name, _)| *name == id) {
                scope.remove(pos);
                return;
            }
        }

        self.aliases.remove(&id);
    }
}
