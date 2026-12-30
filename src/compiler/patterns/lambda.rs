use crate::{
    compiler::{
        iterator::ContextIterator,
        nesting::Context::{self, Block, Common},
        node::Node::{self, Expression, Function, InternalType, Nop},
        patterns::{
            expressions::{self, Compiled},
            lambda::LambdaRunner::{Denied, Expr, Foward, Scope},
            types::{self, CarlaType, Shape, Variadic, ANY_DIM},
        },
        probe::{self, What},
        scanner::{
            Keywords::{Mut, NoPanic, Unsafe, Volatile},
            PBB::{Brace, Paren},
            Token,
            TokenKind::{Arrow, Comma, Identifier, Keyword, Semi, String as Str, Wild},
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
    /// `fn(...) @error("why");`: there is no function, and who calls it gets the text.
    Denied,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub ids: Vec<String>,
    pub ty: Box<CarlaType>,
    pub variadic: Option<Variadic>,
}

/// What goes between the parameters and the body: `fn(int x) volatile! nopanic! unsafe! { ... }`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Modifiers {
    /// Each access to the memory is done, and in the order it's written.
    pub volatile: bool,
    /// A `panic!` in it, or in what it calls, only makes it return zero.
    pub nopanic: bool,
    /// A `var` can take the name of another variable without a warning.
    pub unsafe_names: bool,
}

pub fn modifiers(iterator: &mut ContextIterator<'_>) -> Result<Modifiers, String> {
    let mut found = Modifiers::default();
    loop {
        let (flag, name) = match iterator.peek() {
            Some(Common(t)) if t.kind == Keyword(Volatile) => (&mut found.volatile, "volatile!"),
            Some(Common(t)) if t.kind == Keyword(NoPanic) => (&mut found.nopanic, "nopanic!"),
            Some(Common(t)) if t.kind == Keyword(Unsafe) => (&mut found.unsafe_names, "unsafe!"),
            _ => return Ok(found),
        };
        if std::mem::replace(flag, true) {
            return Err(format!("`{name}` is there twice"));
        }
        iterator.next();
    }
}

pub const DENIED: &str = "@error";

/// `("why");`, after the `@error`.
pub fn denied(iterator: &mut ContextIterator<'_>) -> Result<String, String> {
    let err = || format!("`{DENIED}` in the place of the body says why the function can't be used: `fn() {DENIED}(\"why\");`");
    let why = match iterator.next() {
        Some(Block(Paren, args)) => match args.as_slice() {
            [Common(t)] => match &t.kind {
                Str(why) if !why.is_empty() => why.clone(),
                _ => return Err(err()),
            },
            _ => return Err(err()),
        },
        _ => return Err(err()),
    };
    match iterator.next() {
        Some(Common(t)) if t.kind == Semi => Ok(why),
        _ => Err(err()),
    }
}

/// Why the function that comes now can't be used, when it has an `@error` in the place of its body.
pub fn peek_denied(iterator: &mut ContextIterator<'_>) -> Option<String> {
    let backup = iterator.position();
    iterator.next(); // `fn`
    iterator.next(); // its parameters
    let why = modifiers(iterator).ok().and_then(|_| match iterator.next() {
        Some(Common(t)) if matches!(&t.kind, Identifier(id) if id == DENIED) => denied(iterator).ok(),
        _ => None,
    });
    iterator.def(backup);
    why
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lambda {
    pub modifiers: Modifiers,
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
            probe::declare(What::Parameter, common, Some(&last.ty), syms);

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
) -> Result<(Signature, bool), String> {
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

    Ok((Signature::new(&header.args, header.dyn_len), header.extension))
}

/// Its parameters, and if it has a `self`.
pub fn peek_signature(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<(Signature, bool), String> {
    let backup = iterator.position();
    let signature = read_signature(syms, iterator);
    iterator.def(backup);
    signature
}

/// The parameters as text, `int a, c_strz b`, and whether there is a `self`.
pub fn peek_params(syms: &mut Symbols, iterator: &mut ContextIterator<'_>) -> (String, bool) {
    let in_extend = syms.extending().is_some();
    let Some(Block(Paren, ctx)) = iterator.peek_nth(1) else {
        return Default::default();
    };
    let ctx = ctx.clone();
    let Ok(header) = parse_header(&ctx, syms, in_extend) else {
        return Default::default();
    };

    let mut params: Vec<String> = vec![];
    if header.extension {
        params.push(if header.mutable { "mut self" } else { "self" }.into());
    }
    for arg in header.args.iter().skip(header.dyn_len as usize) {
        let ty = match &arg.variadic {
            Some(Variadic::Any) => "[]dyn".to_string(),
            Some(Variadic::Typed(t)) => format!("[]{}", t.to_string()),
            None => arg.ty.to_string(),
        };
        params.extend(arg.ids.iter().map(|id| format!("{ty} {id}")));
    }
    (params.join(", "), header.extension)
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

    let modifiers = modifiers(iterator)?;

    match iterator.next() {
        Some(Common(semi)) if semi.kind == Semi => Ok(Function(Lambda {
            modifiers,
            run: Foward,
            no_mangled: false,
            public: true,
            extension,
            dyn_len,
            mutable,
            args,
        })),
        Some(Common(t)) if matches!(&t.kind, Identifier(id) if id == DENIED) => {
            denied(iterator)?;
            Ok(Function(Lambda {
                modifiers,
                run: Denied,
                no_mangled: false,
                public: true,
                extension,
                dyn_len,
                mutable,
                args,
            }))
        }
        Some(Common(arrow)) if arrow.kind == Arrow => {
            let err = "Enter a valid expression in the function return".into();
            let Some(Common(next)) = iterator.next() else {
                return Err(err);
            };

            // `fn() -> _;`: a function that does nothing
            if next.kind == Wild {
                match iterator.next() {
                    Some(Common(semi)) if semi.kind == Semi => {}
                    _ => return Err("Expected `;` after `-> _`".into()),
                }
                return Ok(Function(Lambda {
                    modifiers,
                    run: Scope(vec![Common(next.clone())]),
                    no_mangled: false,
                    public: true,
                    extension,
                    dyn_len,
                    mutable,
                    args,
                }));
            }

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
                modifiers,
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
            modifiers,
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
