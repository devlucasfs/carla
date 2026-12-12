use crate::compiler::patterns::{
    assign::Assign, conditional::Conditional, declaration::Variable, expressions::{Compiled, Expr}, r#extern::Extern, for_loop::ForLoop, incdec::IncDec, lambda::Lambda, types::CarlaType, unfold::Unfold, while_loop::WhileLoop,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Export,
    Assign(Assign),
    InternalType(CarlaType),
    Declaration(Variable),
    Expression(Compiled, bool),
    Extension(CarlaType, Vec<Node>),
    /// `namespace a { .. }`: the full path (`["a", "b"]` for `a.b`) and the body's nodes.
    Namespace(Vec<String>, Vec<Node>),
    STMTDefer(Compiled),
    STMTReturn(Compiled),
    STMTReturnTuple(Vec<Compiled>),
    Syscall(Expr, i128),
    Function(Lambda),
    Declare(Extern),
    Unfoldable(Unfold),
    Conditional(Conditional),
    While(WhileLoop),
    For(ForLoop),
    IncDec(IncDec),
    Break,
    Continue,
    Nop,
}
