//! Where a list of statements goes when it ends.
use crate::compiler::{
    nesting::Context::{self, Block, Common},
    node::Node,
    panic,
    patterns::{expressions::{Compiled, Expr}, for_loop::ForLoop, switch::SwitchStmt},
    scanner::Token,
};

fn is_true(cond: &Compiled) -> bool {
    matches!(cond, Compiled::Const(Expr::Boolean(true, _)))
}

/// Does it always end the function before its end? The value of a block, without a `;`, does it too.
pub fn leaves(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::STMTReturn(_) | Node::STMTReturnTuple(_) | Node::STMTReturnVoid(_) | Node::Expression(_, true) => true,
        Node::Expression(e, false) => matches!(e.expr(), Expr::Machine(name, ..) if name == panic::RAISE),
        Node::Conditional(c) => match &c.cond {
            Compiled::Const(Expr::Boolean(taken, _)) if c.init.is_none() => match (taken, &c.otherwise) {
                (true, _) => leaves(&c.then),
                (false, other) => other.as_ref().is_some_and(|o| leaves(o)),
            },
            _ => leaves(&c.then) && c.otherwise.as_ref().is_some_and(|o| leaves(o)),
        },
        Node::Switch(s) => s.cases.iter().all(|c| leaves(&c.body)) && s.default.as_ref().map_or_else(|| has_all(s), |d| leaves(d)),
        Node::While(w) => w.init.is_none() && is_true(&w.cond) && !breaks(&w.body),
        Node::Repeat(r) => leaves(&r.body) && !breaks(&r.body) || is_true(&r.cond) && !breaks(&r.body),
        Node::For(ForLoop::C { cond, bind: None, body, .. }) => cond.as_ref().is_none_or(is_true) && !breaks(body),
        Node::Volatile(nodes) => leaves(nodes),
        _ => false,
    })
}

/// A `switch` of an `enum` with a `case` for each one of its names needs no `default`.
fn has_all(s: &SwitchStmt) -> bool {
    let ty = s.expr.expr().ty();
    let Some(def) = ty.enum_def() else { return false };
    let seen: Vec<i128> = s.cases.iter().filter(|c| c.guard.is_none()).flat_map(|c| &c.patterns).filter_map(|p| match p.expr() {
        Expr::Integer(v, _) => Some(*v),
        Expr::Name(name) => def.value(name),
        _ => None,
    }).collect();
    def.names.iter().all(|(_, v)| seen.contains(v))
}

/// Is there a `break` of this loop, and not of one inside of it?
fn breaks(nodes: &[Node]) -> bool {
    finds(nodes, false, &|n| matches!(n, Node::Break))
}

/// Looks in the blocks too, and in the loops only if `loops`.
fn finds(nodes: &[Node], loops: bool, is: &dyn Fn(&Node) -> bool) -> bool {
    let inside = |nodes: &[Node]| finds(nodes, loops, is);
    nodes.iter().any(|node| is(node) || match node {
        Node::Conditional(c) => inside(&c.then) || c.otherwise.as_ref().is_some_and(|o| inside(o)),
        Node::Switch(s) => s.cases.iter().any(|c| inside(&c.body)) || s.default.as_ref().is_some_and(|d| inside(d)),
        Node::Volatile(nodes) | Node::BlockDecl(_, nodes) => inside(nodes),
        Node::While(w) => loops && inside(&w.body),
        Node::Repeat(r) => loops && inside(&r.body),
        Node::For(ForLoop::C { body, .. } | ForLoop::Range { body, .. }) => loops && inside(body),
        _ => false,
    })
}

/// A `defer { ... }` runs when its block is already ending: it can't choose another way out.
pub fn stays(nodes: &[Node]) -> Result<(), String> {
    if finds(nodes, true, &|n| matches!(n, Node::STMTReturn(_) | Node::STMTReturnTuple(_) | Node::STMTReturnVoid(_))) {
        return Err("a `defer { ... }` can't have a `return`: it runs when the function, or the block, is already leaving".into());
    }
    if finds(nodes, false, &|n| matches!(n, Node::Break | Node::Continue)) {
        return Err("a `defer { ... }` can't end the loop where it is".into());
    }
    if finds(nodes, true, &|n| matches!(n, Node::STMTDefer(_))) {
        return Err("a `defer` can't have another one inside".into());
    }
    Ok(())
}

/// The last word of a body, where an error about its end is shown.
pub fn last_token(body: &[Context]) -> Option<&Token> {
    body.iter().rev().find_map(|c| match c {
        Common(token) => Some(token),
        Block(_, inside) => last_token(inside),
    })
}
