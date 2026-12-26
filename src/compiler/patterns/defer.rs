use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node::{self, Expression, STMTDefer},
    patterns::expressions,
    scanner::{Token, TokenKind::{Sign, Wild}},
    symbols::Symbols,
};

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let err = "Enter a valid expression after defer".into();
    let Some(Common(next)) = iterator.next() else {
        return Err(err);
    };

    // `defer _ = file.close();`
    if next.kind == Wild && matches!(iterator.peek(), Some(Common(t)) if t.kind == Sign) {
        let Expression(value, _) = expressions::ignored(syms, iterator)? else {
            return Err(err);
        };
        return Ok(STMTDefer(value));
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
    Ok(STMTDefer(expr))
}
