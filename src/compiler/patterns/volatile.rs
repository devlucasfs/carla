use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{Block, Common},
    node::Node,
    scanner::{PBB::Brace, TokenKind::Semi},
    symbols::Symbols,
    visitor,
};

/// `volatile! { ... }`: each access to the memory in the block is done, and in the order it's written.
pub fn work(syms: &mut Symbols, iterator: &mut ContextIterator<'_>) -> Result<Node, String> {
    let Some(Block(Brace, body)) = iterator.next() else {
        return Err("Expected `{ ... }` after `volatile!`".into());
    };
    let nodes = visitor::block(body, syms);

    if matches!(iterator.peek(), Some(Common(t)) if t.kind == Semi) {
        iterator.next();
    }
    if matches!(nodes.last(), Some(Node::Expression(_, true))) && iterator.remaining() > 0 {
        return Err("a `volatile! { ... }` only has a value when it's the last thing of its block: add the `;`".into());
    }
    Ok(Node::Volatile(nodes))
}
