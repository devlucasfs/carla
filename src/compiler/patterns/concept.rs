use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns::{concept_fn::{self, SELF}, types::{self, CarlaType}},
    scanner::{
        MathOp::Plus,
        PBB::Paren,
        Token,
        TokenKind::{And, Comma, Dot, DoubleColon, Identifier, MathOperator, Semi, Sign, Wild},
    },
    symbols::{ConceptDef, Requirement, Symbols},
};

/// ```text
/// concept Shown = T where (string) T.to_string() && (bool) T.equals(T);
/// concept Solid = Shape + Normal;       what the two ask for
/// concept Any = T where _;              asks for nothing: every type has it
/// concept Send = T;                     a marker: only who has an `extend Send for Type {}`
/// ```
pub fn work(
    _: &Token,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let Some(Common(name_tk)) = it.next() else {
        return Err("Expected concept name after `concept`".into());
    };
    let Identifier(name) = &name_tk.kind else {
        return Err("Expected concept name after `concept`".into());
    };

    match it.next() {
        Some(Common(tk)) if tk.kind == Sign => {}
        _ => return Err("Expected `=` after concept name".into()),
    }

    let Some(Common(type_var_tk)) = it.next() else {
        return Err("Expected type variable name after `=` in concept".into());
    };
    let Identifier(type_var) = &type_var_tk.kind else {
        return Err("Expected type variable name after `=` in concept".into());
    };

    match it.peek() {
        Some(Common(tk)) if tk.kind == MathOperator(Plus) => {
            it.next();
            let mut parts = vec![type_var.clone()];
            parts.extend(concept_fn::concepts(it)?);
            end(it)?;
            let (required, markers) = syms.requirements(&parts)?;
            syms.define_concept(ConceptDef { name: name.clone(), required, markers })?;
            return Ok(Node::Nop);
        }
        Some(Common(tk)) if tk.kind == Semi => {
            if syms.get_concept(type_var).is_some() {
                return Err(format!("`{name}` would be only another name for the concept `{type_var}`"));
            }
            it.next();
            syms.define_concept(ConceptDef { name: name.clone(), required: vec![], markers: vec![name.clone()] })?;
            return Ok(Node::Nop);
        }
        _ => {}
    }

    // Optional `:: x`
    if matches!(it.peek(), Some(Common(tk)) if tk.kind == DoubleColon) {
        it.next();
        match it.next() {
            Some(Common(tk)) if matches!(tk.kind, Identifier(_)) => {}
            _ => return Err("Expected identifier after `::` in concept".into()),
        }
    }

    match it.next() {
        Some(Common(tk)) if matches!(tk.kind, Identifier(ref w) if w == "where") => {}
        _ => return Err("Expected `where` in concept definition".into()),
    }

    let required = if matches!(it.peek(), Some(Common(tk)) if tk.kind == Wild) {
        it.next();
        end(it)?;
        vec![]
    } else {
        // `T` is also a type here: `(bool) T.equals(T)`
        let before = syms.set_type_vars(vec![(type_var.clone(), CarlaType::opaque(SELF))]);
        let required = requirements(type_var, syms, it);
        syms.set_type_vars(before);
        required?
    };

    syms.define_concept(ConceptDef { name: name.clone(), required, markers: vec![] })?;
    Ok(Node::Nop)
}

fn end(it: &mut ContextIterator<'_>) -> Result<(), String> {
    match it.next() {
        Some(Common(tk)) if tk.kind == Semi => Ok(()),
        _ => Err("Expected `;` after the concept".into()),
    }
}

/// `(ret) T.name && (ret) T.name(args);`. Without the parentheses, it's a method without parameters.
fn requirements(
    type_var: &str,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Vec<Requirement>, String> {
    let mut required = Vec::new();
    loop {
        let Some(Block(Paren, ret)) = it.next() else {
            return Err(format!(
                "Expected `(<return_type>)` before `{type_var}.<method>` in concept `where` clause"
            ));
        };
        let [ret] = &type_list(ret, syms)?[..] else {
            return Err("Expected one return type inside `(...)` in concept `where` clause".into());
        };

        match it.next() {
            Some(Common(tk)) if matches!(tk.kind, Identifier(ref tv) if tv == type_var) => {}
            _ => return Err(format!("Expected `{type_var}` in concept `where` clause")),
        }
        match it.next() {
            Some(Common(tk)) if tk.kind == Dot => {}
            _ => return Err(format!("Expected `.` after `{type_var}` in concept `where` clause")),
        }
        let Some(Common(Token { kind: Identifier(name), .. })) = it.next() else {
            return Err("Expected method name after `.` in concept `where` clause".into());
        };

        let args = match it.peek() {
            Some(Block(Paren, args)) => {
                it.next();
                type_list(args, syms)?
            }
            _ => vec![],
        };
        required.push(Requirement { name: name.clone(), ret: ret.clone(), args });

        match it.next() {
            Some(Common(tk)) if tk.kind == And => {}
            Some(Common(tk)) if tk.kind == Semi => return Ok(required),
            _ => return Err("Expected `&&` or `;` in concept `where` clause".into()),
        }
    }
}

/// The types of a `(int, T*)`.
fn type_list(body: &[Context], syms: &mut Symbols) -> Result<Vec<CarlaType>, String> {
    let mut it = ContextIterator::new(body, 0);
    let mut out = vec![];
    while let Some(first) = it.next() {
        let Common(first) = first else {
            return Err("Expected a type in concept `where` clause".into());
        };
        let Node::InternalType(ty) = types::work(first, syms, &mut it)? else { unreachable!() };
        out.push(ty);
        match it.next() {
            None => break,
            Some(Common(tk)) if tk.kind == Comma => {}
            _ => return Err("Expected `,` between types in concept `where` clause".into()),
        }
    }
    Ok(out)
}
