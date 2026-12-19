use super::{member_by_note, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@fieldindex(T, "key", "value")`: index of the member whose note has `key:"value"`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(3, "@fieldindex(T, \"key\", \"value\")")?;
    let ty = args.type_or_value(0, syms)?;
    let i = member_by_note(&ty, &args.str(1)?, &args.str(2)?)?;
    expressions::int_value(i as i128, syms)
}
