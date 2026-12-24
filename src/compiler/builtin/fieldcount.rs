use super::{members, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@fieldcount(T)` / `@fieldcount(v)`: how many members the tuple has.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@fieldcount(T)")?;
    let ty = args.type_or_value(0, syms)?;
    expressions::int_value(members(&ty)?.len() as i128, syms)
}
