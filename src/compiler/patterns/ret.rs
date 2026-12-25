use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node::{self, STMTReturn, STMTReturnTuple, STMTReturnVoid},
    patterns::expressions,
    scanner::{
        Token,
        TokenKind::{Comma, Semi},
    },
    symbols::Symbols,
};

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    match iterator.peek() {
        Some(Common(tk)) if tk.kind == Semi => {
            iterator.next();
            return Ok(STMTReturnVoid(false));
        }
        Some(Common(tk)) if expressions::starts_with(&tk.kind) => {}
        _ => return Err("Expected `;` or a value after `return`".into()),
    }

    let mut values = vec![expressions::parse(syms, iterator)?];

    while matches!(iterator.peek(), Some(Common(tk)) if tk.kind == Comma) {
        iterator.next();
        // `return a,;`: a tuple with one element
        if values.len() == 1 && matches!(iterator.peek(), Some(Common(tk)) if tk.kind == Semi) {
            iterator.next();
            return Ok(STMTReturnTuple(values));
        }
        values.push(expressions::parse(syms, iterator)?);
    }

    match iterator.next() {
        Some(Common(tk)) if tk.kind == Semi => {}
        _ => return Err("A return is a comptime keyword, it value can't be returned".into()),
    }

    if values.len() == 1 {
        Ok(STMTReturn(values.remove(0)))
    } else {
        Ok(STMTReturnTuple(values))
    }
}

/// `_`: the implicit form of `return;`. Like any implicit return, it is the last thing of its block
/// and has no `;`.
pub fn wild(iterator: &mut ContextIterator<'_>) -> Result<Node, String> {
    match iterator.peek() {
        None => Ok(STMTReturnVoid(true)),
        Some(Common(tk)) if tk.kind == Semi => {
            Err("the implicit return `_` has no `;`: write `_` or `return;`".into())
        }
        _ => Err("the implicit return `_` has to be the last thing of its block".into()),
    }
}
