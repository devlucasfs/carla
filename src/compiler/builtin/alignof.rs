use super::Args;
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@alignof(T)` / `@alignof(v)`: alignment in bytes, as an `int`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@alignof(T)")?;
    let ty = args.type_or_value(0, syms)?;
    let (_, align) = expressions::type_layout(&ty)?;
    expressions::int_value(align, syms)
}
