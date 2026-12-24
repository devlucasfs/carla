use super::Args;
use crate::compiler::{
    patterns::types::{Base, CarlaType},
    symbols::{Symbol::TypeAlias, Symbols},
};

/// `@elemtype(T)`: what a pointer points to, or the type of the elements of an array.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<CarlaType, String> {
    args.expect(1, "@elemtype(T)")?;
    let ty = args.type_or_value(0, syms)?;
    elem(&ty).ok_or_else(|| {
        format!("`{}` is neither an array nor a typed pointer", ty.to_string())
    })
}

fn elem(ty: &CarlaType) -> Option<CarlaType> {
    let mut out = ty.clone();

    if ty.levels > 0 {
        out.levels -= 1;
        let untyped = out.levels == 0 && out.base.is_none() && out.tuple.is_empty();
        return (!untyped).then_some(out);
    }
    if !ty.dim.is_empty() {
        out.dim.remove(0);
        return Some(out);
    }
    match &ty.base {
        Some(Base { symbol: TypeAlias(inner), .. }) => elem(inner),
        _ => None,
    }
}
