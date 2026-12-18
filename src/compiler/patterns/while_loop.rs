use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node,
    patterns::{
        binding::{self, Binding},
        body,
        expressions::{self, Compiled},
    },
    scanner::{
        Keywords::While,
        Token,
        TokenKind::{Keyword, Semi},
    },
    symbols::Symbols,
};

#[derive(Debug, Clone, PartialEq)]
pub struct WhileLoop {
    pub init: Option<Binding>,
    pub cond: Compiled,
    pub body: Vec<Node>,
}

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let opened = binding::peek(it) == Some(true);
    if opened {
        syms.push_scope();
    }
    let out = header_and_body(syms, it);
    if opened {
        syms.pop_scope();
    }
    out.map(Node::While)
}

fn header_and_body(
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<WhileLoop, String> {
    let init = if binding::peek(it).is_some() {
        Some(binding::work(syms, it)?)
    } else {
        None
    };

    let cond = expressions::parse(syms, it)?;
    expressions::require_bool(&cond, syms, "the condition of a `while`")?;

    let body = body::looped(syms, it)?;
    Ok(WhileLoop { init, cond, body })
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepeatLoop {
    pub cond: Compiled,
    pub body: Vec<Node>,
}

pub fn repeat_work(
    _: &Token,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let body = body::looped(syms, it)?;

    match it.next() {
        Some(Common(tk)) if tk.kind == Keyword(While) => {}
        _ => return Err("Expected `while` after `repeat` body".into()),
    }

    let cond = expressions::parse(syms, it)?;
    expressions::require_bool(&cond, syms, "the condition of a `repeat ... while`")?;

    match it.next() {
        Some(Common(tk)) if tk.kind == Semi => {}
        _ => return Err("Expected `;` after `repeat ... while` condition".into()),
    }

    Ok(Node::Repeat(RepeatLoop { cond, body }))
}
