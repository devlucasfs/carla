use super::{dispatch, member_by_note, pointee, Args, Overload, Pattern};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

const OVERLOADS: &[Overload] = &[
    Overload {
        usage: "@field(pointer, \"key\", \"value\")",
        params: &[Pattern::Pointer, Pattern::Literal, Pattern::Literal],
        run: by_note,
    },
    Overload {
        usage: "@field(pointer, index)",
        params: &[Pattern::Pointer, Pattern::Index],
        run: by_index,
    },
];

/// `@field(ptr, "key", "value")`: the member of the tuple `ptr` points to whose note has
/// `key:"value"`. `@field(ptr, i)`: its member `i`. It is the field itself (`ptr -> i .*`), not
/// a copy, so it can be assigned.
///
/// ```carla
/// using Person = |string `id:"name"`, byte `id:"age"`|;
/// byte age = fn(Person* self) { @field(self, "id", "age") }
/// ```
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    dispatch(OVERLOADS, args, syms)
}

fn by_note(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    let ptr = args.value(0, syms)?;
    let i = member_by_note(&pointee(&ptr.ty())?, &args.str(1)?, &args.str(2)?)?;
    expressions::field_value(ptr, i, syms)
}

fn by_index(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    let ptr = args.value(0, syms)?;
    pointee(&ptr.ty())?;
    expressions::field_value(ptr, args.index(1)?, syms)
}
