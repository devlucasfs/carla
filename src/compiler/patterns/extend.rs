use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns::{concept_fn, declaration, export, r#extern, lambda, types, using},
    scanner::{
        Keywords::{Export, Extern, Fn, For, Using},
        MathOp::Plus,
        PBB::Brace,
        Token,
        TokenKind::{Identifier, Keyword, MathOperator},
    },
    symbols::Symbols,
};
use crate::compiler::abi;

/// `A + B for` of `extend A + B for Type { ... }`. `None`, with nothing read, in the other ones.
fn concepts(it: &mut ContextIterator<'_>) -> Result<Option<Vec<String>>, String> {
    let mut i = 0;
    loop {
        match it.peek_nth(i) {
            Some(Common(tk)) if matches!(tk.kind, Identifier(_)) => {}
            _ => return Ok(None),
        }
        match it.peek_nth(i + 1) {
            Some(Common(tk)) if tk.kind == MathOperator(Plus) => i += 2,
            Some(Common(tk)) if tk.kind == Keyword(For) => break,
            _ => return Ok(None),
        }
    }
    let names = concept_fn::concepts(it)?;
    it.next();
    Ok(Some(names))
}

/// The type has to have all that the concepts ask for, here or in what was before, and the block nothing
/// else.
fn implement(
    concepts: &[String],
    ty: &types::CarlaType,
    nodes: &[Node],
    syms: &mut Symbols,
) -> Result<(), String> {
    let (needs, _) = syms.requirements(concepts)?;
    let owner = abi::extension_symbol(ty, "");
    for node in nodes {
        let Node::Declaration(decl) = node else { continue };
        let Some(name) = decl.identifier.strip_prefix(&owner) else { continue };
        let name = name.split(abi::OVERLOAD_MARK).next().unwrap_or(name);
        if !needs.iter().any(|n| n.name == name) {
            return Err(format!(
                "`.{name}` isn't of `{}`: put it in an `extend {}`",
                concepts.join(" + "),
                ty.to_string()
            ));
        }
    }
    for concept in concepts {
        syms.mark(concept, ty)?;
        syms.check_concept(concept, ty)?;
    }
    Ok(())
}

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let err = "After extend you need a type";
    let concepts = concepts(iterator)?;
    if let Some(names) = &concepts {
        syms.requirements(names)?;
    }

    let ty = if let Some(array) = types::parse_array(syms, iterator)? {
        array
    } else {
        let Some(Common(first)) = iterator.next() else {
            return Err(err.into());
        };
        if !types::starts_with(&first.kind) {
            return Err(err.into());
        }

        let Node::InternalType(ty) = types::work(first, syms, iterator)? else {
            unreachable!()
        };
        ty
    };

    syms.enter_extension(ty.clone());

    let Some(Block(pbb, body)) = iterator.next() else {
        return Err("After the extend type you need a {} block".into());
    };

    if *pbb != Brace {
        return Err("After the extend type you need a {} block".into());
    }

    let nodes = parse_body(body.as_slice(), syms);
    syms.leave_extension();
    let nodes = nodes?;
    if let Some(names) = &concepts {
        implement(names, &ty, &nodes, syms)?;
    }

    Ok(Node::Extension(ty, nodes))
}

fn parse_body(body: &[Context], syms: &mut Symbols) -> Result<Vec<Node>, String> {
    let mut sub = ContextIterator::new(body, 0);
    let mut nodes = vec![];
    while let Some(ctx) = sub.next() {
        let Common(tk) = ctx else {
            return Err("Only `using` and `fn` are allowed inside an extend block".into());
        };

        if types::starts_type(tk, &mut sub) {
            let node = declaration::work(tk, syms, &mut sub);
            if let Err(err) = node {
                return Err(format!("Invalid declaration: {}", err));
            }
            nodes.push(node.unwrap());
            continue;
        }

        let node = match tk.kind {
            Keyword(Fn) => lambda::work_in(tk, syms, &mut sub, true)?,
            Keyword(Export) => export::work(tk, syms, &mut sub)?,
            Keyword(Using) => {
                _ = using::work(tk, syms, &mut sub);
                continue;
            }
            Keyword(Extern) => {
                _ = r#extern::work(tk, syms, &mut sub);
                continue;
            }
            _ => {
                return Err(format!(
                    "Only `using`, `export` and `fn` are allowed inside an extend block, found {:?}",
                    tk.kind
                ));
            }
        };
        nodes.push(node);
    }
    Ok(nodes)
}
