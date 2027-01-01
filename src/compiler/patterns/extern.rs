use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node::{self, Declaration, Declare, Function},
    patterns::{
        declaration,
        r#extern::Extern::{Func, Variable},
        lambda::{self, Arg, LambdaRunner},
        types::CarlaType,
    },
    scanner::Token,
    symbols::{Symbol::ExternFunction, Symbols},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Extern {
    Variable(Box<CarlaType>, String),
    Func(Box<CarlaType>, Vec<Arg>, String),
}

/// A number of more than 64 bits goes to C as the ABI of each system says. Where Morgana doesn't do it, it's an error and not
/// another number.
fn check_wide(decl: &CarlaType, args: &[Arg]) -> Result<(), String> {
    use crate::{cbinds::Runa, morgana::MorganaType::{Float, Integer, UInteger}};
    for ty in std::iter::once(decl).chain(args.iter().map(|a| &*a.ty)) {
        let float = crate::compiler::patterns::expressions::is_wide_float(ty);
        let integer = matches!(ty.to_morgana(), Integer(bits) | UInteger(bits) if bits > 64);
        debug_assert!(!matches!(ty.to_morgana(), Float(bits) if bits > 64) || float);
        if float || integer && !Runa::constexpr("arch == x86_64 and os == Linux") {
            return Err(format!(
                "a `{0}` can't go to C by its value{1}: declare it as `{0}*`, and give its address",
                ty.to_string(),
                if float { "" } else { " in this target" }
            ));
        }
    }
    Ok(())
}

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let Some(Common(first)) = iterator.next() else {
        return Err(
            "Expected a declaration after extern, but was found a context block or EOF".into(),
        );
    };

    let before = syms.set_external(true);
    let declaration = declaration::work(first, syms, iterator);
    syms.set_external(before);
    let Ok(Declaration(decl)) = &declaration else {
        let Err(err) = declaration else {
            unreachable!()
        };

        return Err(format!(
            "Expected a declaration after extern declaration, but some error happened {}",
            err
        ));
    };

    syms.erase(&decl.identifier);

    let Some(decl_t) = &decl._type else {
        return Err("An extern declaration need a explicit type".into());
    };

    if decl.hopeless {
        return Ok(Declare(Variable(decl_t.clone(), decl.identifier.clone())));
    }

    let Some(Common(token)) = iterator.next() else {
        return Err("After a = in a extern you need to inform a function notation".into());
    };

    let function = lambda::work(token, syms, iterator);
    let Ok(Function(func)) = &function else {
        let Err(err) = function else { unreachable!() };

        return Err(format!(
            "Expected a function after = in extern declaration, but some error happened {}",
            err
        ));
    };

    check_wide(decl_t, &func.args)?;
    syms.push(
        decl.identifier.clone(),
        ExternFunction(decl_t.clone(), func.args.clone()),
    );
    // `lib.name`, for who imports this file as `lib`
    if !syms.namespace_path().is_empty() && syms.extending().is_none() {
        syms.alias(&syms.declared_name(&decl.identifier), &decl.identifier)?;
    }

    if func.run != LambdaRunner::Foward {
        return Err("An extern function can't hold a code context".into());
    }

    Ok(Declare(Func(
        decl_t.clone(),
        func.args.clone(),
        decl.identifier.clone(),
    )))
}
