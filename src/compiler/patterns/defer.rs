use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{Block, Common},
    node::{Deferred, Node::{self, Expression, STMTDefer}},
    patterns::{expressions, flow},
    scanner::{PBB::Brace, Token, TokenKind::{Semi, Sign, Wild}},
    symbols::Symbols,
    visitor,
};

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let err = "a `defer` needs a call, `_ = ...;` or a `{ ... }` after it".into();
    // `defer { ... }`
    if let Some(Block(Brace, body)) = iterator.peek() {
        iterator.next();
        let mut nodes = visitor::block(body, syms);
        flow::stays(&nodes)?;
        // nobody gets the value of its last line
        if let Some(Expression(_, last)) = nodes.last_mut() {
            *last = false;
        }
        if matches!(iterator.peek(), Some(Common(t)) if t.kind == Semi) {
            iterator.next();
        }
        return Ok(STMTDefer(Deferred::Block(nodes)));
    }
    let Some(Common(next)) = iterator.next() else {
        return Err(err);
    };

    // `defer _ = file.close();`
    if next.kind == Wild && matches!(iterator.peek(), Some(Common(t)) if t.kind == Sign) {
        let Expression(value, _) = expressions::ignored(syms, iterator)? else {
            return Err(err);
        };
        return Ok(STMTDefer(Deferred::Value(value)));
    }

    if !expressions::starts_with(&next.kind) {
        return Err(err);
    }

    let Ok(Expression(expr, eof)) = expressions::work(next, syms, iterator) else {
        return Err(err);
    };

    if eof {
        return Err("A defer is a comptime keyword, it value can't be returned".into());
    }

    expressions::warn_unused(&expr, next);
    Ok(STMTDefer(Deferred::Value(expr)))
}
