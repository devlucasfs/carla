use super::Args;
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@sizeof(T)` / `@sizeof(v)`: size in bytes, as an `int`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@sizeof(T)")?;
    let ty = args.type_or_value(0, syms)?;
    let (size, _) = expressions::type_layout(&ty)?;
    expressions::int_value(size, syms)
}
