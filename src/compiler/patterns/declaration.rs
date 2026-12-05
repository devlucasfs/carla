use crate::compiler::{
    abi,
    iterator::ContextIterator,
    nesting::Context::Common,
    node::Node::{self, InternalType},
    patterns::{
        lambda,
        types::{self, CarlaType},
    },
    scanner::{
        file_path,
        Keywords::{Fn, Let},
        Token,
        TokenKind::{Identifier, Keyword, Semi, Sign, Walrus},
    },
    symbols::{
        Overload, Signature,
        Symbol::{self, UnfoldFunction},
        Symbols,
    },
};

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub _type: Option<Box<CarlaType>>,
    pub identifier: String,
    pub hopeless: bool,
}

fn release(syms: &mut Symbols, name: &str) -> Result<(), String> {
    match syms.lookup(name) {
        None => Ok(()),
        Some(UnfoldFunction(_, _)) => {
            syms.erase(name);
            Ok(())
        }
        Some(_) => Err(format!("{name} is already known")),
    }
}

fn declare_function(
    syms: &mut Symbols,
    name: &str,
    ret: &CarlaType,
    sig: Signature,
    exported: bool,
    at: String,
) -> Result<String, String> {
    let base = abi::sym_name_by_abi(syms, name);

    let key = abi::signature_key(&sig);
    let stale: Vec<Overload> = syms
        .overloads_of(&base)
        .into_iter()
        .filter(|o| {
            o.at == at
                || (abi::signature_key(&o.sig) == key
                    && matches!(syms.lookup(&o.symbol), Some(UnfoldFunction(_, _))))
        })
        .collect();

    for old in stale {
        syms.remove_overload(&base, &old.symbol);
        syms.erase(&old.symbol);
    }

    let existing = syms.overloads_of(&base);

    if let Some(same) = existing
        .iter()
        .find(|o| abi::signature_key(&o.sig) == abi::signature_key(&sig))
    {   return Err(format!(
            "`{name}` is already defined with the same parameters ({})",
            same.symbol
        ));
    }

    let symbol = if exported {
        release(syms, name).map_err(|_| {
            format!(
                "`{name}` is already known: an `export`ed function keeps its raw name, \
                 so it can't share it with anything or be overloaded"
            )
        })?;

        name.to_string()
    } else if existing.is_empty() {
        release(syms, &base)?;
        base.clone()
    } else {
        abi::overload_symbol(&base, &sig)
    };

    if symbol != base && syms.lookup(&base).is_none() {
        syms.push(
            &base,
            Symbol::Variable(Some(Box::new(ret.clone())), true, true),
        );
    }

    syms.add_overload(
        &base,
        Overload {
            symbol: symbol.clone(),
            ret: ret.clone(),
            sig,
            at,
        },
    );

    Ok(symbol)
}

pub fn work(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let ty = if token.kind == Keyword(Let) {
        None
    } else {
        let Ok(InternalType(ty)) = types::work(token, syms, iterator) else {
            return Err("Every declaration starts with a type.".into());
        };

        Some(ty)
    };

    let err: String = "A identifier is needed in a declaration".into();
    let Some(Common(identifier)) = iterator.next() else {
        return Err(err);
    };

    let Identifier(name) = &identifier.kind else {
        return Err(err);
    };

    let exported = syms.exporting();

    match iterator.next() {
        Some(Common(tk)) if [Sign, Semi, Walrus].contains(&tk.kind) => {
            if ty.is_none() && tk.kind != Walrus {
                return Err(
                    "In a `let` definition you you need to use := to define a value.".into(),
                );
            }

            let is_fn = tk.kind == Sign
                && matches!(iterator.peek(), Some(Common(next)) if next.kind == Keyword(Fn));

            let def_type = if ty.is_none() {
                None
            } else {
                Some(Box::from(ty.unwrap().clone()))
            };

            let final_name = if is_fn {
                let Some(ret) = &def_type else {
                    return Err("You can't define a function without a return type".into());
                };

                let sig = lambda::peek_signature(syms, iterator)?;
                let at = format!(
                    "{}:{}:{}",
                    file_path(identifier.file),
                    identifier.line,
                    identifier.column
                );
                declare_function(syms, name, ret, sig, exported, at)?
            } else {
                release(syms, name)?;
                name.clone()
            };

            syms.clear_export();

            syms.push(
                &final_name,
                Symbol::Variable(
                    def_type.clone(),
                    tk.kind == Sign || tk.kind == Walrus,
                    is_fn,
                ),
            );

            Ok(Node::Declaration(Variable {
                identifier: final_name.clone(),
                _type: def_type,
                hopeless: !(tk.kind == Sign || tk.kind == Walrus),
            }))
        }
        _ => todo!(),
    }
}
