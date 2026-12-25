use crate::compiler::{
    probe::{self, What},
    symbols::{Symbol, Symbols},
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
};

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub scoped: bool,
    pub names: Vec<Option<String>>,
    pub types: Vec<CarlaType>,
    pub offsets: Vec<i128>,
    pub value: Compiled,
}

pub fn peek(it: &mut ContextIterator<'_>) -> Option<bool> {
    match it.peek() {
        Some(Common(tk)) if tk.kind == Keyword(Let) => Some(true),
        Some(Common(tk)) if tk.kind == Keyword(Var) => Some(false),
        _ => None,
    }
}

pub fn work(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Binding, String> {
    let Some(scoped) = peek(it) else {
        return Err("Expected `let` or `var`".into());
    };
    it.next();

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

    let mut declared = Vec::with_capacity(names.len());
    for (name, ty) in names.iter().zip(&types) {
        declared.push(match name {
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
    })
}

pub fn declare(syms: &mut Symbols, name: &str, ty: &CarlaType) -> Result<String, String> {
    let full = name.to_string();

    if let Some(known) = syms.lookup(&full) {
        let outside = syms.is_local() && !syms.is_local_name(&full); // see `declaration::release`
        if !outside && !matches!(known, Symbol::UnfoldFunction(..)) {
            return Err(format!("{name} is already known"));
        }
        syms.erase(&full);
    }

    syms.push(
        &full,
        Symbol::Variable(Some(Box::new(ty.clone())), true, false),
    );
    Ok(full)
}
