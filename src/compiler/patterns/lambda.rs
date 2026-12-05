use crate::{
    compiler::{
        iterator::ContextIterator,
        nesting::Context::{self, Block, Common},
        node::Node::{self, Expression, Function, InternalType, Nop},
        patterns::{
            expressions::{self, Compiled},
            lambda::LambdaRunner::{Expr, Foward, Scope},
            types::{self, CarlaType, Shape, Variadic, ANY_DIM},
        },
        scanner::{
            Keywords::Mut,
            PBB::{Brace, Paren},
            Token,
            TokenKind::{Arrow, Comma, Identifier, Keyword, Semi},
        },
        symbols::{Signature, Symbols},
    },
    utils::pbb,
};

const DEFAULT_VARIADIC_NAME: &str = "varargs";
const VARIADIC_LAST: &str = "The variadic parameter (`[]T`) must be the last one";
pub const IMPLICIT_LEN_NAME: &str = "N";

#[derive(Debug, Clone, PartialEq)]
pub enum LambdaRunner {
    Scope(Vec<Context>),
    Expr(Compiled),
    Foward,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub ids: Vec<String>,
    pub ty: Box<CarlaType>,
    pub variadic: Option<Variadic>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lambda {
    pub public: bool,
    pub no_mangled: bool,
    pub extension: bool,
    pub dyn_len: bool,
    pub mutable: bool,
    pub args: Vec<Arg>,
    pub run: LambdaRunner,
}

impl Lambda {
    pub fn variadic(&self) -> Option<&Variadic> {
        self.args.last().and_then(|a| a.variadic.as_ref())
    }
}

fn is_self(ctx: &Context) -> bool {
    matches!(ctx, Common(t) if matches!(&t.kind, Identifier(id) if id == "self"))
}

fn parse_self(iter: &mut ContextIterator<'_>, in_extend: bool) -> Result<(bool, bool), String> {
    let mut mutable = false;

    let has_self = match iter.peek() {
        Some(Common(tk)) if tk.kind == Keyword(Mut) => {
            iter.next();
            match iter.next() {
                Some(ctx) if is_self(ctx) => {}
                _ => return Err("Expected `self` after `mut`".into()),
            }
            mutable = true;
            true
        }
        Some(ctx) if is_self(ctx) => {
            iter.next();
            true
        }
        _ => false,
    };

    if !has_self {
        return Ok((false, false));
    }

    if !in_extend {
        return Err("`self` is only allowed in functions inside an extend block".into());
    }

    match iter.peek() {
        None => {}
        Some(Common(tk)) if tk.kind == Comma => {
            iter.next();
        }
        _ => return Err("Expected , or ) after self".into()),
    }

    Ok((true, mutable))
}

pub fn parse_args(
    iterator: &mut ContextIterator<'_>,
    syms: &mut Symbols,
) -> Result<Vec<Arg>, String> {
    let mut args: Vec<Arg> = vec![];

    loop {
        if let Some((variadic, ty)) = types::parse_variadic(syms, iterator)? {
            let id = match iterator.peek() {
                None => DEFAULT_VARIADIC_NAME.to_string(),

                Some(Common(tk)) if tk.kind == Comma => {
                    return Err(VARIADIC_LAST.into());
                }

                Some(Common(tk)) => {
                    let Identifier(id) = &tk.kind else {
                        return Err(format!(
                            "Expected the name of the variadic parameter but was found {:?}",
                            tk.kind
                        ));
                    };

                    let id = id.clone();
                    iterator.next();
                    id
                }

                Some(Block(used, _)) => {
                    return Err(format!(
                        "Expected the name of the variadic parameter but was found {}",
                        pbb::become_block(used)
                    ));
                }
            };

            if iterator.remaining() != 0 {
                return Err(VARIADIC_LAST.into());
            }

            args.push(Arg {
                ids: vec![id],
                ty: Box::from(ty),
                variadic: Some(variadic),
            });

            break;
        }

        let Some(ctx) = iterator.next() else {
            break;
        };

        let Common(common) = ctx else {
            return Err("Context blocks are not allowed into argument blocks".into());
        };

        let Ok(ty) = types::work(common, syms, iterator) else {
            let Identifier(id) = &common.kind else {
                return Err(format!(
                    "Expected a type or a identifier into the argument block but was found {:?}",
                    common.kind
                ));
            };

            if args.len() == 0 {
                return Err("The first argument can't use an inferred type".into());
            }

            let last = args.last_mut().unwrap();
            last.ids.push(id.clone());

            if iterator.remaining() == 0 {
                break;
            }

            match iterator.next() {
                Some(Block(used, _)) => {
                    return Err(format!(
                        "Expected , or ) but was found {}",
                        pbb::become_block(used)
                    ));
                }
                Some(Common(tk)) if tk.kind != Comma => {
                    return Err(format!("Expected , or ) but was found {:?}", tk.kind));
                }
                None => return Err(format!("Expected , or ) but was found {:?}", Nop)),
                Some(_) => continue,
            }
        };

        let InternalType(internal) = ty else {
            unreachable!();
        };

        args.push(Arg {
            ids: vec![],
            ty: Box::from(internal),
            variadic: None,
        });
    }

    Ok(args)
}

fn extends_dynamic_array(syms: &Symbols, in_extend: bool) -> bool {
    if !in_extend {
        return false;
    }

    matches!(
        syms.get_extended().map(|t| t.shape()),
        Some(Some(Shape::Array { len, .. })) if len == ANY_DIM
    )
}

fn typed_params(args: &[Arg], self_ty: Option<CarlaType>) -> Vec<(String, CarlaType)> {
    let mut params = Vec::new();

    if let Some(ty) = self_ty {
        params.push(("self".to_string(), ty));
    }

    params.extend(args.iter().flat_map(|arg| {
        arg.ids
            .iter()
            .map(move |id| (id.clone(), arg.ty.as_ref().clone()))
    }));

    params
}

struct Header {
    extension: bool,
    mutable: bool,
    dyn_len: bool,
    args: Vec<Arg>,
}

fn parse_header(
    ctx: &[Context],
    syms: &mut Symbols,
    in_extend: bool,
) -> Result<Header, String> {
    let mut iter = ContextIterator::new(ctx, 0);
    let (extension, mutable) = parse_self(&mut iter, in_extend)?;
    let mut args = parse_args(&mut iter, syms)?;

    let dyn_len = extends_dynamic_array(syms, in_extend);
    if dyn_len {
        if args
            .iter()
            .any(|a| a.ids.iter().any(|id| id == IMPLICIT_LEN_NAME))
        {
            return Err(format!(
                "`{IMPLICIT_LEN_NAME}` is the implicit length of the extended array and can't be used as a parameter name"
            ));
        }

        let ulong = CarlaType::named("ulong", syms)
            .ok_or("extending a dynamic array needs the `ulong` type in scope")?;

        args.insert(
            0,
            Arg {
                ids: vec![IMPLICIT_LEN_NAME.to_string()],
                ty: Box::new(ulong),
                variadic: None,
            },
        );
    }

    Ok(Header {
        extension,
        mutable,
        dyn_len,
        args,
    })
}

fn read_signature(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Signature, String> {
    let err = "After a fn you need to use a parenthesis context block with arguments";

    let Some(Common(_fn)) = iterator.next() else {
        return Err(err.into());
    };

    let Some(Block(block, ctx)) = iterator.next() else {
        return Err(err.into());
    };

    if block != &Paren {
        return Err(err.into());
    }

    let in_extend = syms.extending().is_some();
    let header = parse_header(ctx.as_slice(), syms, in_extend)?;

    Ok(Signature::new(&header.args, header.dyn_len))
}

pub fn peek_signature(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Signature, String> {
    let backup = iterator.position();
    let signature = read_signature(syms, iterator);
    iterator.def(backup);
    signature
}

pub fn work(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    work_in(token, syms, iterator, false)
}

pub fn work_in(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
    in_extend: bool,
) -> Result<Node, String> {
    let err = "After a fn you need to use a parenthesis context block with arguments".into();
    let Some(Block(block, ctx)) = iterator.next() else {
        return Err(err);
    };

    if block != &Paren {
        return Err(err);
    }

    let Header {
        extension,
        mutable,
        dyn_len,
        args,
    } = parse_header(ctx.as_slice(), syms, in_extend)?;

    match iterator.next() {
        Some(Common(semi)) if semi.kind == Semi => Ok(Function(Lambda {
            run: Foward,
            no_mangled: false,
            public: true,
            extension,
            dyn_len,
            mutable,
            args,
        })),
        Some(Common(arrow)) if arrow.kind == Arrow => {
            let err = "Enter a valid expression in the function return".into();
            let Some(Common(next)) = iterator.next() else {
                return Err(err);
            };

            if !expressions::starts_with(&next.kind) {
                return Err(err);
            }

            let self_ty = extension.then(|| syms.get_extended().unwrap().clone());
            let params = typed_params(&args, self_ty);

            let e = syms.temporary(&params, |s| expressions::work(next, s, iterator));

            let Ok(Expression(expr, eof)) = e else {
                return e;
            };

            if eof {
                return Err(
                    "A single line function return value can't be finished with EOF or EOC".into(),
                );
            }

            Ok(Function(Lambda {
                run: Expr(expr),
                no_mangled: false,
                public: true,
                extension,
                dyn_len,
                mutable,
                args,
            }))
        }
        Some(Block(ppb, body_ctx)) if ppb == &Brace => Ok(Function(Lambda {
            run: Scope(body_ctx.clone()),
            no_mangled: false,
            public: true,
            extension,
            dyn_len,
            mutable,
            args,
        })),
        Some(Block(used, _)) => Err(format!(
            "Expected -> or {{}} but was found {}",
            pbb::become_block(used)
        )),
        Some(Common(tk)) => Err(format!("Expected -> or {{}} but was found {:?}", tk.kind)),
        None => Err("Expected -> or {} but was found EOF".into()),
    }
}
