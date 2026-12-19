use super::Args;
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@typeinfo(T)` / `@typeinfo(v)`:
/// `|c_strz name, int size, int align, int fields|` (`fields` is 0 for a non-tuple).
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@typeinfo(T)")?;
    let ty = args.type_or_value(0, syms)?;
    let (size, align) = expressions::type_layout(&ty)?;
    let fields = ty.tuple_items().map_or(0, <[_]>::len);

    Ok(expressions::tuple_value(vec![
        expressions::cstr_value(ty.to_string(), syms)?,
        expressions::int_value(size, syms)?,
        expressions::int_value(align, syms)?,
        expressions::int_value(fields as i128, syms)?,
    ]))
}
