use super::{member_note, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@note(T, i, "key")`: the value of `key` in the note of member `i`, as a `c_strz`.
/// It is a compile error when the member has no such key (check with `@hasnote`).
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(3, "@note(T, index, \"key\")")?;
    let ty = args.type_or_value(0, syms)?;
    let i = args.index(1)?;
    let key = args.str(2)?;

    let value = member_note(&ty, i)?
        .and_then(|n| n.get(&key))
        .ok_or_else(|| {
            format!("member {i} of `{}` has no note key `{key}`", ty.to_string())
        })?
        .to_string();

    expressions::cstr_value(value, syms)
}
