use super::{kind_of, Args, Kind};
use crate::compiler::{
    patterns::expressions::{self, Expr},
    symbols::Symbols,
};

/// `@kind(T)` / `@kind(v)`: the kind of the type, whatever its name is, as a `c_strz`:
/// `int`, `uint`, `float`, `bool`, `string`, `c_strz`, `tuple`, `array`, `pointer` or `void`.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@kind(T)")?;
    let ty = args.type_or_value(0, syms)?;

    let name = match kind_of(&ty)? {
        Kind::Int { signed: true, .. } => "int",
        Kind::Int { signed: false, .. } => "uint",
        Kind::Float { .. } => "float",
        Kind::Bool => "bool",
        Kind::Str => "string",
        Kind::CStr => "c_strz",
        Kind::Tuple(_) => "tuple",
        Kind::Array { .. } => "array",
        Kind::Pointer => "pointer",
        Kind::Void => "void",
    };
    expressions::cstr_value(name, syms)
}
