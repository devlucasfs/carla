use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node,
    patterns::{expressions, import, types},
    probe::{self, What},
    scanner::TokenKind::{Colon, Identifier, Semi, Sign, Walrus},
    symbols::Symbols,
};

/// `const name := value;`, `const name: type = value;` and `const name := @import("lib");`
///
/// A constant isn't in memory: each use of it is the value itself, so a literal still adapts to
/// the type it is used with. It belongs to its file, and `our const` also shows it to the files
/// that import it. Inside a function it ends with the block.
pub fn work(
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
    our: bool,
) -> Result<Node, String> {
    let token = it.peek();
    let name = match it.next() {
        Some(Common(t)) => match &t.kind {
            Identifier(name) => name.clone(),
            _ => return Err("a `const` needs a name: `const name := value;`".into()),
        },
        _ => return Err("a `const` needs a name: `const name := value;`".into()),
    };

    let ty = match it.next() {
        Some(Common(t)) if t.kind == Walrus => None,
        Some(Common(t)) if t.kind == Colon => {
            let Some(Common(first)) = it.next() else {
                return Err(format!("expected a type after `const {name}:`"));
            };
            let Node::InternalType(ty) = types::work(first, syms, it)? else {
                unreachable!("types::work always returns an InternalType");
            };
            match it.next() {
                Some(Common(t)) if t.kind == Sign => Some(ty),
                _ => return Err(format!("expected `=` after the type of the const `{name}`")),
            }
        }
        _ => {
            return Err(format!(
                "expected `:=` after `const {name}` (or a type: `const {name}: int = 5;`)"
            ));
        }
    };

    if let Some(Common(token)) = token {
        probe::declare(What::Constant, token, ty.as_ref(), syms);
        probe::last(|d| d.our = our);
    }

    if ty.is_none() && import::is_import(it) {
        return import::space(&name, syms, it, our);
    }

    let value = expressions::constant_value(syms, it, ty.as_ref())
        .map_err(|e| format!("const `{name}`: {e}"))?;
    probe::last(|d| d.ty = Some(value.ty().to_string()));
    match it.next() {
        Some(Common(t)) if t.kind == Semi => {}
        _ => return Err(format!("expected a `;` after the value of the const `{name}`")),
    }

    if syms.is_local() {
        if our {
            return Err(format!("`our const {name}` goes at the top level, not inside a function"));
        }
        syms.push_constant(&[], &name, value, false)?;
    } else {
        syms.add_constant(&name, value, our)?;
    }
    Ok(Node::Nop)
}
