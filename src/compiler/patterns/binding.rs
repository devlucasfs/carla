use crate::compiler::{
    probe::{self, What},
    symbols::{Symbol, Symbols, variable_name},
    patterns::{
        expressions::{self, Compiled},
        types::CarlaType,
    },
    scanner::{
        Keywords::{Let, Var},
        TokenKind::{Comma, Identifier, Keyword, Semi, Walrus, Wild},
    },
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub scoped: bool,
    pub names: Vec<Option<String>>,
    pub types: Vec<CarlaType>,
    pub offsets: Vec<i128>,
    pub value: Compiled,
    /// The variables that the new ones take the place of: their `defer`s run now.
    pub replaced: Vec<String>,
    /// What to say of each name that was already of another variable.
    pub retaken: Vec<(usize, String)>,
}

pub fn peek(it: &mut ContextIterator<'_>) -> Option<bool> {
    match it.peek() {
        Some(Common(tk)) if tk.kind == Keyword(Let) => Some(true),
        Some(Common(tk)) if tk.kind == Keyword(Var) => Some(false),
        _ => None,
    }
}

/// Is it `a, b := ...`, after the `let` or the `var` of a statement?
pub fn opens(it: &mut ContextIterator<'_>) -> bool {
    matches!(it.peek(), Some(Common(tk)) if matches!(tk.kind, Identifier(_) | Wild))
        && matches!(it.peek_nth(1), Some(Common(tk)) if tk.kind == Comma)
}

/// `let a, b := value;`: the names live until the end of the block.
pub fn statement(syms: &mut Symbols, it: &mut ContextIterator<'_>, scoped: bool) -> Result<Node, String> {
    if !syms.is_local() {
        return Err("a tuple is only opened inside of a function".into());
    }
    let mut binding = names_and_value(syms, it, scoped)?;
    // in this block, and not in one of its own
    binding.scoped = false;
    crate::compiler::builtin::destruct::nothing(binding, syms)
}

pub fn work(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Binding, String> {
    let Some(scoped) = peek(it) else {
        return Err("Expected `let` or `var`".into());
    };
    it.next();
    names_and_value(syms, it, scoped)
}

fn names_and_value(syms: &mut Symbols, it: &mut ContextIterator<'_>, scoped: bool) -> Result<Binding, String> {
    let mut names: Vec<Option<String>> = vec![];
    let mut tokens = vec![];
    loop {
        let err = "Expected an identifier or `_` in the binding";
        let Some(Common(tk)) = it.next() else {
            return Err(err.into());
        };

        names.push(match &tk.kind {
            Identifier(id) => {
                tokens.push((names.len(), tk));
                Some(id.clone())
            }
            Wild => None,
            _ => return Err(err.into()),
        });

        match it.next() {
            Some(Common(tk)) if tk.kind == Comma => continue,
            Some(Common(tk)) if tk.kind == Walrus => break,
            _ => return Err("Expected `,` or `:=` in the binding".into()),
        }
    }

    let value = expressions::parse(syms, it)?;

    match it.next() {
        Some(Common(tk)) if tk.kind == Semi => {}
        _ => {
            return Err(
                "Expected `;` after the binding, before the condition (`let a, b := f(); cond`)"
                    .into(),
            );
        }
    }

    let binding = build(syms, scoped, names, value)?;
    for (i, token) in tokens {
        probe::declare(What::Variable, token, Some(&binding.types[i]), syms);
        if let Some((_, why)) = binding.retaken.iter().find(|(at, _)| *at == i) {
            super::warn(token, why);
        }
    }
    Ok(binding)
}

/// Builds the binding `let/var names... := value` (`scoped` is `let`), declaring the names.
/// Used by `work` and by `@destruct`, which picks the names by itself.
pub fn build(
    syms: &mut Symbols,
    scoped: bool,
    names: Vec<Option<String>>,
    value: Compiled,
) -> Result<Binding, String> {
    let ty = value.expr().ty();
    let types = if names.len() == 1 {
        if ty.base.is_none() && ty.tuple.is_empty() && ty.levels == 0 {
            return Err("the value of this binding has no type (it returns nothing)".into());
        }
        vec![ty]
    } else {
        let Some(items) = ty.tuple_items() else {
            return Err(format!(
                "`{}` isn't a tuple: it can't be destructured into {} names",
                ty.to_string(),
                names.len()
            ));
        };

        if items.len() != names.len() {
            return Err(format!(
                "`{}` has {} elements but the binding has {} names",
                ty.to_string(),
                items.len(),
                names.len()
            ));
        }

        items.to_vec()
    };

    let offsets = if names.len() == 1 {
        vec![]
    } else {
        expressions::tuple_offsets(&types)?
    };

    for (i, name) in names.iter().enumerate() {
        if name.is_some() && names[..i].contains(name) {
            return Err(format!("the binding has two `{}`", name.as_deref().unwrap_or_default()));
        }
    }

    let mut replaced = vec![];
    let mut retaken = vec![];
    let mut declared = Vec::with_capacity(names.len());
    for (i, (name, ty)) in names.iter().zip(&types).enumerate() {
        declared.push(match name {
            Some(name) if !scoped && is_variable(syms, name) => {
                let before = syms.resolve(name).and_then(|real| match syms.lookup(real) {
                    Some(Symbol::Variable(Some(ty), ..)) => Some(ty.to_string()),
                    _ => None,
                });
                let (real, old) = syms.redeclare(name, ty);
                if !syms.is_unsafe() {
                    let (before, now) = (before.unwrap_or_else(|| "?".into()), ty.to_string());
                    let place = if old.is_some() { "" } else { " in this block" };
                    retaken.push((
                        i,
                        format!("this `var` takes the name `{name}` of another variable{place}: it was a `{before}`, now it's a `{now}` (`unsafe!` turns this warning off)"),
                    ));
                }
                replaced.extend(old);
                Some(real)
            }
            Some(name) => Some(declare(syms, name, ty)?),
            None => None,
        });
    }

    Ok(Binding {
        scoped,
        names: declared,
        types,
        offsets,
        value,
        replaced,
        retaken,
    })
}

/// Is it a variable of this function? A `var` can take its name, whatever its type is.
fn is_variable(syms: &Symbols, name: &str) -> bool {
    syms.is_local()
        && [name, &variable_name(name)].into_iter().any(|name| {
            syms.is_local_name(name)
                && matches!(syms.lookup(name), Some(Symbol::Variable(_, _, false)))
        })
}

/// Declares the variable `name`. Returns what it is called in the generated code.
pub fn declare(syms: &mut Symbols, name: &str, ty: &CarlaType) -> Result<String, String> {
    let real = variable_name(name);

    if syms.has_member_here(name) {
        return Err(format!("{name} is already known: a `@destruct` gave this name to a member"));
    }

    for full in [name, &real] {
        if let Some(known) = syms.lookup(full) {
            let outside = syms.is_local() && !syms.is_local_name(full); // see `declaration::release`
            if !outside && !matches!(known, Symbol::UnfoldFunction(..)) {
                return Err(format!("{name} is already known"));
            }
            syms.erase(full);
        }
    }

    syms.push(
        &real,
        Symbol::Variable(Some(Box::new(ty.clone())), true, false),
    );
    Ok(real)
}
