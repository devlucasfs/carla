use std::{
    backtrace::Backtrace,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::{
    compiler::{
        abi,
        modules::Modules,
        patterns::{
            bits::{BlockDef, EnumDef, Layout},
            expressions::Expr,
            concept_fn::{self, ConceptFn, Thunk},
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

/// Between the name of a variable that took the place of another and its number (see `redeclare`).
pub const REDECLARED: &str = "__again";

/// The names of a scope, in the order that they were declared. What was erased leaves a hole, so
/// the position of the others doesn't change.
#[derive(Debug, Clone, PartialEq, Default)]
struct Scope {
    names: Vec<Option<(String, Symbol)>>,
    /// Where the first one with each name is.
    first: HashMap<String, usize>,
    /// The variables that took the name of another one, and what they are called in the generated code.
    /// The first one is still there, with its type: a `defer` or a pointer can use it.
    redeclared: HashMap<String, String>,
    /// The names that `@destruct(pointer)` gave to the members of a tuple: each one is a place, not a variable.
    members: HashMap<String, Member>,
}

/// `name` is `pointer -> index .*`.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub pointer: String,
    pub ty: CarlaType,
    pub index: usize,
}

/// What a variable `name` is called in the generated code. Morgana reads a line that starts with one of
/// these words as a statement (`statements`, in its `recognize/parser.hpp`), so `store = alloc i8`
/// isn't a variable there.
pub fn variable_name(name: &str) -> String {
    match name {
        "asm" | "atomic" | "br" | "brez" | "brnz" | "call" | "call_indirect" | "export" | "extern" | "ret"
        | "store" | "storep" | "thread" | "unfold" | "volatile" | "reg_store" | "sreg_store"
        | "vreg_store" | "io_store" | "mem_store" | "reg_set" | "sreg_set" | "vreg_set" | "io_set"
        | "mem_set" => format!("{name}{REDECLARED}"),
        _ => name.to_string(),
    }
}

/// The name that was written, of a variable that has another one in the generated code.
pub fn written_name(name: &str) -> &str {
    name.split(REDECLARED).next().unwrap_or(name)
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
    /// `enum { ... }` and `reg[8] { ... }`: only inside of a type (see `patterns::bits`).
    Enum(Rc<EnumDef>),
    Layout(Rc<Layout>),
    /// `reg { ... }`: only behind a pointer.
    Block(Rc<BlockDef>),
    /// The `T` of a function with concepts, inside of it: a value is the address of its bytes.
    Opaque,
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

/// Starts the reason of an `@error`. With one of these, what the other parsers say of the same code is noise.
pub const DENIED_HERE: &str = "can't be used here:";

#[derive(Debug, Clone, PartialEq)]
pub struct Overload {
    pub symbol: String,
    pub ret: CarlaType,
    pub sig: Signature,
    pub takes_self: bool,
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
    /// The declaration that is being read is of an `extern`.
    external: bool,
    /// The functions that can't be used in this target, and why (`fn() @error("why");`).
    denied: HashMap<String, String>,
    /// Is the function that is being compiled `unsafe!`? And the files that are.
    unsafe_function: bool,
    unsafe_files: HashSet<FileId>,
    /// Symbol aliases. The key is the name as it is declared (already mangled with the
    /// current namespace, like any other symbol): key -> (scope index, real symbol name).
    aliases: HashMap<String, (usize, String)>,
    concepts: HashMap<String, ConceptDef>,
    /// The marker concepts that a type has, by `extend Concept for Type`.
    marked: HashSet<(String, String)>,
    /// The functions with concepts, and the one that is being compiled.
    concept_fns: Vec<Rc<ConceptFn>>,
    concept_fn: Option<Rc<ConceptFn>>,
    type_vars: Vec<(String, CarlaType)>,
    thunks: Vec<Thunk>,
    /// The biggest type that each `T` is, and which `T` is given to which.
    rooms: HashMap<String, i128>,
    room_flows: HashSet<(String, String)>,
    /// The methods with `self` that are in some table, and the ones that are called without it.
    with_self: Vec<(Requirement, String)>,
    statics: Vec<Requirement>,
    /// The declarations, for Morgana, of the functions that can be called above where they are.
    pub forwards: Vec<String>,
    pub modules: Modules,
}

/// `(ret) T.name` or `(ret) T.name(args)`. In the types, `T` is `concept_fn::SELF`.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    pub name: String,
    pub ret: CarlaType,
    pub args: Vec<CarlaType>,
}

impl Requirement {
    /// How it is written, when the type is `ty`.
    pub fn describe(&self, ty: &CarlaType) -> String {
        let me = [(concept_fn::SELF.to_string(), ty.clone())];
        let name = |t: &CarlaType| concept_fn::substitute(t, &me).to_string();
        let args: Vec<_> = self.args.iter().map(name).collect();
        format!("`({}) .{}({})`", name(&self.ret), self.name, args.join(", "))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConceptDef {
    pub name: String,
    pub required: Vec<Requirement>,
    /// The concepts without methods in it: a type only has one by `extend Concept for Type`.
    pub markers: Vec<String>,
}

/// The method of a type that does what a concept asks for.
pub struct Method {
    pub symbol: String,
    pub takes_self: bool,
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

    pub fn define_concept(&mut self, mut def: ConceptDef) -> Result<(), String> {
        let file = self.modules.file();
        let name = def.name.clone();
        // the one of another file is another concept, unless they are the same
        if self.concepts.get(&name).is_some_and(|old| *old != def) && !self.modules.has_concept(file, &name) {
            def.name = self.modules.own_symbol(&name);
            for marker in def.markers.iter_mut().filter(|m| **m == name) {
                *marker = def.name.clone();
            }
        } else if let Some(own) = self.modules.concept(&name).ok().filter(|_| self.modules.has_concept(file, &name)) {
            // a statement can be parsed more than once
            if own != name {
                for marker in def.markers.iter_mut().filter(|m| **m == name) {
                    *marker = own.clone();
                }
                def.name = own;
            }
        }
        // the functions that already use it have the methods of the first one in their tables
        if self.concepts.get(&def.name).is_some_and(|old| *old != def) {
            return Err(format!("there is already another concept called `{name}`"));
        }
        self.modules.add_concept(&name, &def.name);
        self.concepts.insert(def.name.clone(), def);
        Ok(())
    }

    /// More than one function with concepts can have the same name, with other parameters.
    pub fn define_concept_fn(&mut self, f: ConceptFn) -> Result<(), String> {
        let old = self.concept_fns.iter().position(|old| old.symbol == f.symbol);
        if old.is_some_and(|i| !self.concept_fns[i].same_place(&f)) {
            return Err("is already defined with the same parameters".into());
        }
        self.push_global(&f.symbol, Symbol::Variable(Some(Box::new(f.ret.clone())), true, true));
        match old {
            // a statement can be parsed more than once
            Some(i) => self.concept_fns[i] = Rc::new(f),
            None => self.concept_fns.push(Rc::new(f)),
        }
        Ok(())
    }

    pub fn concept_fns_of(&self, name: &str) -> Vec<Rc<ConceptFn>> {
        let name = self.canonical(name);
        self.concept_fns.iter().filter(|f| f.base == name).cloned().collect()
    }

    pub fn all_concept_fns(&self) -> Vec<Rc<ConceptFn>> {
        self.concept_fns.clone()
    }

    /// The one that is being compiled.
    pub fn concept_fn(&self) -> Option<&Rc<ConceptFn>> {
        self.concept_fn.as_ref()
    }

    pub fn set_concept_fn(&mut self, f: Option<Rc<ConceptFn>>) {
        self.concept_fn = f;
    }

    /// Declares `name` where all the scopes see it.
    pub fn push_global(&mut self, name: &str, symbol: Symbol) {
        if let Some(global) = self.stack.first_mut().filter(|s| !s.has(name)) {
            global.push(name.to_string(), symbol);
        }
    }

    pub fn add_thunk(&mut self, thunk: Thunk, ret: CarlaType) {
        if !self.thunks.iter().any(|t| t.symbol == thunk.symbol) {
            self.push_global(&thunk.symbol, Symbol::Variable(Some(Box::new(ret)), true, true));
            self.thunks.push(thunk);
        }
    }

    pub fn take_thunks(&mut self) -> Vec<Thunk> {
        std::mem::take(&mut self.thunks)
    }

    /// The parameter `key` receives a type of `size` bytes.
    pub fn room_for(&mut self, key: String, size: i128) {
        let most = self.rooms.entry(key).or_default();
        *most = size.max(*most);
    }

    /// The parameter `to` receives whatever `from` is.
    pub fn room_flows(&mut self, from: String, to: String) {
        self.room_flows.insert((from, to));
    }

    /// The biggest size of each parameter.
    pub fn rooms(&self) -> HashMap<String, i128> {
        let mut sizes = self.rooms.clone();
        loop {
            let mut changed = false;
            for (from, to) in &self.room_flows {
                let size = sizes.get(from).copied().unwrap_or(0);
                if size > sizes.get(to).copied().unwrap_or(0) {
                    sizes.insert(to.clone(), size);
                    changed = true;
                }
            }
            if !changed {
                return sizes;
            }
        }
    }

    pub fn note_method(&mut self, need: &Requirement, ty: &CarlaType, takes_self: bool) {
        let new = (need.clone(), ty.to_string());
        if takes_self && !self.with_self.contains(&new) {
            self.with_self.push(new);
        }
    }

    pub fn note_static(&mut self, need: &Requirement) {
        if !self.statics.contains(need) {
            self.statics.push(need.clone());
        }
    }

    /// `T.name()` has no `self` to give to a method that wants one.
    pub fn check_statics(&self) -> Result<(), String> {
        match self.with_self.iter().find(|(need, _)| self.statics.contains(need)) {
            None => Ok(()),
            Some((need, ty)) => Err(format!(
                "a function calls `T.{0}(...)` without a value, but the `.{0}` of `{ty}` has a `self`",
                need.name
            )),
        }
    }

    /// What `T` is in the function that is being compiled.
    pub fn type_var(&self, name: &str) -> Option<&CarlaType> {
        self.type_vars.iter().find(|(v, _)| v == name).map(|(_, ty)| ty)
    }

    /// Returns the ones it had before.
    pub fn set_type_vars(&mut self, vars: Vec<(String, CarlaType)>) -> Vec<(String, CarlaType)> {
        std::mem::replace(&mut self.type_vars, vars)
    }

    pub fn get_concept(&self, name: &str) -> Option<&ConceptDef> {
        self.concepts.get(&self.modules.concept(name).ok()?)
    }

    /// The concept `name` of this file, by the name that it has in the whole program.
    pub fn concept_name(&self, name: &str) -> Result<String, String> {
        self.modules.concept(name)
    }

    /// What the concepts `names` ask for together, each thing once, and the markers in them.
    pub fn requirements(&self, names: &[String]) -> Result<(Vec<Requirement>, Vec<String>), String> {
        let mut all: (Vec<Requirement>, Vec<String>) = Default::default();
        for name in names {
            let known = self.concepts.get(&self.modules.concept(name)?);
            let def = known.ok_or_else(|| format!("Unknown concept `{name}`"))?;
            for need in &def.required {
                if !all.0.contains(need) {
                    all.0.push(need.clone());
                }
            }
            for marker in &def.markers {
                if !all.1.contains(marker) {
                    all.1.push(marker.clone());
                }
            }
        }
        Ok(all)
    }

    /// `extend Concept for Type`: from here on the type has the markers of the concept.
    pub fn mark(&mut self, concept: &str, ty: &CarlaType) -> Result<(), String> {
        let (_, markers) = self.requirements(&[concept.to_string()])?;
        self.marked.extend(markers.into_iter().map(|m| (m, ty.to_string())));
        Ok(())
    }

    /// The method of `ty` for `need`.
    pub fn method_for(&self, ty: &CarlaType, need: &Requirement) -> Result<Method, String> {
        let full = abi::extension_symbol(ty, &need.name);
        let found: Vec<(CarlaType, Vec<CarlaType>, Method)> = match self.overloads_of(&full) {
            all if !all.is_empty() => all
                .into_iter()
                .filter(|o| o.sig.variadic.is_none())
                .map(|o| (o.ret, o.sig.fixed, Method { symbol: o.symbol, takes_self: o.takes_self }))
                .collect(),
            _ => match self.lookup(&full) {
                Some(Symbol::ExternFunction(ret, args) | Symbol::UnfoldFunction(ret, args)) => {
                    let method = Method { symbol: full, takes_self: true };
                    vec![(*ret.clone(), Signature::new(args, false).fixed, method)]
                }
                _ => vec![],
            },
        };
        if found.is_empty() {
            return Err(format!("missing extended method `.{}`", need.name));
        }

        let me = [(concept_fn::SELF.to_string(), ty.clone())];
        let name = |t: &CarlaType| concept_fn::substitute(t, &me).to_string();
        let ret = name(&need.ret);
        let args: Vec<_> = need.args.iter().map(name).collect();
        found
            .into_iter()
            .find(|(got, sig, _)| got.to_string() == ret && sig.iter().map(CarlaType::to_string).eq(args.iter().cloned()))
            .map(|(_, _, method)| method)
            .ok_or_else(|| format!("it has a `.{}`, but not a {}", need.name, need.describe(ty)))
            .and_then(|method| {
                self.check_denied(&method.symbol, &format!("{}.{}", ty.to_string(), need.name))?;
                Ok(method)
            })
    }

    pub fn check_concept(&self, name: &str, ty: &CarlaType) -> Result<(), String> {
        let (needs, markers) = self.requirements(&[name.to_string()])?;
        let fail =
            |why: String| Err(format!("Type `{}` does not satisfy concept `{}`: {why}", ty.to_string(), abi::display_name(name)));

        // what the function that is being compiled knows of its own `T`
        if ty.is_opaque() {
            let vars = self.concept_fn.as_ref().map(|f| f.vars.clone()).unwrap_or_default();
            let own = vars.into_iter().find(|(v, _)| ty.base_id() == Some(v)).map(|(_, own)| own);
            let (has, marked) = self.requirements(&own.unwrap_or_default())?;
            if let Some(need) = needs.iter().find(|n| !has.contains(n)) {
                return fail(format!("its concepts here have no {}", need.describe(ty)));
            }
            if let Some(marker) = markers.iter().find(|m| !marked.contains(m)) {
                return fail(format!("its concepts here don't include `{}`", abi::display_name(marker)));
            }
            return Ok(());
        }

        for need in &needs {
            if let Err(why) = self.method_for(ty, need) {
                return fail(why);
            }
        }
        match markers.iter().find(|m| !self.marked.contains(&((*m).clone(), ty.to_string()))) {
            Some(m) => fail(format!("there is no `extend {} for {} {{}}`", abi::display_name(m), ty.to_string())),
            None => Ok(()),
        }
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
    /// it) since the innermost scope had `since` of them, with their symbols. The ones of the namespace
    /// `own` are also of here: another file already had the name.
    pub fn declared_since(&self, since: usize, own: &str) -> Vec<(String, String)> {
        let prefix = self.declared_name("");
        let own = abi::namespace_symbol(&[own.to_string()], "");
        let scope = self.stack.last().map_or(&[][..], |s| s.names.as_slice());
        let new = scope.get(since..).unwrap_or_default();
        let name = |symbol: &str| match symbol.strip_prefix(&own) {
            None if self.namespacing.is_empty() && symbol.starts_with(abi::PREFIX) => None,
            None => symbol.strip_prefix(&prefix).map(String::from),
            Some(name) => Some(name.to_string()),
        };
        new.iter().flatten().filter_map(|(symbol, _)| Some((name(symbol)?, symbol.clone()))).collect()
    }

    /// The aliases of symbols that are directly in the namespace where we are.
    pub fn inner_aliases(&self) -> Vec<(String, String)> {
        let prefix = self.declared_name("");
        let here = |name: &str| !self.namespacing.is_empty() || !name.starts_with(abi::PREFIX);
        let all = self.aliases.iter().filter(|(name, _)| here(name));
        all.filter_map(|(name, (_, real))| Some((name.strip_prefix(&prefix)?.to_string(), real.clone()))).collect()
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

    /// Makes `name` a name of the symbol `real` in the namespace where we are.
    pub fn bring(&mut self, name: &str, real: &str) -> Result<(), String> {
        if let Some(Symbol::Const(_, _, our)) = self.lookup(real) {
            // at the top only its file and who imports it know a constant (see `Modules`)
            if !our || self.namespacing.is_empty() {
                return Ok(());
            }
        }
        let key = self.declared_name(name);
        // an `extern` or an `export` has this name in any place
        let raw = matches!(self.lookup_raw(&key), Some(Symbol::ExternFunction(..)))
            || self.overloads_of(real).iter().any(|o| o.symbol == key);
        if raw { Ok(()) } else { self.alias(&key, real) }
    }

    // ------------------------------------------------------------ symbols + aliases

    /// The name `name` gets when declared here (mangled with the current namespace).
    pub fn declared_name(&self, name: &str) -> String {
        if self.namespacing.is_empty() {
            name.to_string()
        } else {
            abi::namespace_symbol(&self.namespacing, name)
        }
    }

    /// A new variable `id`, in the place of another one that has the name. Returns its real name, and the
    /// one that it takes the place of, if that was of this same scope.
    pub fn redeclare(&mut self, id: &str, ty: &CarlaType) -> (String, Option<String>) {
        static NEXT: AtomicUsize = AtomicUsize::new(1);

        let top = self.stack.len().saturating_sub(1);
        let old = self.resolve(id).filter(|old| self.scope_depth_of(old) == Some(top));
        let real = format!("{id}{REDECLARED}{}", NEXT.fetch_add(1, Ordering::Relaxed));
        self.push(&real, Symbol::Variable(Some(Box::new(ty.clone())), true, false));
        if let Some(scope) = self.stack.last_mut() {
            scope.redeclared.insert(id.to_string(), real.clone());
        }
        (real, old)
    }

    /// A name for a member, in the scope where we are. An inner variable can still hide it.
    pub fn name_member(&mut self, name: &str, member: Member) -> Result<(), String> {
        let taken = [name, &variable_name(name)].into_iter().any(|n| self.is_local_name(n));
        if taken || self.has_member_here(name) {
            return Err(format!("{name} is already known"));
        }
        if let Some(scope) = self.stack.last_mut() {
            scope.members.insert(name.to_string(), member);
        }
        Ok(())
    }

    pub fn has_member_here(&self, name: &str) -> bool {
        self.stack.last().is_some_and(|scope| scope.members.contains_key(name))
    }

    /// What `name` is a name of, when no variable of an inner scope has it.
    pub fn member(&self, name: &str) -> Option<&Member> {
        let depth = self.stack.iter().rposition(|scope| scope.members.contains_key(name))?;
        let again = self.stack.iter().rposition(|scope| scope.redeclared.contains_key(name));
        let variable = self.depth_of(name).max(self.depth_of(&variable_name(name))).max(again);
        if variable.is_some_and(|other| other > depth) {
            return None;
        }
        self.stack[depth].members.get(name)
    }

    pub fn resolve(&self, id: &str) -> Option<String> {
        let depth = self.stack.iter().rposition(|scope| scope.redeclared.contains_key(id));
        let variable = variable_name(id);
        let own = self.depth_of(id).max(self.depth_of(&variable));
        if let Some(depth) = depth.filter(|d| own.is_none_or(|own| *d >= own)) {
            return self.stack[depth].redeclared.get(id).cloned();
        }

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
        if variable != id {
            consider(variable, &mut best);
        }

        // um alias resolve para o símbolo original: é ele que vai para o código gerado
        let found = best.map(|(_, name)| self.canonical(&name));
        self.choose(self.modules.file(), id, found)
    }

    pub fn exists(&self, symbol: &str) -> bool {
        self.lookup_raw(symbol).is_some()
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
    /// symbol, already resolved; an alias of an alias is followed down to
    /// the original, so the alias always stands for the real symbol.
    pub fn alias(&mut self, key: &str, target: &str) -> Result<(), String> {
        let real = self.canonical(target);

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

    /// Says if the next function is `unsafe!`, and returns what the one before was.
    pub fn set_unsafe(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.unsafe_function, on)
    }

    /// `unsafe!;` in the file that is being compiled.
    pub fn mark_unsafe_file(&mut self) {
        self.unsafe_files.insert(self.modules.file());
    }

    /// Can a `var` take the name of another variable without a warning?
    pub fn is_unsafe(&self) -> bool {
        self.unsafe_function || self.unsafe_files.contains(&self.modules.file())
    }

    pub fn mark_export(&mut self) {
        self.exporting = true;
    }

    /// Returns what it was before.
    pub fn set_external(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.external, on)
    }

    pub fn external(&self) -> bool {
        self.external
    }

    pub fn exporting(&self) -> bool {
        self.exporting
    }

    pub fn clear_export(&mut self) {
        self.exporting = false;
    }

    /// Is it one of the functions that share a name? Norn only declares the name, and not each one of them.
    pub fn is_overload(&self, symbol: &str) -> bool {
        self.overloads.values().any(|all| all.len() > 1 && all.iter().any(|o| o.symbol == symbol))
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

    pub fn deny(&mut self, symbol: &str, why: Option<String>) {
        match why {
            Some(why) => self.denied.insert(symbol.to_string(), why),
            None => self.denied.remove(symbol),
        };
    }

    /// An error when `symbol`, that the program calls `label`, has an `@error` in the place of its body.
    pub fn check_denied(&self, symbol: &str, label: &str) -> Result<(), String> {
        match self.denied.get(symbol) {
            Some(why) => Err(format!("`{label}` {DENIED_HERE} {why}")),
            None => Ok(()),
        }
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
                probe::typed(written_name(&id.to_string()), ty);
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
