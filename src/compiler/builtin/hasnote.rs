use super::{member_note, Args};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@hasnote(T, i, "key")`: `true` when the note of member `i` has `key`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(3, "@hasnote(T, index, \"key\")")?;
    let ty = args.type_or_value(0, syms)?;
    let i = args.index(1)?;
    let key = args.str(2)?;

    let has = member_note(&ty, i)?.is_some_and(|n| n.get(&key).is_some());
    expressions::bool_value(has, syms)
}
