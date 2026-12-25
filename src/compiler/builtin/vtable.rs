use super::Args;
use crate::compiler::{
    patterns::{
        concept_fn,
        expressions::Expr,
    },
    symbols::Symbols,
};

/// `@vtable(T)`, inside of a function where `T` has a concept: the address of its hidden table, as a
/// `generic_ptr`. It's for who calls `::f<T>` by its address, and lasts as long as the call of the
/// function that has it.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@vtable(T)")?;
    let ty = args.ty(0, syms)?;
    if !ty.is_opaque() {
        return Err(format!("`{}` isn't the type parameter of a function", ty.to_string()));
    }
    concept_fn::table_of(&ty, syms)
}
