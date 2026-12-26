use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{Block, Common},
    node::Node::{self, Expression},
    patterns::{
        binding::{self, Binding},
        body,
        expressions::{self, Compiled, Expr},
        types::CarlaType,
    },
    scanner::{
        Keywords::{Else, If},
        PBB::Brace,
        Token,
        TokenKind::{Colon, Keyword, Semi},
    },
    symbols::Symbols,
    visitor,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Conditional {
    pub init: Option<Binding>,
    pub cond: Compiled,
    pub then: Vec<Node>,
    pub otherwise: Option<Vec<Node>>,
    pub ty: Option<CarlaType>,
}

impl Conditional {
    /// The value of each branch. One that is an `if` has more than one.
    pub fn values(&self) -> Vec<&Expr> {
        let branches = [Some(&self.then), self.otherwise.as_ref()];
        branches.into_iter().flatten().flat_map(|nodes| values(nodes)).collect()
    }

    /// Does it only choose between constants?
    pub fn is_literal(&self) -> bool {
        self.ty.is_some() && self.values().into_iter().all(Expr::is_const)
    }

    /// Gives another type to the constants it chooses between.
    pub fn adapt(&mut self, to: &CarlaType) -> Result<(), String> {
        adapt(&mut self.then, to)?;
        if let Some(other) = &mut self.otherwise {
            adapt(other, to)?;
        }
        self.ty = value_ty(&self.then);
        Ok(())
    }
}

fn value_ty(body: &[Node]) -> Option<CarlaType> {
    match body.last()? {
        Expression(c, true) => Some(c.expr().ty()),
        Node::Conditional(c) => c.ty.clone(),
        _ => None,
    }
}

fn values(body: &[Node]) -> Vec<&Expr> {
    match body.last() {
        Some(Expression(c, true)) => match c.expr() {
            Expr::If(c, _) => c.values(),
            value => vec![value],
        },
        Some(Node::Conditional(c)) => c.values(),
        _ => vec![],
    }
}

fn adapt(body: &mut [Node], to: &CarlaType) -> Result<(), String> {
    match body.last_mut() {
        Some(Expression(c, true)) => *c = expressions::adapt_branch(c, to)?,
        Some(Node::Conditional(c)) => c.adapt(to)?,
        _ => {}
    }
    Ok(())
}

/// The type of the two branches. As with the two sides of a `+`, a literal takes the type of the other.
fn common_type(then: &mut [Node], other: &mut [Node]) -> Result<Option<CarlaType>, String> {
    let (Some(a), Some(b)) = (value_ty(then), value_ty(other)) else {
        return Ok(None);
    };
    if a.to_string() == b.to_string() {
        return Ok(Some(a));
    }

    let null = expressions::is_untyped_null;
    let literal = |body: &[Node]| values(body).into_iter().all(|v| v.is_const() || null(v));
    let plain = |body: &[Node]| {
        values(body).into_iter().all(|v| null(v) || v.is_const() && v.ty().to_string() == "int")
    };
    if literal(then) && (!literal(other) || plain(then)) {
        adapt(then, &b)?;
    } else if literal(other) {
        adapt(other, &a)?;
    }

    match (value_ty(then), value_ty(other)) {
        (Some(x), Some(y)) if x.to_string() == y.to_string() => Ok(Some(x)),
        _ => Err(format!(
            "the branches of the `if` have different types: `{}` and `{}` (use `as`)",
            a.to_string(),
            b.to_string()
        )),
    }
}

fn peek_is(it: &mut ContextIterator<'_>, kind: crate::compiler::scanner::TokenKind) -> bool {
    matches!(it.peek(), Some(Common(tk)) if tk.kind == kind)
}

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    conditional(syms, iterator).map(Node::Conditional)
}

/// An `if` that is a value, after the word: `if a : b else c`, or with blocks. The value of an inline
/// `else` goes on as far as it can, so `(if a : 1 else 2) + 1` needs the parentheses.
pub fn value(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Expr, String> {
    let c = scoped(syms, it, value_branches)?;

    // the condition is already known: it's only that branch
    if let (None, Compiled::Const(Expr::Boolean(taken, _))) = (&c.init, &c.cond) {
        let nodes = if *taken { Some(&c.then) } else { c.otherwise.as_ref() };
        let mut nodes = nodes.into_iter().flatten().filter(|n| !matches!(n, Node::Lines(_)));
        if let (Some(Expression(value, true)), None) = (nodes.next(), nodes.next()) {
            return Ok(value.expr().clone());
        }
    }

    let Some(ty) = c.ty.clone() else {
        return Err(NO_VALUE.into());
    };
    Ok(Expr::If(Box::new(c), ty))
}

const NO_VALUE: &str = "an `if` that is used as a value needs an `else`, and both branches must end in a value \
     without `;` (`if a : b else c`, or `if a { b } else { c }`)";

fn value_branches(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Conditional, String> {
    let (init, cond) = header(syms, it)?;

    if !matches!(it.peek(), Some(Block(Brace, _))) && !peek_is(it, Colon) {
        return Err("Expected `:` or `{ ... }` after the condition of the `if`".into());
    }
    let mut then = value_branch(syms, it)?;

    if !peek_is(it, Keyword(Else)) {
        return Err(NO_VALUE.into());
    }
    it.next();
    let mut other = if peek_is(it, Keyword(If)) {
        it.next();
        vec![Expression(Compiled::from_expr(value(syms, it)?), true)]
    } else {
        value_branch(syms, it)?
    };

    let ty = common_type(&mut then, &mut other)?;
    if ty.as_ref().is_none_or(expressions::is_void) {
        return Err(NO_VALUE.into());
    }
    Ok(Conditional { init, cond, then, otherwise: Some(other), ty })
}

/// `{ ... }`, `: value` or, after an `else`, only `value`.
fn value_branch(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Vec<Node>, String> {
    if let Some(Block(Brace, ctx)) = it.peek() {
        it.next();
        return Ok(visitor::block(ctx, syms));
    }
    if peek_is(it, Colon) {
        it.next();
    }
    Ok(vec![Expression(expressions::parse(syms, it)?, true)])
}

type Branches = fn(&mut Symbols, &mut ContextIterator<'_>) -> Result<Conditional, String>;

fn conditional(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Conditional, String> {
    scoped(syms, it, branches)
}

/// The names of `if let` are only of the `if`.
fn scoped(syms: &mut Symbols, it: &mut ContextIterator<'_>, rest: Branches) -> Result<Conditional, String> {
    let opened = binding::peek(it) == Some(true);
    if opened {
        syms.push_scope();
    }

    let out = rest(syms, it);
    if opened {
        syms.pop_scope();
    }

    out
}

fn header(
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<(Option<Binding>, Compiled), String> {
    let init = if binding::peek(it).is_some() {
        Some(binding::work(syms, it)?)
    } else {
        None
    };

    let cond = expressions::parse(syms, it)?;
    expressions::require_bool(&cond, syms, "the condition of an `if`")?;
    Ok((init, cond))
}

fn branches(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Conditional, String> {
    let (init, cond) = header(syms, it)?;

    // of an inline body, after its `:`
    let first = match it.peek_nth(1) {
        Some(Common(tk)) => Some(tk.clone()),
        _ => None,
    };
    let mut then = if peek_is(it, Semi) {
        it.next();
        body::Body {
            nodes: vec![],
            braced: false,
        }
    } else {
        body::work(syms, it, true)?
    };

    let mut otherwise: Option<(Vec<Node>, bool)> = None;
    if peek_is(it, Keyword(Else)) {
        it.next();
        otherwise = Some(else_branch(syms, it)?);
    }

    let ends_braced = match &otherwise {
        Some((_, braced)) => *braced,
        None => then.braced,
    };
    if ends_braced && peek_is(it, Semi) {
        it.next();
    }

    // `if a : f() else g();`: the first one ends in the `else`, but it's a statement like the other
    if let (Some((other, braced)), false, Some(Expression(value, ends @ true))) =
        (&otherwise, then.braced, then.nodes.last_mut())
    {
        let void = expressions::is_void(&value.expr().ty());
        if void || !braced && is_statement(other) {
            *ends = false;
        }
        if let (false, false, Some(first)) = (void, *ends, &first) {
            if !expressions::warn_unused(value, first) {
                super::warn(first, "the value of this `if` isn't used: without the `;` it would be returned");
            }
        }
    }

    let ty = match &mut otherwise {
        Some((other, _)) => common_type(&mut then.nodes, other)?,
        None => None,
    };

    Ok(Conditional {
        init,
        cond,
        then: then.nodes,
        otherwise: otherwise.map(|(nodes, _)| nodes),
        ty,
    })
}

/// Does this inline `else` end in a `;`, and so have no value?
fn is_statement(body: &[Node]) -> bool {
    match body.last() {
        Some(Expression(_, value)) => !value,
        Some(Node::Conditional(c)) => c.otherwise.as_deref().is_some_and(is_statement),
        _ => false,
    }
}

fn else_branch(
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<(Vec<Node>, bool), String> {
    if peek_is(it, Keyword(If)) {
        it.next();
        let nested = conditional(syms, it)?;
        return Ok((vec![Node::Conditional(nested)], false));
    }

    // the `:` of an inline `else` is optional
    let b = match it.peek() {
        Some(Common(tk)) if tk.kind != Colon => body::inline(syms, it, false)?,
        _ => body::work(syms, it, false)?,
    };
    Ok((b.nodes, b.braced))
}
