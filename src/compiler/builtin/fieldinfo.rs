use super::{member, member_note, members, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@fieldinfo(T, i)`: `|c_strz type, int offset, int size, c_strz note|`.
/// `note` is the raw note of the member (`id:"age" json:"x"`), or `""` without one.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(2, "@fieldinfo(T, index)")?;
    let ty = args.type_or_value(0, syms)?;
    let i = args.index(1)?;

    let field = member(&ty, i)?.clone();
    let offset = expressions::tuple_offsets(members(&ty)?)?[i];
    let (size, _) = expressions::type_layout(&field)?;
    let note = member_note(&ty, i)?.map_or(String::new(), |n| n.raw.clone());

    Ok(expressions::tuple_value(vec![
        expressions::cstr_value(field.to_string(), syms)?,
        expressions::int_value(offset, syms)?,
        expressions::int_value(size, syms)?,
        expressions::cstr_value(note, syms)?,
    ]))
}
