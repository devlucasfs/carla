use super::{members, Args};
use crate::compiler::{
    node::Node,
    patterns::{
        binding,
        conditional::Conditional,
        expressions::{self, Compiled},
    },
    symbols::Symbols,
};

/// `@destruct(value);` / `@destruct(value, "key");`
///
/// Declares one variable per member of the tuple `value`, named after the member's note
/// (`id` by default). Members without that note are skipped (`_`). It is exactly
///
/// ```carla
/// using Person = |string `id:"name"`, byte `id:"age"`|;
/// @destruct(p);          -- if var name, age := p; false {}
/// ```
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Node, String> {
    if !(1..=2).contains(&args.len()) {
        args.expect(1, "@destruct(value) or @destruct(value, \"key\")")?;
    }

    let key = if args.len() == 2 { args.str(1)? } else { "id".to_string() };
    let value = args.compiled(0, syms)?;
    let ty = value.expr().ty();

    let count = members(&ty)?.len();
    let notes = ty.tuple_notes().unwrap_or(&[]);

    let names: Vec<Option<String>> = (0..count)
        .map(|i| {
            notes
                .get(i)
                .and_then(Option::as_ref)
                .and_then(|n| n.get(&key))
                .map(str::to_string)
        })
        .collect();

    if names.iter().all(Option::is_none) {
        return Err(format!(
            "no member of `{}` has a `{key}` note, so there is nothing to destruct",
            ty.to_string()
        ));
    }

    for (i, name) in names.iter().enumerate().filter_map(|(i, n)| Some((i, n.as_ref()?))) {
        let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(format!(
                "member {i}: `{key}:\"{name}\"` isn't a valid variable name"
            ));
        }
        if names[..i].iter().flatten().any(|n| n == name) {
            return Err(format!("two members are named `{name}` by the `{key}` note"));
        }
    }

    // `var` (not `let`): the names live in the enclosing scope, like `if var ...; false {}`
    let init = binding::build(syms, false, names, value)?;
    let cond = Compiled::from_expr(expressions::bool_value(false, syms)?);

    Ok(Node::Conditional(Conditional {
        init: Some(init),
        cond,
        then: vec![],
        otherwise: None,
        ty: None,
    }))
}
