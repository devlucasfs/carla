//! `%:#` in `printf` and `sprintf`: the value written as Carla does, with the members named after
//! their `id` note, one in each line.
//!
//! ```carla
//! using Person = |int `id:"id"`, string `id:"name"`, byte|;
//! io.printf("%:#\n", p);
//! -- Person {
//! --     id: 7,
//! --     name: "Lucas",
//! --     17
//! -- }
//! ```
//!
//! The format is read at run time, so the type goes with the argument: in a program that has a
//! `%:#`, the name of the type of each `[]dyn` argument has a NUL after it and then the text made
//! here, which `stdio` follows. Who reads the name stops at the NUL. Other programs have neither
//! the texts nor the code that reads them: `constexpr(runa: pretty == 1)`.

use super::{kind_of, Kind};
use crate::compiler::{
    abi,
    patterns::{
        expressions,
        types::{CarlaType, Note},
    },
    symbols::Symbol::TypeAlias,
};

/// Spaces of each level.
const INDENT: usize = 4;

/// What to print for an argument of type `ty`. Numbers are decimal and end with `;`.
///
/// It starts with where the value is: `*`, the slot of the argument has its address, or `=`, the
/// slot has the value itself, widened to 8 bytes. Then, in the order they are printed:
///
/// * `t8;`: the next 8 bytes, as they are;
/// * `i4;0;` `u4;0;` `f4;0;`: an integer, with or without a sign, and a float, with their size and
///   where they are. `d4;0;` is a float of 4 bytes that was widened to 8;
/// * `b0;` `s0;` `c0;` `p0;`: `bool`, `string`, `c_strz` and a pointer;
/// * `[3;8;0;4;5;`: 3 elements, one at each 8 bytes from 0, each in a line with 4 spaces before it
///   (with 0, all in the same line). The next 5 bytes print one of them.
pub fn describe(ty: &CarlaType) -> String {
    let ty = unalias(ty);
    let mut out = String::new();

    let target = pointee(ty);
    let done = if let Some(target) = &target {
        out.push('*');
        value(target, 0, 0, &mut out)
    } else {
        match kind_of(ty) {
            Ok(Kind::Tuple(_) | Kind::Array { .. } | Kind::Str) => {
                out.push('*');
                value(ty, 0, 0, &mut out)
            }
            Ok(Kind::Int { size, .. } | Kind::Float { size }) if size > 8 => {
                out.push('*');
                value(ty, 0, 0, &mut out)
            }
            Ok(Kind::Int { signed, .. }) => {
                out.push_str(if signed { "=i8;0;" } else { "=u8;0;" });
                Ok(())
            }
            Ok(Kind::Float { size }) => {
                out.push_str(&format!("=d{size};0;"));
                Ok(())
            }
            _ => {
                out.push('=');
                value(ty, 0, 0, &mut out)
            }
        }
    };

    // it can be the argument of a plain `%`, so a type without a form isn't an error
    if done.is_err() {
        out = String::from("=");
        text(&format!("<{}>", ty.to_string()), &mut out);
    }
    out
}

/// The pointer behind the aliases (`using Ref = Person*`), and any other type as it is: its name is
/// shown, and `c_strz` is also an alias of a pointer.
fn unalias(ty: &CarlaType) -> &CarlaType {
    if !matches!(kind_of(ty), Ok(Kind::Pointer)) {
        return ty;
    }
    let mut inner = ty;
    while inner.levels == 0 {
        match inner.base.as_ref().map(|b| &b.symbol) {
            Some(TypeAlias(next)) => inner = next,
            _ => break,
        }
    }
    inner
}

/// The tuple or the array that a pointer points to: it is shown instead of the address.
fn pointee(ty: &CarlaType) -> Option<CarlaType> {
    if ty.levels != 1 || (ty.base.is_none() && ty.tuple.is_empty()) {
        return None;
    }
    let mut target = ty.clone();
    target.levels = 0;
    match kind_of(&target) {
        Ok(Kind::Tuple(_)) => Some(target),
        Ok(Kind::Array { len, .. }) if len >= 0 => Some(target),
        _ => None,
    }
}

fn text(s: &str, out: &mut String) {
    out.push_str(&format!("t{};{s}", s.len()));
}

/// The members of a tuple, and the elements of an array that are tuples or arrays, have a line each.
/// `indent`: how many spaces the line where the value starts has.
fn value(ty: &CarlaType, at: i128, indent: usize, out: &mut String) -> Result<(), String> {
    let inside = indent + INDENT;
    let line = |spaces: usize| format!("\n{}", " ".repeat(spaces));

    // `Person { ... }`; a type without a name is only the braces
    let open = match &ty.base {
        Some(base) if ty.dim.is_empty() => format!("{} {{", abi::display_name(&base.id)),
        _ => "{".to_string(),
    };

    match kind_of(ty)? {
        Kind::Bool => out.push_str(&format!("b{at};")),
        Kind::Str => out.push_str(&format!("s{at};")),
        Kind::CStr => out.push_str(&format!("c{at};")),
        Kind::Pointer => out.push_str(&format!("p{at};")),
        Kind::Int { size, signed } => {
            out.push_str(&format!("{}{size};{at};", if signed { 'i' } else { 'u' }));
        }
        Kind::Float { size } => out.push_str(&format!("f{size};{at};")),
        Kind::Void => return Err("it has no value".into()),
        Kind::Array { len, .. } if len < 0 => return Err("its size isn't known".into()),
        Kind::Array { len, elem } => {
            let (stride, _) = expressions::type_layout(&elem)?;
            let mut each = String::new();
            let lines = matches!(kind_of(&elem)?, Kind::Tuple(_) | Kind::Array { .. });
            value(&elem, 0, if lines { inside } else { indent }, &mut each)?;

            if len == 0 {
                text(&format!("{open} }}"), out);
                return Ok(());
            }
            let (first, last) = if lines { (line(inside), line(indent)) } else { (" ".into(), " ".into()) };
            text(&format!("{open}{first}"), out);
            let spaces = if lines { inside } else { 0 };
            out.push_str(&format!("[{len};{stride};{at};{spaces};{};{each}", each.len()));
            text(&format!("{last}}}"), out);
        }
        Kind::Tuple(tuple) => {
            let offsets = expressions::tuple_offsets(&tuple.tuple)?;
            // a constructor packs an array as a tuple: it looks like the array it was
            let packed = ty.base.is_none()
                && tuple.notes.iter().all(Option::is_none)
                && tuple.tuple.iter().all(|t| *t == tuple.tuple[0])
                && !matches!(kind_of(&tuple.tuple[0])?, Kind::Tuple(_) | Kind::Array { .. });
            let (first, between, last) = if packed {
                (" ".into(), ", ".into(), " ".into())
            } else {
                (line(inside), format!(",{}", line(inside)), line(indent))
            };

            let mut before = open + &first;
            for (i, (member, offset)) in tuple.tuple.iter().zip(offsets).enumerate() {
                let note = tuple.notes.get(i).and_then(Option::as_ref);
                if let Some(id) = note.and_then(|n: &Note| n.get("id")) {
                    before.push_str(&format!("{id}: "));
                }
                text(&before, out);
                value(member, at + offset, inside, out)?;
                before = between.clone();
            }
            text(&format!("{last}}}"), out);
        }
    }
    Ok(())
}
