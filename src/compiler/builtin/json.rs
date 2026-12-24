use super::{dispatch, json_read, kind_of, Args, Kind, Overload, Pattern};
use crate::compiler::{
    patterns::{
        expressions::{self, Expr},
        types::{CarlaType, Note},
    },
    symbols::Symbols,
};

const OVERLOADS: &[Overload] = &[
    Overload { usage: "@json(value)", params: &[Pattern::Value], run: write },
    Overload {
        usage: "@json(text, T)",
        params: &[Pattern::Text, Pattern::Type],
        run: json_read::value,
    },
    Overload {
        usage: "@json(text, pointer)",
        params: &[Pattern::Text, Pattern::Pointer],
        run: json_read::into,
    },
];

/// With one argument, a value becomes JSON ([`write`]). With a text and a type, or a pointer, the
/// JSON becomes a value ([`json_read`]).
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    dispatch(OVERLOADS, args, syms)
}

/// `@json(value)` / `@json(pointer)`: the value as JSON, in a new `heap_string` (free it with
/// `.deinit()`). Needs `@import("json")`, which has the runtime half (the writer).
///
/// ```carla
/// using Person = |string `json:"name"`, byte `id:"age"`, int `json:"-"`|;
/// let s := @json(p);          -- {"name":"Lucas","age":14}
/// ```
///
/// * a tuple whose members have `json` or `id` notes is an object. The key is the `json` note,
///   or else the `id` one; `json:"-"` leaves the member out;
/// * a tuple without those notes, or an array, is a JSON array;
/// * `bool`, integers, `string` / `heap_string` and `c_strz` (nil -> `null`) are the leaves.
///
/// The type is walked here, at compile time: the program only has a chain of writer calls, with
/// the offsets and the (already escaped) keys as literals. The value is evaluated once.
fn write(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    let value = args.value(0, syms)?;
    let mut ty = value.ty();

    // `@json(self)`: what a typed pointer points to
    let base = if ty.levels == 1 && (ty.base.is_some() || !ty.tuple.is_empty()) {
        ty.levels = 0;
        value
    } else {
        expressions::address_value(value)?
    };

    let chain = call("json_begin", vec![expressions::generic_ptr_value(base, syms)?], syms)?;
    let mut out = Writer { chain, text: String::new(), syms };
    out.value(&ty, 0, &ty.to_string())?;
    out.flush()?;

    let Writer { chain, syms, .. } = out;
    call("json_end", vec![chain], syms)
}

/// The functions of the library extend `generic_ptr`, so they are found however `json` was imported.
pub fn call(name: &str, args: Vec<Expr>, syms: &Symbols) -> Result<Expr, String> {
    expressions::extension_call("generic_ptr", name, args, syms)
        .ok_or_else(|| "the JSON library isn't in scope, use `@import(\"json\")`".to_string())
}

struct Writer<'s> {
    /// Each call takes the writer returned by the previous one: `end(int(text(begin(p), ..), ..))`.
    chain: Expr,
    /// Literal text not emitted yet, so neighbours become a single call.
    text: String,
    syms: &'s Symbols,
}

impl Writer<'_> {
    fn push(&mut self, name: &str, mut args: Vec<Expr>) -> Result<(), String> {
        let chain = std::mem::replace(&mut self.chain, Expr::Nil);
        args.insert(0, chain);
        self.chain = call(name, args, self.syms)?;
        Ok(())
    }

    fn flush(&mut self) -> Result<(), String> {
        if self.text.is_empty() {
            return Ok(());
        }
        let text = expressions::bytes_value(&std::mem::take(&mut self.text), self.syms)?;
        self.push("json_text", vec![text])
    }

    /// A value read at runtime, at `offset` bytes from the start of the root value.
    fn leaf(&mut self, name: &str, offset: i128, size: Option<i128>) -> Result<(), String> {
        self.flush()?;
        let mut args = vec![expressions::ulong_value(offset, self.syms)?];
        if let Some(size) = size {
            args.push(expressions::ulong_value(size, self.syms)?);
        }
        self.push(name, args)
    }

    /// `path` is only used in the error messages.
    fn value(&mut self, ty: &CarlaType, offset: i128, path: &str) -> Result<(), String> {
        let unsupported = |why: &str| unsupported(ty, path, why);

        match kind_of(ty)? {
            Kind::Bool => self.leaf("json_bool", offset, None),
            Kind::Str => self.leaf("json_string", offset, None),
            Kind::CStr => self.leaf("json_cstr", offset, None),
            Kind::Int { size, signed } => {
                let name = match (size > 8, signed) {
                    (false, true) => "json_int",
                    (false, false) => "json_uint",
                    (true, true) => "json_wide_int",
                    (true, false) => "json_wide_uint",
                };
                self.leaf(name, offset, Some(size))
            }
            Kind::Float { size } => {
                self.leaf(if size > 8 { "json_wide_float" } else { "json_float" }, offset, Some(size))
            }
            Kind::Pointer => unsupported("and pointers can't be serialized"),
            Kind::Void => unsupported("which has no JSON form"),
            Kind::Array { len, .. } if len < 0 => unsupported("and an array needs a known size"),
            Kind::Array { len, elem } => {
                let (stride, _) = expressions::type_layout(&elem)?;
                self.text.push('[');
                for i in 0..len {
                    if i > 0 {
                        self.text.push(',');
                    }
                    self.value(&elem, offset + i * stride, &format!("{path}[{i}]"))?;
                }
                self.text.push(']');
                Ok(())
            }
            Kind::Tuple(tuple) => {
                let (object, members) = members(&tuple, path)?;
                self.text.push(if object { '{' } else { '[' });
                for (i, member) in members.iter().enumerate() {
                    if i > 0 {
                        self.text.push(',');
                    }
                    if object {
                        self.text.push_str(&quote(member.name));
                        self.text.push(':');
                    }
                    self.value(member.ty, offset + member.offset, &member.path)?;
                }
                self.text.push(if object { '}' } else { ']' });
                Ok(())
            }
        }
    }
}

pub fn unsupported<T>(ty: &CarlaType, path: &str, why: &str) -> Result<T, String> {
    Err(format!(
        "`{path}` is a `{}`, {why} (leave it out with the note `json:\"-\"`)",
        ty.to_string()
    ))
}

/// A member of a tuple that goes to the JSON, or comes from it.
pub struct Member<'t> {
    /// Empty when the tuple is a JSON array.
    pub name: &'t str,
    pub ty: &'t CarlaType,
    /// From the start of the tuple.
    pub offset: i128,
    pub path: String,
}

/// The members of a tuple, and whether it is an object (or else an array).
pub fn members<'t>(ty: &'t CarlaType, path: &str) -> Result<(bool, Vec<Member<'t>>), String> {
    let offsets = expressions::tuple_offsets(&ty.tuple)?;
    let names: Vec<Option<&str>> = (0..ty.tuple.len())
        .map(|i| ty.notes.get(i).and_then(Option::as_ref).and_then(key))
        .collect();
    let object = names.iter().any(Option::is_some);
    let mut out: Vec<Member> = vec![];

    for (i, ((ty, offset), name)) in ty.tuple.iter().zip(offsets).zip(names).enumerate() {
        if !object {
            out.push(Member { name: "", ty, offset, path: format!("{path}[{i}]") });
            continue;
        }

        let Some(name) = name else {
            return Err(format!(
                "member {i} of `{path}` has no name: give it a `json:\"...\"` or `id:\"...\"` note"
            ));
        };
        if name == "-" {
            continue;
        }
        if name.is_empty() || name.contains([',', '\0']) {
            return Err(format!(
                "member {i} of `{path}`: `{name}` isn't a valid key (it can't be empty, and \
                 options like `,omitempty` don't exist)"
            ));
        }
        if out.iter().any(|m| m.name == name) {
            return Err(format!("two members of `{path}` have the key `{name}`"));
        }
        out.push(Member { name, ty, offset, path: format!("{path}.{name}") });
    }

    Ok((object, out))
}

/// The key of a member: its `json` note, or else its `id` one.
fn key(note: &Note) -> Option<&str> {
    note.get("json").or_else(|| note.get("id"))
}

fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
