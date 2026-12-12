use crate::compiler::{
    abi,
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node,
    scanner::{
        Token,
        TokenKind::{Dot, Identifier, Semi, Sign},
    },
    symbols::Symbols,
};

/// `set_symbol! name = target;`
///
/// Makes `name` another name for `target`, WITHOUT generating a second copy of it: the new
/// name is treated as the original everywhere (`b.f()` with `set_symbol! b = a;` is `a.f()`),
/// and the code that gets generated only ever mentions the original symbol.
///
/// `target` can be anything that has a name:
///   * a function, variable, type or another alias   (`set_symbol! b = a;`)
///   * a symbol inside a namespace                   (`set_symbol! p = io.print;`)
///   * a namespace, or a path to one                 (`set_symbol! b = io;`, `= a.b`)
///
/// `name` is declared where the statement is, so inside `namespace abc { }` it becomes
/// `abc.name`.
pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iter: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let Some(Common(name_tk)) = iter.next() else {
        return Err("set_symbol! needs a name: `set_symbol! name = target;`".into());
    };
    let Identifier(name) = &name_tk.kind else {
        return Err("set_symbol! needs an identifier as the new name".into());
    };

    match iter.next() {
        Some(Common(tk)) if tk.kind == Sign => {}
        _ => return Err(format!("Expected `=` after `set_symbol! {name}`")),
    }

    // target: `id` or `id.id.id` up to the `;`
    let mut path: Vec<String> = vec![];
    loop {
        let Some(Common(tk)) = iter.next() else {
            return Err(format!("set_symbol! {name} needs a symbol after the `=`"));
        };
        let Identifier(seg) = &tk.kind else {
            return Err(format!("set_symbol! {name} needs a symbol after the `=`"));
        };
        path.push(seg.clone());

        match iter.next() {
            Some(Common(tk)) if tk.kind == Dot => continue,
            Some(Common(tk)) if tk.kind == Semi => break,
            _ => {
                return Err(format!(
                    "Expected `;` after `set_symbol! {name} = {}`",
                    path.join(".")
                ));
            }
        }
    }

    let label = path.join(".");
    let fail = |why: String| format!("set_symbol! {name} = {label}: {why}");

    // 1. the target is a namespace (or an alias of one)
    if let Some(real) = syms.resolve_namespace_path(&path) {
        syms.alias_namespace(name, real).map_err(fail)?;
        return Ok(Node::Nop);
    }

    // 2. the target is a symbol: plain, or inside a namespace
    let target = match path.split_last() {
        Some((last, [])) => syms.resolve(last).unwrap_or_else(|| last.clone()),
        Some((last, prefix)) => {
            let Some(ns) = syms.resolve_namespace_path(prefix) else {
                return Err(fail(format!("`{}` is not a namespace", prefix.join("."))));
            };
            abi::namespace_symbol(&ns, last)
        }
        None => unreachable!("the loop above pushes at least one segment"),
    };

    let key = abi::sym_name_by_abi(syms, name);
    syms.alias(&key, &target).map_err(fail)?;

    Ok(Node::Nop)
}
