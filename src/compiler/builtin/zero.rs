use super::{kind_of, Args, Kind};
use crate::compiler::{
    patterns::{
        expressions::{self, Expr},
        types::CarlaType,
    },
    symbols::Symbols,
};

/// `@zero(T)`: a `T` with everything at zero: numbers, `false`, null pointers, empty strings.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@zero(T)")?;
    let ty = args.type_or_value(0, syms)?;
    zero(&ty, syms)
}

pub fn zero(ty: &CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let items = match kind_of(ty)? {
        Kind::Bool => return Ok(Expr::Boolean(false, ty.clone())),
        Kind::Int { .. } | Kind::Float { .. } => {
            return expressions::adapt_value(expressions::int_value(0, syms)?, ty);
        }
        Kind::Pointer | Kind::CStr => return expressions::cast_value(Expr::Nil, ty, syms),
        Kind::Void => return Err("`void` has no value".into()),
        Kind::Array { len, .. } if len < 0 => {
            return Err(format!("`{}` has no fixed size", ty.to_string()));
        }
        Kind::Array { len, elem } => {
            let elem = zero(&elem, syms)?;
            vec![elem; len as usize]
        }
        Kind::Tuple(tuple) => zeros(&tuple.tuple, syms)?,
        Kind::Str => zeros(super::members(ty)?, syms)?,
    };
    // like a constructor: an array is packed as a tuple
    Ok(Expr::Pack(items, ty.as_tuple()))
}

fn zeros(items: &[CarlaType], syms: &Symbols) -> Result<Vec<Expr>, String> {
    if let Some(array) = items.iter().find(|t| matches!(kind_of(t), Ok(Kind::Array { .. }))) {
        return Err(format!(
            "a tuple with an array inside (`{}`) can't be built yet; fill one through a pointer",
            array.to_string()
        ));
    }
    items.iter().map(|t| zero(t, syms)).collect()
}
