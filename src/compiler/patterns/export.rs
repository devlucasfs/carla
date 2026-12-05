use crate::compiler::{iterator::ContextIterator, node::Node, scanner::Token, symbols::Symbols};

/// `export` marks the NEXT declaration: its symbol is emitted raw, with no ABI mangling
/// (no extension prefix and no overload suffix). `declaration::work` consumes the mark.
pub fn work(
    _: &Token,
    syms: &mut Symbols,
    _: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    syms.mark_export();
    Ok(Node::Export)
}
