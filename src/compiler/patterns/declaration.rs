use crate::utils::uuid;
use crate::compiler::{
    abi,
    iterator::ContextIterator,
    modules::short_path,
    nesting::Context::{Block, Common},
    node::Node::{self, InternalType},
    patterns::{
        concept_fn, expressions::{self, Compiled, Expr}, lambda,
        types::{self, CarlaType},
    },
    probe::{self, What},
    scanner::{
        file_path,
        Keywords::{Fn, Let},
        PBB::Brace,
        Token,
        TokenKind::{Arrow, Identifier, Keyword, Semi, Sign, Walrus},
    },
    symbols::{
        Overload, Signature,
        Symbol::{self, UnfoldFunction},
        Symbols, variable_name, written_name,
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
        // inside of a function, a variable can have the name of something of the program: a library
        // doesn't know what the ones that import it declare
        Some(_) if syms.is_local() && !syms.is_local_name(name) => Ok(()),
        Some(_) => Err(format!("{} is already known", written_name(name))),
    }
}

/// The name in the generated code of a new variable `name`.
fn release_variable(syms: &mut Symbols, name: &str) -> Result<String, String> {
    if syms.has_member_here(name) {
        return Err(format!("{name} is already known: a `@destruct` gave this name to a member"));
    }
    release(syms, name)?;
    let real = variable_name(name);
    if real != name {
        release(syms, &real)?;
    }
    Ok(real)
}

/// `{ string -> ... }`: a block that defines a value starts with its type and `->`.
/// Returns that type and the index where the value starts (right after the `->`).
fn block_type(
    syms: &mut Symbols,
    body: &[crate::compiler::nesting::Context],
) -> Result<(CarlaType, usize), String> {
    const MISSING: &str =
        "A block that defines a value must start with its type: `{ type -> ... }`";

    let mut sub = ContextIterator::new(body, 0);

    let Some(Common(first)) = sub.next() else {
        return Err(MISSING.into());
    };

    let Ok(InternalType(ty)) = types::work(first, syms, &mut sub) else {
        return Err(MISSING.into());
    };

    match sub.next() {
        Some(Common(arrow)) if arrow.kind == Arrow => {}
        _ => return Err(MISSING.into()),
    }

    if sub.remaining() == 0 {
        return Err("Expected a value after `->` in the block".into());
    }

    Ok((ty, sub.position()))
}

fn declare_function(
    syms: &mut Symbols,
    name: &str,
    ret: &CarlaType,
    (sig, takes_self): (Signature, bool),
    exported: bool,
    at: String,
) -> Result<String, String> {
    // a name that came from another namespace (an alias) gets the overload in the original
    let external = syms.external() && syms.extending().is_none();
    let base = match external {
        true => name.to_string(), // its name is the one of C, wherever it's declared
        false => syms.real_name(&abi::sym_name_by_abi(syms, name)),
    };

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

    // more than one file can declare the same function of C
    if let Some(Symbol::ExternFunction(before, params)) = syms.lookup(&base).filter(|_| external) {
        if before.to_string() != ret.to_string() || Signature::new(params, false) != sig {
            return Err(format!("`{name}` is already an `extern` with another type"));
        }
        syms.remove_overload(&base, &base);
        syms.erase(&base);
    }

    let existing = syms.overloads_of(&base);

    if let Some(same) = existing
        .iter()
        .find(|o| abi::signature_key(&o.sig) == abi::signature_key(&sig))
    {   return Err(format!(
            "`{name}` is already defined with the same parameters, in {}",
            short_path(&same.at)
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
        // a function with concepts can have the same name
        if syms.concept_fns_of(&base).is_empty() {
            release(syms, &base)?;
        }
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
            takes_self,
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
    if token.kind != Keyword(Let) && concept_fn::follows(iterator) {
        return concept_fn::declare(token, syms, iterator);
    }

    let ty = if token.kind == Keyword(Let) {
        None
    } else {
        let ty = match types::work(token, syms, iterator) {
            Ok(InternalType(ty)) => ty,
            Ok(_) => return Err("Every declaration starts with a type.".into()),
            Err(e) => return Err(format!("Every declaration starts with a type. ({e})")),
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
        Some(crate::compiler::nesting::Context::Block(crate::compiler::scanner::PBB::Brace, ctx)) => {
            let body = crate::compiler::visitor::work(ctx, syms);
            let inferred = if let Some(t) = ty {
                Some(Box::from(t.clone()))
            } else {
                body.last().and_then(|n| match n {
                    Node::Expression(e, true) | Node::STMTReturn(e) => {
                        Some(Box::from(e.expr().ty()))
                    }
                    _ => None,
                })
            };
            let name = match &identifier.kind {
                Identifier(n) => variable_name(n),
                _ => return Err("Expected identifier in declaration".into()),
            };
            syms.push(&name, Symbol::Variable(inferred.clone(), true, false));
            syms.clear_export();
            return Ok(Node::BlockDecl(
                Variable {
                    _type: inferred,
                    identifier: name,
                    hopeless: false,
                },
                body,
            ));
        }
        Some(Common(tk)) if [Sign, Semi, Walrus].contains(&tk.kind) => {
            if ty.is_none() && tk.kind != Walrus {
                return Err(
                    "In a `let` definition you you need to use := to define a value.".into(),
                );
            }

            // `let a := { T -> ... };` / `T a = { T -> ... };`: the block states its type and the
            // `;` after the `}` is mandatory. The codegen stores the value of the block in `a`.
            if tk.kind != Semi {
                if let Some(Block(Brace, body)) = iterator.peek() {
                    let (block_ty, skip) = block_type(syms, body.as_slice())?;

                    if !matches!(iterator.peek_nth(1), Some(Common(after)) if after.kind == Semi) {
                        return Err(
                            "A declaration initialized with a block `{ ... }` must end with `;` after the `}`"
                                .into(),
                        );
                    }

                    if let Some(declared) = &ty {
                        if declared.to_string() != block_ty.to_string() {
                            return Err(format!(
                                "`{name}` is declared as `{}` but its block is `{}`",
                                declared.to_string(),
                                block_ty.to_string()
                            ));
                        }
                    }

                    // the `{ ... }` and the `;`
                    iterator.next();
                    iterator.next();

                    let value: Vec<crate::compiler::nesting::Context> = body[skip..].to_vec();
                    let nodes = crate::compiler::visitor::block(&value, syms);

                    let name = release_variable(syms, name)?;
                    probe::declare(What::Variable, identifier, Some(&block_ty), syms);
                    let ty = Some(Box::new(block_ty));
                    syms.push(&name, Symbol::Variable(ty.clone(), true, false));
                    syms.clear_export();

                    return Ok(Node::BlockDecl(
                        Variable {
                            _type: ty,
                            identifier: name,
                            hopeless: false,
                        },
                        nodes,
                    ));
                }
            }

            // another name of a register with fields: `let port := reg[mem, 0x25, Port];`
            if tk.kind != Semi && syms.is_local() {
                let start = iterator.position();
                if let Some(value) = expressions::register_alone(syms, iterator) {
                    if ty.as_ref().is_none_or(|t| t.to_string() == value.ty().to_string()) {
                        let real = release_variable(syms, name)?;
                        probe::declare(What::Variable, identifier, Some(&value.ty()), syms);
                        let Expr::Live(ptr, access, ty) = value else {
                            syms.push_constant(&[], &real, value, false)?;
                            return Ok(Node::Nop);
                        };
                        // the address is the one of now, even if what makes it changes later
                        let (at, hidden) = (ptr.ty(), format!("{real}__at{}", uuid::gen_hex(32)));
                        let here = Box::new(Expr::Var(hidden.clone(), at.clone()));
                        syms.push(&hidden, Symbol::Variable(Some(Box::new(at.clone())), true, false));
                        syms.push_constant(&[], &real, Expr::Live(here, access, ty), false)?;
                        return Ok(Node::BlockDecl(
                            Variable { _type: Some(Box::new(at)), identifier: hidden, hopeless: false },
                            vec![Node::Expression(Compiled::from_expr(*ptr), true)],
                        ));
                    }
                }
                iterator.def(start);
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
                let fname = declare_function(syms, name, ret, sig, exported, at)?;
                syms.deny(&fname, lambda::peek_denied(iterator));
                if probe::on() {
                    let (params, method) = lambda::peek_params(syms, iterator);
                    let owner = syms.extending().map(CarlaType::to_string);
                    probe::declare(What::Function, identifier, Some(ret), syms);
                    probe::last(|d| (d.params, d.method, d.owner) = (params, method, owner));
                }
                fname
            } else {
                let name = release_variable(syms, name)?;
                probe::declare(What::Variable, identifier, def_type.as_deref(), syms);
                name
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
        Some(crate::compiler::nesting::Context::Common(tk)) if tk.kind == crate::compiler::scanner::TokenKind::Comma => Err(format!(
            "a declaration has one name: to open a tuple, use `if let {name}, other := value; true {{ ... }}`"
        )),
        _ => Err(format!("expected `=`, `:=` or `;` after `{name}`")),
    }
}
