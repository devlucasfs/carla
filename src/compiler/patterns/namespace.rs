use crate::compiler::{
    abi,
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns,
    scanner::{
        Token,
        TokenKind::{Dot, Identifier},
        PBB,
    },
    symbols::Symbols,
};

/// `namespace name { ... }`
///
/// Like `extend`, it consumes its own `{ ... }` block: it enters the namespace, parses the body
/// with the namespace open (so every declaration is registered under the namespace ABI name and
/// siblings resolve each other) and leaves the namespace again, even when the body fails.
///
/// The body gets NO symbol scope of its own: what it declares has to stay in the table after the
/// `}` so `name.member` can be reached from anywhere.
pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iter: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let Some(Common(identifier)) = iter.next() else {
        return Err("A identifier is needed in a namespace".into());
    };

    let Identifier(name) = &identifier.kind else {
        return Err("A identifier is needed in a namespace".into());
    };

    if syms.extending().is_some() {
        return Err(format!(
            "namespace `{name}` can't be opened inside an `extend` block"
        ));
    }

    if let Some(existing) = syms.resolve(name) {
        return Err(format!(
            "`{name}` already names a symbol (`{}`), so it can't also be a namespace",
            abi::display_name(&existing)
        ));
    }

    let Some(Block(PBB::Brace, body)) = iter.next() else {
        return Err("A code block was expected in a namespace".into());
    };

    syms.enter_namespace(name.clone());
    let path = syms.namespace_path().to_vec();
    let nodes = parse_body(body.as_slice(), syms);
    syms.leave_namespace();

    Ok(Node::Namespace(path, nodes?))
}

fn parse_body(body: &[Context], syms: &mut Symbols) -> Result<Vec<Node>, String> {
    let mut sub = ContextIterator::new(body, 0);
    let mut nodes = vec![];

    while let Some(ctx) = sub.next() {
        let Common(tk) = ctx else {
            return Err("Unexpected `()`/`[]`/`{}` block directly inside a namespace".into());
        };

        nodes.push(patterns::handler(&mut sub, syms, tk).unwrap());
    }

    Ok(nodes)
}

fn at_dot(iter: &mut ContextIterator<'_>) -> bool {
    matches!(iter.peek(), Some(Context::Common(tk)) if tk.kind == Dot)
}

/// Reads a namespace path that starts with the identifier `first` (already consumed):
/// `ns.f`, `ns.inner.T`, ...
///
/// Returns `Ok(None)` without consuming anything when `first` isn't a namespace seen from here
/// or isn't followed by `.`; otherwise consumes up to the member and returns its real symbol
/// and how the user wrote it (`("__carla_abi_ns_2ns_f", "ns.f")`).
///
/// It stops at the first segment that isn't a namespace, so `ns.T.function()` leaves
/// `.function()` for the caller and `ns.value.function()` stays an extended call on `ns.value`.
///
/// `first` is relative to the current namespace: inside `a`, `b.f` finds `a.b.f` before a
/// top-level `b.f`. A value that shadows the name (a local `b`) wins over the namespace.
pub fn read_path(
    first: &str,
    syms: &Symbols,
    iter: &mut ContextIterator<'_>,
) -> Result<Option<(String, String)>, String> {
    if !at_dot(iter) || syms.resolve(first).is_some() {
        return Ok(None);
    }
    let Some(mut path) = syms.resolve_namespace(first) else {
        return Ok(None);
    };

    let mut label = first.to_string();

    loop {
        iter.next(); // the `.`

        let member = match iter.next() {
            Some(Context::Common(tk)) => match &tk.kind {
                Identifier(id) => id,
                _ => return Err(format!("Expected a name after `{label}.`")),
            },
            _ => return Err(format!("Expected a name after `{label}.`")),
        };

        label.push('.');
        label.push_str(member);

        // `path` is always the REAL namespace: if `member` is an alias of one (`krl.xyz` with
        // `set_symbol! xyz = abc;`), keep walking from `abc`, not from `krl.xyz`.
        if at_dot(iter) {
            if let Some(next) = syms.child_namespace(&path, member) {
                path = next;
                continue;
            }
        }

        let name = abi::namespace_symbol(&path, member);
        if syms.lookup(&name).is_none() {
            return Err(format!(
                "namespace `{}` has no `{member}`",
                path.join(".")
            ));
        }
        return Ok(Some((name, label)));
    }
}
