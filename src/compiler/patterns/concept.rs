use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns::{generic, types::{self, CarlaType}},
    scanner::{
        PBB::Paren,
        Token,
        TokenKind::{And, Comma, Dot, DoubleColon, Identifier, Semi, Sign},
    },
    symbols::{ConceptDef, Requirement, Symbols},
};

/// `concept Stringify = T where (string) T.to_string && (bool) T.equals(T);`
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

    // `T` is also a type here: `(bool) T.equals(T)`
    let before = syms.set_type_vars(vec![(type_var.clone(), generic::placeholder(type_var))]);
    let required_methods = requirements(type_var, syms, it);
    syms.set_type_vars(before);

    syms.define_concept(ConceptDef {
        name: name.clone(),
        var: type_var.clone(),
        required_methods: required_methods?,
    });
    Ok(Node::Nop)
}

/// `(ret) T.name && (ret) T.name(args);`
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
                Some(type_list(args, syms)?)
            }
            _ => None,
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
