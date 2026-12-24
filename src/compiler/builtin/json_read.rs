use super::{
    json::{self, Member},
    kind_of, members, zero, Args, Kind,
};
use crate::compiler::{
    patterns::{
        expressions::{self, Expr},
        types::CarlaType,
    },
    symbols::Symbols,
};

/// `@json(text, T)`: the opposite of `@json(value)`. Reads the JSON in `text` (a `string`, a
/// `heap_string` or a `c_strz`) and gives `|T, bool, c_strz, ulong|`: the value, whether it worked,
/// or else the error and the byte where it is.
///
/// ```carla
/// if let p, ok, error, at := @json(text, Person); ok { ... }
/// @jsonfree(&p);          -- the strings that were read
/// ```
///
/// The type is walked here, with the rules of `@json(value)`, and becomes a text (see [`schema`])
/// that the `json` library follows while it reads: the members of an object come in any order.
pub fn value(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    let ty = args.ty(1, syms)?;
    let schema = expressions::bytes_value(&schema(&ty, &ty.to_string())?, syms)?;

    // The function fills a temporary with the whole result and gives its address back, so the
    // text is read, and the slot is made, only once.
    let mut items = vec![zero::zero(&ty, syms)?];
    items.extend(status(syms)?);
    let slot = expressions::tuple_value(items);
    let result = slot.ty();
    let offsets = expressions::tuple_offsets(members(&result)?)?;

    let out = expressions::generic_ptr_value(expressions::address_value(slot)?, syms)?;
    let (name, text) = source(args, syms)?;
    let mut call = vec![text, schema, out];
    for offset in &offsets[1..] {
        call.push(expressions::ulong_value(*offset, syms)?);
    }

    let filled = json::call(&format!("json_value_{name}"), call, syms)?;
    expressions::deref_value(expressions::cast_value(filled, &result.pointer_to(), syms)?)
}

/// `@json(text, ptr)`: the same, into the value `ptr` points to. Gives `|bool, c_strz, ulong|`.
/// The members with the note `json:"-"` keep what they had.
pub fn into(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    let (ptr, schema) = target(args, 1, syms)?;
    let (name, text) = source(args, syms)?;
    json::call(&format!("json_into_{name}"), vec![text, schema, ptr], syms)
}

/// `bool`, `c_strz`, `ulong`
fn status(syms: &Symbols) -> Result<[Expr; 3], String> {
    Ok([
        expressions::bool_value(false, syms)?,
        expressions::cstr_value("", syms)?,
        expressions::ulong_value(0, syms)?,
    ])
}

/// The text to read, and which functions of the library take it.
fn source(args: &Args, syms: &mut Symbols) -> Result<(&'static str, Expr), String> {
    let text = args.value(0, syms)?;
    if matches!(kind_of(&text.ty())?, Kind::CStr) {
        return Ok(("cstr", text));
    }
    let text = expressions::address_value(text)?;
    Ok(("string", expressions::generic_ptr_value(text, syms)?))
}

/// `@jsonfree(ptr)`: frees every string of a value that `@json(text, ..)` filled, and makes them null.
pub fn free(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@jsonfree(pointer)")?;
    let (ptr, schema) = target(args, 0, syms)?;
    json::call("json_free", vec![schema, ptr], syms)
}

fn target(args: &Args, i: usize, syms: &mut Symbols) -> Result<(Expr, Expr), String> {
    let ptr = args.value(i, syms)?;
    let mut ty = ptr.ty();
    if ty.levels != 1 || (ty.base.is_none() && ty.tuple.is_empty()) {
        return Err(format!(
            "argument {} has to be a pointer to the value, found `{}` (use `&value`)",
            i + 1,
            ty.to_string()
        ));
    }
    ty.levels = 0;

    let schema = expressions::bytes_value(&schema(&ty, &ty.to_string())?, syms)?;
    Ok((expressions::generic_ptr_value(ptr, syms)?, schema))
}

/// The type as a text. Numbers are decimal and end with `;`:
///
/// * `i8;` `u8;` `f8;`: an integer, with or without a sign, and a float, with their bytes;
/// * `b`, `s`, `c`: `bool`, `string` and `c_strz`;
/// * `[count;stride;` and the element: an array;
/// * `{count;` or `(count;` and the members: an object, or a tuple that is a JSON array. A member
///   is `offset;length of the key;length of its schema;`, the key and its schema.
fn schema(ty: &CarlaType, path: &str) -> Result<String, String> {
    let unsupported = |why: &str| json::unsupported(ty, path, why);

    Ok(match kind_of(ty)? {
        Kind::Bool => "b".into(),
        Kind::Str => "s".into(),
        Kind::CStr => "c".into(),
        Kind::Int { size, signed: true } => format!("i{size};"),
        Kind::Int { size, signed: false } => format!("u{size};"),
        Kind::Float { size } if size > 8 => {
            return unsupported("and floats of more than 64 bits can't be read yet");
        }
        Kind::Float { size } => format!("f{size};"),
        Kind::Pointer => return unsupported("and pointers can't be read from JSON"),
        Kind::Void => return unsupported("which has no JSON form"),
        Kind::Array { len, .. } if len < 0 => {
            return unsupported("and an array needs a known size");
        }
        Kind::Array { len, elem } => {
            let (stride, _) = expressions::type_layout(&elem)?;
            format!("[{len};{stride};{}", schema(&elem, &format!("{path}[]"))?)
        }
        Kind::Tuple(tuple) => {
            let (object, members) = json::members(&tuple, path)?;
            let mut out = format!("{}{};", if object { '{' } else { '(' }, members.len());
            for Member { name, ty, offset, path } in members {
                let inner = schema(ty, &path)?;
                out.push_str(&format!("{offset};{};{};{name}{inner}", name.len(), inner.len()));
            }
            out
        }
    })
}
