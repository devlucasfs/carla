use super::{member, Args};
use crate::compiler::{patterns::types::CarlaType, symbols::Symbols};

/// `@fieldtype(T, i)`: the type of member `i`, usable wherever a type goes.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<CarlaType, String> {
    args.expect(2, "@fieldtype(T, index)")?;
    let ty = args.type_or_value(0, syms)?;
    member(&ty, args.index(1)?).cloned()
}
