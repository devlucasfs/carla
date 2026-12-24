use super::{members, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@hasfield(T, "key", "value")`: `true` when a member of `T` has the note `key:"value"`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(3, "@hasfield(T, \"key\", \"value\")")?;
    let ty = args.type_or_value(0, syms)?;
    members(&ty)?;
    let has = ty.member_by_note(&args.str(1)?, &args.str(2)?).is_some();
    expressions::bool_value(has, syms)
}
