//! What the language server (`crate::lsp`) sees of a compilation: where each error is, and what each
//! file declares. Without [`start`] every function here does nothing, and an error ends the process.
//!
//! With it, an error is written down and unwinds to the nearest [`attempt`], so one in the body of a
//! function doesn't hide the ones of the next functions.

use std::{
    cell::RefCell,
    collections::HashMap,
    panic::{self, AssertUnwindSafe},
};

use crate::compiler::{
    patterns::types::CarlaType,
    scanner::{FileId, Token, TokenKind::Identifier, file_path, intern_file},
    symbols::{DENIED_HERE, Symbols},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Loc {
    pub file: FileId,
    /// Both start at 1, and the column counts characters.
    pub line: isize,
    pub column: isize,
}

impl From<&Token> for Loc {
    fn from(t: &Token) -> Self {
        Self { file: t.file, line: t.line, column: t.column }
    }
}

#[derive(Debug, Clone)]
pub struct Diag {
    pub at: Option<Loc>,
    pub message: String,
    pub warning: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    Function,
    Variable,
    Parameter,
    Constant,
    Type,
    Module,
}

#[derive(Debug, Clone)]
pub struct Decl {
    pub what: What,
    pub at: Loc,
    pub name: String,
    /// The type of a value, what a function returns, or what the name of a type stands for.
    pub ty: Option<String>,
    /// `int a, c_strz b`
    pub params: String,
    /// The type that an extended function belongs to.
    pub owner: Option<String>,
    /// The function has a `self`.
    pub method: bool,
    /// The namespace where it is; of a module, the one that it names.
    pub space: Vec<String>,
    /// The other ones where it also has its name: a file can be imported in more than one way.
    pub also: Vec<Vec<String>>,
    /// Is it inside a function?
    pub local: bool,
    pub our: bool,
}

#[derive(Default)]
pub struct Probe {
    /// What the editor has open: it wins over the file in the disk.
    pub texts: HashMap<String, String>,
    pub here: Option<Loc>,
    pub diags: Vec<Diag>,
    pub decls: Vec<Decl>,
}

thread_local! {
    static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

/// What unwinds after an error that is already written down.
struct Stop;

fn with<T>(f: impl FnOnce(&mut Probe) -> T) -> Option<T> {
    PROBE.with(|p| p.borrow_mut().as_mut().map(f))
}

pub fn start(texts: HashMap<String, String>) {
    PROBE.with(|p| *p.borrow_mut() = Some(Probe { texts, ..Default::default() }));
    panic::set_hook(Box::new(|_| {}));
}

pub fn finish() -> Probe {
    PROBE.with(|p| p.borrow_mut().take()).unwrap_or_default()
}

pub fn on() -> bool {
    PROBE.with(|p| p.borrow().is_some())
}

/// The text of a file, as the editor has it.
pub fn text(path: &str) -> Option<String> {
    with(|p| p.texts.get(path).cloned()).flatten()
}

pub fn here(at: Loc) {
    // the compiler also parses names of types that it writes by itself
    if on() && file_path(at.file) != "<root>" {
        with(|p| p.here = Some(at));
    }
}

/// Nothing of this file was parsed yet.
pub fn reading(path: &str) {
    if on() {
        let file = intern_file(path);
        with(|p| p.here = Some(Loc { file, line: 0, column: 0 }));
    }
}

/// Writes the error down and leaves. It only comes back when there is no probe.
pub fn fail(message: &str) {
    if with(|p| p.diags.push(Diag { at: p.here, message: message.to_string(), warning: false })).is_some() {
        panic::resume_unwind(Box::new(Stop));
    }
}

/// Writes a warning down. Without a probe it does nothing, and gives `false`.
pub fn warn(at: Loc, message: &str) -> bool {
    with(|p| p.diags.push(Diag { at: Some(at), message: message.to_string(), warning: true })).is_some()
}

/// No parser took the statement that starts at `token`. The last error is of the parser that got
/// furthest in most statements.
pub fn syntax(token: &Token, errors: &[(&str, String)]) {
    if !on() {
        return;
    }
    here(token.into());
    let denied = errors.iter().filter(|(_, message)| message.contains(DENIED_HERE));
    if let Some((_, denied)) = denied.min_by_key(|(_, message)| message.len()) {
        return fail(denied);
    }
    let mut lines: Vec<&str> = vec![];
    for (_, message) in errors.iter().rev() {
        if !lines.iter().any(|l| l.contains(message.as_str()) || message.contains(l)) {
            lines.push(message);
        }
    }
    // every name was also tried as a type
    if lines.iter().any(|l| !l.starts_with("Unknown type")) {
        lines.retain(|l| !l.starts_with("Unknown type"));
    }
    let message = match lines.as_slice() {
        [] => format!("unexpected {:?}", token.kind),
        [one] => one.to_string(),
        [first, rest @ ..] => format!("{first}\n\nor: {}", rest.join("\nor: ")),
    };
    fail(&message);
}

/// Runs `f`; `None` if there was an error in it.
pub fn attempt<T>(f: impl FnOnce() -> T) -> Option<T> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => Some(value),
        Err(why) => {
            if !why.is::<Stop>() {
                let text = why
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| why.downcast_ref::<&str>().copied())
                    .unwrap_or("panic");
                let message = format!("the compiler doesn't understand this ({text})");
                with(|p| p.diags.push(Diag { at: p.here, message, warning: false }));
            }
            None
        }
    }
}

/// Where each node of a body starts, for the errors that only show up when its code is generated.
pub fn lines(tokens: Vec<Loc>) -> Option<crate::compiler::node::Node> {
    (on() && !tokens.is_empty()).then(|| crate::compiler::node::Node::Lines(tokens))
}

pub fn declare(what: What, token: &Token, ty: Option<&CarlaType>, syms: &Symbols) {
    if !on() {
        return;
    }
    let Identifier(name) = &token.kind else { return };
    let decl = Decl {
        what,
        at: token.into(),
        name: name.clone(),
        ty: ty.map(CarlaType::to_string),
        params: String::new(),
        owner: None,
        method: false,
        space: syms.namespace_path().to_vec(),
        also: vec![],
        local: matches!(what, What::Variable | What::Parameter) || syms.is_local(),
        our: false,
    };
    with(|p| p.decls.push(decl));
}

/// What `file` declares in the namespace `from` is also in `to`.
pub fn also(file: FileId, from: &[String], to: &[String]) {
    with(|p| {
        let of = |d: &&mut Decl| d.at.file == file && d.what != What::Module && d.space == from;
        p.decls.iter_mut().filter(of).for_each(|d| d.also.push(to.to_vec()));
    });
}

/// Changes the last declaration.
pub fn last(f: impl FnOnce(&mut Decl)) {
    with(|p| p.decls.last_mut().map(f));
}

/// The type of a `let` is only known after its value.
pub fn typed(name: &str, ty: &CarlaType) {
    with(|p| {
        let mut recent = p.decls.iter_mut().rev().take(200);
        if let Some(decl) = recent.find(|d| d.name == name && d.ty.is_none()) {
            decl.ty = Some(ty.to_string());
        }
    });
}

/// Is the code that is being compiled of the user, and not of the libraries of Carla? The ones that
/// come with it have no errors to look for one by one.
pub fn in_user_code() -> bool {
    with(|p| p.here).flatten().is_some_and(|at| !is_library(at.file))
}

pub fn is_library(file: FileId) -> bool {
    file_path(file).replace('\\', "/").contains("/.carla/libs/")
}
