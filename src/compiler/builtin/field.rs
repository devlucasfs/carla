use super::{member_by_note, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@field(ptr, "key", "value")`: the member of the tuple `ptr` points to whose note has
/// `key:"value"`. It is the field itself (`ptr -> i .*`), not a copy.
///
/// ```carla
/// using Person = |string `id:"name"`, byte `id:"age"`|;
/// byte age = fn(Person* self) { @field(self, "id", "age") }
/// ```
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(3, "@field(pointer, \"key\", \"value\")")?;
    let ptr = args.value(0, syms)?;
    let pty = ptr.ty();

    if pty.levels != 1 {
        return Err(format!(
            "the first argument has to be a pointer to a tuple, found `{}` (use `&value`)",
            pty.to_string()
        ));
    }

    let mut pointee = pty.clone();
    pointee.levels = 0;

    let i = member_by_note(&pointee, &args.str(1)?, &args.str(2)?)?;
    expressions::field_value(ptr, i, syms)
}
