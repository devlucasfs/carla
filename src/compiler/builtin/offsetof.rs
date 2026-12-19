use super::{members, member, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@offsetof(T, i)`: byte offset of member `i`, as an `int`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(2, "@offsetof(T, index)")?;
    let ty = args.type_or_value(0, syms)?;
    let i = args.index(1)?;
    member(&ty, i)?;

    let offsets = expressions::tuple_offsets(members(&ty)?)?;
    expressions::int_value(offsets[i], syms)
}
