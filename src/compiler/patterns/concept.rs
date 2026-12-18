use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{Block, Common},
    node::Node,
    patterns::types::CarlaType,
    scanner::{
        PBB::Paren,
        Token,
        TokenKind::{And, Dot, DoubleColon, Identifier, Semi, Sign},
    },
    symbols::{ConceptDef, Symbol, Symbols},
};

/// `concept Stringify = T :: x where T.string && T.get_ptr;`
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

    let mut required_methods = Vec::new();
    loop {
        let Some(Block(Paren, ret_ctx)) = it.next() else {
            return Err(format!(
                "Expected `(<return_type>)` before `{type_var}.<method>` in concept `where` clause"
            ));
        };
        let mut ret_it = ContextIterator::new(ret_ctx.as_slice(), 0);
        let ret_ty = match ret_it.next() {
            Some(Common(tk)) => match &tk.kind {
                Identifier(ret_name) => CarlaType::from(ret_name.clone(), syms),
                _ => return Err("Expected return type name inside `(...)` in concept `where` clause".into()),
            },
            _ => return Err("Expected return type inside `(...)` in concept `where` clause".into()),
        };

        match it.next() {
            Some(Common(tk)) if matches!(tk.kind, Identifier(ref tv) if tv == type_var) => {}
            _ => return Err(format!("Expected `{type_var}` in concept `where` clause")),
        }

        match it.next() {
            Some(Common(tk)) if tk.kind == Dot => {}
            _ => return Err(format!("Expected `.` after `{type_var}` in concept `where` clause")),
        }

        let Some(Common(method_tk)) = it.next() else {
            return Err("Expected method name after `.` in concept `where` clause".into());
        };
        let Identifier(method) = &method_tk.kind else {
            return Err("Expected method name after `.` in concept `where` clause".into());
        };
        required_methods.push((method.clone(), ret_ty));

        match it.peek() {
            Some(Common(tk)) if tk.kind == And => {
                it.next();
            }
            Some(Common(tk)) if tk.kind == Semi => {
                it.next();
                break;
            }
            _ => return Err("Expected `&&` or `;` in concept `where` clause".into()),
        }
    }

    syms.define_concept(ConceptDef {
        name: name.clone(),
        required_methods: required_methods.clone(),
    });

    syms.push(
        name,
        Symbol::BType(crate::morgana::MorganaType::Ptr),
    );
    if let Some(concept_ty) = CarlaType::named(name, syms) {
        for (method, ret_ty) in &required_methods {
            let full = crate::compiler::abi::extension_symbol(&concept_ty, method);
            syms.push(
                &full,
                Symbol::ExternFunction(Box::new(ret_ty.clone()), vec![]),
            );
        }
    }

    Ok(Node::Nop)
}
