//! Compile-time `@builtins` for type reflection.
//!
//! Every builtin lives in its own file and is a plain Rust function. Value builtins return an
//! `Expr` (built only through the `expressions::*_value` helpers, so the expression parser and
//! the codegen treat them like any literal / tuple). Type builtins return a `CarlaType` and are
//! used by the type parser.
//!
//! | builtin                         | gives                                              |
//! |---------------------------------|----------------------------------------------------|
//! | `@typeof(v)`                    | the type of `v` (type position)                    |
//! | `@typename(T / v)`              | `c_strz` with the type name                        |
//! | `@sizeof(T / v)`                | `int` size in bytes                                |
//! | `@alignof(T / v)`               | `int` alignment in bytes                           |
//! | `@offsetof(T / v, i)`           | `int` byte offset of member `i`                    |
//! | `@typeinfo(T / v)`              | `\|c_strz name, int size, int align, int fields\|` |
//! | `@fieldinfo(T / v, i)`          | `\|c_strz type, int offset, int size, c_strz note\|` |
//! | `@note(T / v, i, "key")`        | `c_strz` value of `key` in the note of member `i`  |
//! | `@hasnote(T / v, i, "key")`     | `bool`                                             |
//! | `@fieldindex(T / v, "k", "v")`  | `int` index of the member whose note has `k:"v"`   |
//! | `@field(ptr, "k", "v")`         | the member itself (l-value) found by its note      |
//! | `@field(ptr, i)`                | member `i` itself (l-value)                        |
//! | `@fieldtype(T / v, i)`          | the type of member `i` (type position)             |
//! | `@fieldcount(T / v)`            | `int` how many members                             |
//! | `@hasfield(T / v, "k", "v")`    | `bool`, whether a member has the note `k:"v"`      |
//! | `@setfield(ptr, "k", name, v)`  | assigns a member by name, `bool` (found or not)    |
//! | `@getfield(ptr, "k", name, out)`| copies a member by name to `out`, `bool`           |
//! | `@elemtype(T / v)`              | the type an array or a pointer has inside          |
//! | `@kind(T / v)`                  | `c_strz`: `int`, `tuple`, `array`...               |
//! | `@zero(T)`                      | a `T` with everything at zero                      |
//! | `@vtable(T)`                    | the hidden table of the `T` of a function          |
//! | `@json(v / ptr)`                | `heap_string` with the value as JSON               |
//! | `@json(text, T)`                | reads JSON, `\|T, bool, c_strz, ulong\|`           |
//! | `@json(text, ptr)`              | reads JSON into a value, `\|bool, c_strz, ulong\|` |
//! | `@jsonfree(ptr)`                | frees the strings that `@json(text, ..)` made      |
//!
//! A builtin that takes its arguments in more than one way has a table of [`Overload`]s, and
//! [`dispatch`] picks the one whose patterns match the call (`@json`, `@field`).
//!
//! Statement builtins return a whole `Node`:
//!
//! | `@destruct(v)` / `@destruct(v, "key")` | `if var <notes of key "id">... := v; false {}` |

use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns::{
        expressions::{self, Expr},
        types::{self, Base, CarlaType, Note},
    },
    scanner::{
        PBB::Paren,
        TokenKind::{Integer, Semi, String as Str},
    },
    symbols::{Symbol::{self, BType, TypeAlias}, Symbols},
};
use crate::{compiler::abi, morgana::MorganaType};

mod access;
mod alignof;
mod destruct;
mod elemtype;
mod field;
mod fieldcount;
mod fieldindex;
mod fieldinfo;
mod fieldtype;
mod hasfield;
mod hasnote;
mod json;
mod json_read;
mod kind;
mod note;
mod offsetof;
pub mod pretty;
mod sizeof;
mod r#typeof;
mod typeinfo;
mod typename;
mod vtable;
mod zero;

pub type ValueBuiltin = fn(&Args, &mut Symbols) -> Result<Expr, String>;
pub type TypeBuiltin = fn(&Args, &mut Symbols) -> Result<CarlaType, String>;
pub type StmtBuiltin = fn(&Args, &mut Symbols) -> Result<Node, String>;

/// Builtins that produce a value.
pub fn value(id: &str) -> Option<ValueBuiltin> {
    Some(match id {
        "@typename" => typename::run,
        "@sizeof" => sizeof::run,
        "@alignof" => alignof::run,
        "@offsetof" => offsetof::run,
        "@typeinfo" => typeinfo::run,
        "@fieldinfo" => fieldinfo::run,
        "@note" => note::run,
        "@hasnote" => hasnote::run,
        "@fieldindex" => fieldindex::run,
        "@field" => field::run,
        "@fieldcount" => fieldcount::run,
        "@hasfield" => hasfield::run,
        "@setfield" => access::set,
        "@getfield" => access::get,
        "@kind" => kind::run,
        "@vtable" => vtable::run,
        "@zero" => zero::run,
        "@json" => json::run,
        "@jsonfree" => json_read::free,
        _ => return None,
    })
}

/// Builtins that produce a type.
pub fn ty(id: &str) -> Option<TypeBuiltin> {
    Some(match id {
        "@typeof" => r#typeof::run,
        "@fieldtype" => fieldtype::run,
        "@elemtype" => elemtype::run,
        _ => return None,
    })
}

/// Builtins that are a whole statement.
pub fn stmt(id: &str) -> Option<StmtBuiltin> {
    Some(match id {
        "@destruct" => destruct::run,
        _ => return None,
    })
}

/// What an argument has to be for an [`Overload`] to match.
#[derive(Clone, Copy)]
pub enum Pattern {
    /// Any value.
    Value,
    /// A `string`, a `heap_string` or a `c_strz`.
    Text,
    /// A type.
    Type,
    /// A typed pointer: `&v`, `self`.
    Pointer,
    /// An integer literal.
    Index,
    /// A string literal.
    Literal,
}

/// One of the ways to call a builtin.
pub struct Overload {
    pub usage: &'static str,
    pub params: &'static [Pattern],
    pub run: ValueBuiltin,
}

/// Runs the first overload whose patterns match the arguments.
pub fn dispatch(table: &[Overload], args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    for overload in table.iter().filter(|o| o.params.len() == args.len()) {
        let matches = (overload.params.iter().enumerate()).all(|(i, p)| args.matches(i, *p, syms));
        if matches {
            return (overload.run)(args, syms);
        }
    }

    // an argument with an error of its own matches nothing: that error is the one to show
    for i in 0..args.len() {
        args.type_or_value(i, syms)?;
    }
    let usages: Vec<String> = table.iter().map(|o| format!("`{}`", o.usage)).collect();
    Err(format!("no version of it takes these arguments; use {}", usages.join(" or ")))
}

/// `@name(args);` at statement level: reads the arguments and the `;`, then runs `run`.
pub fn run_stmt(
    id: &str,
    run: StmtBuiltin,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let Some(Block(Paren, body)) = it.next() else {
        return Err(format!("`{id}` needs its arguments between parentheses: `{id}(...);`"));
    };

    let args = Args::new(id, body.as_slice())?;
    let node = run(&args, syms).map_err(|e| format!("{id}: {e}"))?;

    match it.next() {
        Some(Common(tk)) if tk.kind == Semi => Ok(node),
        _ => Err(format!("expected `;` after `{id}(...)`")),
    }
}

/// The arguments of a builtin call, still unparsed: each one is parsed by what the
/// builtin expects in that position (a type, a value, a string, an index).
pub struct Args<'c> {
    pub name: String,
    parts: Vec<&'c [Context]>,
}

impl<'c> Args<'c> {
    pub fn new(name: &str, body: &'c [Context]) -> Result<Self, String> {
        Ok(Self {
            name: name.to_string(),
            parts: expressions::split_args(body)?,
        })
    }

    pub fn expect(&self, n: usize, usage: &str) -> Result<(), String> {
        if self.parts.len() != n {
            return Err(format!(
                "expected {n} argument(s), found {}; usage: `{}`",
                self.parts.len(),
                usage
            ));
        }
        Ok(())
    }

    fn part(&self, i: usize) -> Result<&'c [Context], String> {
        self.parts
            .get(i)
            .copied()
            .ok_or_else(|| format!("missing argument {}", i + 1))
    }

    /// Argument `i` as a type (`int`, `Person`, `|int, byte|`, `.[int; 3]`, ...).
    pub fn ty(&self, i: usize, syms: &mut Symbols) -> Result<CarlaType, String> {
        let ctx = self.part(i)?;
        let mut sub = ContextIterator::new(ctx, 0);
        let Some(Common(first)) = sub.next() else {
            return Err(format!("argument {} should be a type", i + 1));
        };

        let Node::InternalType(ty) = types::work(first, syms, &mut sub)? else {
            return Err(format!("argument {} should be a type", i + 1));
        };

        if sub.remaining() > 0 {
            return Err(format!("leftover tokens in argument {}", i + 1));
        }

        Ok(ty)
    }

    /// Argument `i` as a value. It is only inspected, never emitted.
    pub fn value(&self, i: usize, syms: &mut Symbols) -> Result<Expr, String> {
        expressions::parse_expr_in(self.part(i)?, syms)
    }

    /// Argument `i` as a type, or, when it isn't one, the type of the value it is.
    pub fn type_or_value(&self, i: usize, syms: &mut Symbols) -> Result<CarlaType, String> {
        match self.ty(i, syms) {
            Ok(ty) => Ok(ty),
            Err(type_err) => self.value(i, syms).map(|v| v.ty()).map_err(|value_err| {
                format!(
                    "argument {} is neither a type ({type_err}) nor a value ({value_err})",
                    i + 1
                )
            }),
        }
    }

    fn matches(&self, i: usize, pattern: Pattern, syms: &mut Symbols) -> bool {
        let mut value = || self.value(i, syms).map(|v| v.ty());
        match pattern {
            Pattern::Value => value().is_ok(),
            Pattern::Text => value()
                .and_then(|ty| kind_of(&ty))
                .is_ok_and(|kind| matches!(kind, Kind::Str | Kind::CStr)),
            Pattern::Pointer => value()
                .is_ok_and(|ty| ty.levels > 0 && (ty.base.is_some() || !ty.tuple.is_empty())),
            Pattern::Type => self.ty(i, syms).is_ok(),
            Pattern::Index => self.index(i).is_ok(),
            Pattern::Literal => self.str(i).is_ok(),
        }
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Argument `i` as a value, ready to be emitted (it is evaluated at runtime).
    pub fn compiled(&self, i: usize, syms: &mut Symbols) -> Result<expressions::Compiled, String> {
        let ctx = self.part(i)?;
        let mut sub = ContextIterator::new(ctx, 0);
        let value = expressions::parse(syms, &mut sub)?;

        if sub.remaining() > 0 {
            return Err(format!("leftover tokens in argument {}", i + 1));
        }

        Ok(value)
    }

    /// Argument `i` as a string literal: `"id"`.
    pub fn str(&self, i: usize) -> Result<String, String> {
        match self.part(i)? {
            [Common(tk)] => match &tk.kind {
                Str(s) => Ok(s.clone()),
                _ => Err(format!("argument {} should be a string literal", i + 1)),
            },
            _ => Err(format!("argument {} should be a string literal", i + 1)),
        }
    }

    /// Argument `i` as an integer literal (a member index).
    pub fn index(&self, i: usize) -> Result<usize, String> {
        match self.part(i)? {
            [Common(tk)] => match tk.kind {
                Integer(n) if n >= 0 => Ok(n as usize),
                _ => Err(format!("argument {} should be a non-negative integer literal", i + 1)),
            },
            _ => Err(format!("argument {} should be a non-negative integer literal", i + 1)),
        }
    }
}

/// What a type is, with its aliases followed.
pub enum Kind {
    Int { size: i128, signed: bool },
    Float { size: i128 },
    Bool,
    /// `string` and `heap_string`
    Str,
    CStr,
    /// The tuple itself, without the aliases.
    Tuple(CarlaType),
    /// `len` is negative when the size isn't known.
    Array { len: i128, elem: CarlaType },
    Pointer,
    Void,
}

pub fn kind_of(ty: &CarlaType) -> Result<Kind, String> {
    if ty.levels > 0 {
        return Ok(Kind::Pointer);
    }
    if let Some(len) = ty.dim.first() {
        let mut elem = ty.clone();
        elem.dim.remove(0);
        return Ok(Kind::Array { len: *len, elem });
    }
    if !ty.tuple.is_empty() {
        return Ok(Kind::Tuple(ty.clone()));
    }

    let no_kind = || format!("`{}` isn't a type with a value", ty.to_string());
    let Some(Base { id, symbol }) = &ty.base else {
        return Err(no_kind());
    };

    // the std types can be inside a namespace (`io.string`)
    match abi::display_name(id).rsplit('.').next() {
        Some("string" | "heap_string") => return Ok(Kind::Str),
        Some("c_strz") => return Ok(Kind::CStr),
        Some("bool") => return Ok(Kind::Bool),
        _ => {}
    }

    let size = || expressions::type_layout(ty).map(|(size, _)| size);
    match symbol {
        TypeAlias(inner) => kind_of(inner),
        BType(MorganaType::Integer(_)) => Ok(Kind::Int { size: size()?, signed: true }),
        BType(MorganaType::UInteger(_)) | Symbol::Enum(_) | Symbol::Layout(_) => Ok(Kind::Int { size: size()?, signed: false }),
        BType(MorganaType::Float(_)) => Ok(Kind::Float { size: size()? }),
        BType(MorganaType::Ptr) => Ok(Kind::Pointer),
        BType(MorganaType::Void) => Ok(Kind::Void),
        _ => Err(no_kind()),
    }
}

/// The tuple that a pointer of type `ptr` points to.
pub fn pointee(ptr: &CarlaType) -> Result<CarlaType, String> {
    if ptr.levels != 1 {
        return Err(format!(
            "the first argument has to be a pointer to a tuple, found `{}` (use `&value`)",
            ptr.to_string()
        ));
    }
    let mut ty = ptr.clone();
    ty.levels = 0;
    members(&ty)?;
    Ok(ty)
}

/// The members of the tuple `ty` (aliases followed).
pub fn members(ty: &CarlaType) -> Result<&[CarlaType], String> {
    ty.tuple_items()
        .ok_or_else(|| format!("`{}` isn't a tuple", ty.to_string()))
}

/// Checks that member `i` exists in the tuple `ty` and returns its type.
pub fn member(ty: &CarlaType, i: usize) -> Result<&CarlaType, String> {
    let items = members(ty)?;
    items.get(i).ok_or_else(|| {
        format!(
            "member {i} is out of bounds: `{}` has {} member(s)",
            ty.to_string(),
            items.len()
        )
    })
}

/// The note of member `i`, if it has one.
pub fn member_note(ty: &CarlaType, i: usize) -> Result<Option<&Note>, String> {
    member(ty, i)?;
    Ok(ty
        .tuple_notes()
        .and_then(|notes| notes.get(i))
        .and_then(Option::as_ref))
}

/// Index of the member whose note has `key:"value"`. Exactly one member may match.
pub fn member_by_note(ty: &CarlaType, key: &str, value: &str) -> Result<usize, String> {
    members(ty)?;
    let notes = ty.tuple_notes().unwrap_or(&[]);

    let mut found = notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.as_ref().and_then(|n| n.get(key)) == Some(value))
        .map(|(i, _)| i);

    let Some(first) = found.next() else {
        return Err(format!(
            "no member of `{}` has the note `{key}:\"{value}\"`",
            ty.to_string()
        ));
    };

    if let Some(second) = found.next() {
        return Err(format!(
            "members {first} and {second} of `{}` both have the note `{key}:\"{value}\"`",
            ty.to_string()
        ));
    }

    Ok(first)
}
