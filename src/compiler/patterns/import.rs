use crate::compiler::{
    iterator::ContextIterator,
    modules::ENTRY,
    nesting::Context::{Block, Common},
    node::Node,
    scanner::{
        PBB::Paren,
        TokenKind::{Dot, Identifier, Semi, String as Str},
    },
    symbols::Symbols,
};

pub fn is_import(it: &ContextIterator<'_>) -> bool {
    matches!(it.peek(), Some(Common(t)) if matches!(&t.kind, Identifier(id) if id == "@import"))
}

/// The `("name");` after an `@import`.
fn name(syms: &Symbols, it: &mut ContextIterator<'_>) -> Result<String, String> {
    if syms.is_local() {
        return Err("an `@import` goes at the top level of a file, not inside a function".into());
    }

    let name = match it.next() {
        Some(Block(Paren, args)) => match args.as_slice() {
            [Common(t)] => match &t.kind {
                Str(name) if !name.is_empty() => Some(name.clone()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let Some(name) = name else {
        return Err("`@import` needs a path between parentheses: `@import(\"lib\")`".into());
    };

    match it.next() {
        Some(Common(t)) if t.kind == Semi => Ok(name),
        Some(Common(t)) if t.kind == Dot => {
            Err("an `@import` doesn't take a path after the `)`: use `name.a.b` in the code".into())
        }
        _ => Err("expected a `;` after the `@import(...)`".into()),
    }
}

/// `..@import("lib");`, after the `..`.
pub fn inline(syms: &mut Symbols, it: &mut ContextIterator<'_>, our: bool) -> Result<Node, String> {
    if !is_import(it) {
        return Err("expected `@import(\"lib\");` after the `..`".into());
    }
    it.next();
    let name = name(syms, it)?;
    syms.import_inline(&name, our)
}

/// `const alias := @import("lib");`, from the `@import`.
pub fn space(
    alias: &str,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
    our: bool,
) -> Result<Node, String> {
    it.next();
    let name = name(syms, it)?;
    syms.import_space(alias, &name, our)
}

/// `@_start`: the entry point of the target, which calls `main`.
pub fn start(syms: &mut Symbols) -> Result<Node, String> {
    if syms.is_local() {
        return Err("`@_start` goes at the top level of a file, not inside a function".into());
    }
    syms.import_inline(ENTRY, false)
}
