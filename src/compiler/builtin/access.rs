//! `@setfield` and `@getfield`: a member found by the value of its note, which can be a text that
//! only exists at run time (a flag, a column, a key of a file). They need `@import("reflect")`.
//!
//! The members that have the type of the value become a table in the program, `offset;size;name`
//! for each one, and a function of the library looks the name up in it.

use super::{member_by_note, members, pointee, Args};
use crate::compiler::{
    patterns::{
        expressions::{self, Expr},
        types::CarlaType,
    },
    symbols::Symbols,
};

/// `@setfield(ptr, "key", name, value)`: assigns the member whose note has `key:"name"`.
/// Gives `false`, without touching anything, when no member of the type of `value` has that name.
///
/// ```carla
/// @setfield(&p, "id", "age", 30);              -- checked at compile time
/// let ok := @setfield(&p, "id", name, 30);     -- `name` is a `c_strz`
/// ```
pub fn set(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(4, "@setfield(pointer, \"key\", name, value)")?;
    let value = args.value(3, syms)?;
    let field = Field::find(args, syms)?;

    let (value, ty) = match &field.exact {
        Some(ty) => {
            let value = match expressions::adapt_value(value, ty)? {
                Expr::Nil => expressions::cast_value(Expr::Nil, ty, syms)?,
                value => value,
            };
            (value, ty.clone())
        }
        None => {
            let ty = value.ty();
            (value, ty)
        }
    };

    same(&value.ty(), &ty)?;
    let address = expressions::address_value(value)?;
    field.call("reflect_set", &ty, address, syms)
}

/// `@getfield(ptr, "key", name, out)`: copies the member to where `out` points to. Gives `false`
/// when no member of the type of `out.*` has that name.
pub fn get(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(4, "@getfield(pointer, \"key\", name, out)")?;
    let out = args.value(3, syms)?;
    let field = Field::find(args, syms)?;

    let mut ty = out.ty();
    if ty.levels == 0 || (ty.levels == 1 && ty.base.is_none() && ty.tuple.is_empty()) {
        return Err(format!(
            "the last argument has to be a pointer to where the member goes, found `{}`",
            ty.to_string()
        ));
    }
    ty.levels -= 1;

    if let Some(member) = &field.exact {
        same(&ty, member)?;
    }
    field.call("reflect_get", &ty, out, syms)
}

/// `as_tuple`: a constructor packs an array as a tuple, with the same layout.
fn is_same(a: &CarlaType, b: &CarlaType) -> bool {
    a == b || a.as_tuple() == b.as_tuple()
}

fn same(got: &CarlaType, want: &CarlaType) -> Result<(), String> {
    if is_same(got, want) {
        return Ok(());
    }
    Err(format!(
        "the member is a `{}`, found a `{}` (no implicit conversion; use `as`)",
        want.to_string(),
        got.to_string()
    ))
}

struct Field {
    ptr: Expr,
    tuple: CarlaType,
    key: String,
    name: Expr,
    /// The type of the member, when the name is a literal.
    exact: Option<CarlaType>,
}

impl Field {
    fn find(args: &Args, syms: &mut Symbols) -> Result<Self, String> {
        let ptr = args.value(0, syms)?;
        let tuple = pointee(&ptr.ty())?;
        let key = args.str(1)?;

        let name = args.value(2, syms)?;
        let exact = match args.str(2) {
            Ok(text) => {
                let i = member_by_note(&tuple, &key, &text)?;
                Some(members(&tuple)?[i].clone())
            }
            Err(_) => None,
        };
        if !matches!(super::kind_of(&name.ty()), Ok(super::Kind::CStr)) {
            return Err(format!(
                "the name has to be a `c_strz`, found `{}`",
                name.ty().to_string()
            ));
        }

        Ok(Self { ptr, tuple, key, name, exact })
    }

    fn call(self, name: &str, ty: &CarlaType, value: Expr, syms: &Symbols) -> Result<Expr, String> {
        let items = members(&self.tuple)?;
        let offsets = expressions::tuple_offsets(items)?;
        let notes = self.tuple.tuple_notes().unwrap_or(&[]);

        let mut table = String::new();
        let mut seen: Vec<&str> = vec![];
        for (i, note) in notes.iter().enumerate() {
            let Some(id) = note.as_ref().and_then(|n| n.get(&self.key)) else {
                continue;
            };
            if seen.contains(&id) {
                return Err(format!(
                    "two members of `{}` have the note `{}:\"{id}\"`",
                    self.tuple.to_string(),
                    self.key
                ));
            }
            seen.push(id);
            if id.contains('\0') {
                return Err(format!("the note of member {i} has a NUL in it"));
            }
            if is_same(&items[i], ty) {
                table.push_str(&format!("{};{};{id}", offsets[i], id.len()));
            }
        }

        if table.is_empty() {
            return Err(format!(
                "no member of `{}` with a `{}` note is a `{}`",
                self.tuple.to_string(),
                self.key,
                ty.to_string()
            ));
        }

        let (size, _) = expressions::type_layout(ty)?;
        let args = vec![
            expressions::generic_ptr_value(self.ptr, syms)?,
            self.name,
            expressions::bytes_value(&table, syms)?,
            expressions::generic_ptr_value(value, syms)?,
            expressions::ulong_value(size, syms)?,
        ];
        expressions::extension_call("generic_ptr", name, args, syms)
            .ok_or_else(|| "the library isn't in scope, use `@import(\"reflect\")`".to_string())
    }
}
