use super::Args;
use crate::compiler::{patterns::types::CarlaType, symbols::Symbols};

/// `@typeof(v)`: the type of the value `v`, usable wherever a type goes:
/// `@typeof(p) copy = p;`, `sizeof(@typeof(p))`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<CarlaType, String> {
    args.expect(1, "@typeof(value)")?;
    Ok(args.value(0, syms)?.ty())
}
