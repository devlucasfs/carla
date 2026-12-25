use super::Args;
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@typename(T)` / `@typename(v)`: the name of the type as a `c_strz`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@typename(T)")?;
    let ty = args.type_or_value(0, syms)?;
    if ty.is_opaque() {
        return Err(format!("only who calls the function knows what `{}` is", ty.to_string()));
    }
    expressions::cstr_value(ty.to_string(), syms)
}
