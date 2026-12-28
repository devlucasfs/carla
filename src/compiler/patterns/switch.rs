use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns::expressions::{self, Compiled},
    probe::{self, What},
    scanner::{
        Keywords::{Case, Default, Let},
        PBB::Brace,
        Token,
        TokenKind::{Colon, Comma, Identifier, Keyword},
    },
    symbols::{Symbol, Symbols, variable_name},
    visitor,
};

#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    pub binding: Option<String>,
    pub patterns: Vec<Compiled>,
    pub guard: Option<Compiled>,
    pub body: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwitchStmt {
    pub expr: Compiled,
    pub cases: Vec<SwitchCase>,
    pub default: Option<Vec<Node>>,
}

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let expr = expressions::parse(syms, it)?;

    let Some(Block(Brace, ctx)) = it.next() else {
        return Err("Expected `{ ... }` after `switch` expression".into());
    };

    let mut sub = ContextIterator::new(ctx.as_slice(), 0);
    let mut cases = Vec::new();
    let mut default = None;

    while let Some(next) = sub.next() {
        match next {
            Common(tk) if tk.kind == Keyword(Case) => {
                let mut binding = None;
                let mut patterns = Vec::new();
                if matches!(sub.peek(), Some(Common(t)) if t.kind == Keyword(Let)) {
                    sub.next();
                    let Some(Common(id_tk)) = sub.next() else {
                        return Err("Expected variable name after `case let`".into());
                    };
                    let Identifier(name) = &id_tk.kind else {
                        return Err("Expected variable name after `case let`".into());
                    };
                    binding = Some(variable_name(name));
                    probe::declare(What::Variable, id_tk, Some(&expr.expr().ty()), syms);
                } else {
                    patterns.push(expressions::parse(syms, &mut sub)?);
                    while matches!(sub.peek(), Some(Common(t)) if t.kind == Comma) {
                        sub.next();
                        patterns.push(expressions::parse(syms, &mut sub)?);
                    }
                }

                if let Some(name) = &binding {
                    syms.push_scope();
                    syms.push(
                        name,
                        Symbol::Variable(Some(Box::new(expr.expr().ty())), true, false),
                    );
                }

                let rest = arm_rest(syms, &mut sub);

                if binding.is_some() {
                    syms.pop_scope();
                }

                let (guard, body) = rest?;
                cases.push(SwitchCase {
                    binding,
                    patterns,
                    guard,
                    body,
                });
            }
            Common(tk) if tk.kind == Keyword(Default) => {
                if default.is_some() {
                    return Err("Duplicate `default` in `switch`".into());
                }
                match sub.next() {
                    Some(Common(t)) if t.kind == Colon => {}
                    _ => return Err("Expected `:` after `default`".into()),
                }
                let arm_ctx = collect_arm(&mut sub);
                default = Some(visitor::block(&arm_ctx, syms));
            }
            _ => return Err("Expected `case` or `default` inside `switch`".into()),
        }
    }

    Ok(Node::Switch(SwitchStmt {
        expr,
        cases,
        default,
    }))
}

fn arm_rest(
    syms: &mut Symbols,
    sub: &mut ContextIterator<'_>,
) -> Result<(Option<Compiled>, Vec<Node>), String> {
    let guard = if matches!(sub.peek(), Some(Common(t)) if matches!(&t.kind, Identifier(w) if w == "where")) {
        sub.next();
        Some(expressions::parse(syms, sub)?)
    } else {
        None
    };

    match sub.next() {
        Some(Common(t)) if t.kind == Colon => {}
        _ => return Err("Expected `:` after `case` pattern".into()),
    }

    let arm_ctx = collect_arm(sub);
    let body = visitor::block(&arm_ctx, syms);

    Ok((guard, body))
}

fn collect_arm(sub: &mut ContextIterator<'_>) -> Vec<Context> {
    let mut arm = Vec::new();
    while let Some(peek) = sub.peek() {
        if matches!(peek, Common(t) if matches!(t.kind, Keyword(Case) | Keyword(Default))) {
            break;
        }
        arm.push(sub.next().unwrap().clone());
    }
    arm
}
