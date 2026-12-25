use crate::compiler::{
    patterns::{
        assign::Assign, conditional::Conditional, declaration::Variable, expressions::{Compiled, Expr}, r#extern::Extern, for_loop::ForLoop, incdec::IncDec, lambda::Lambda, switch::SwitchStmt, types::CarlaType, unfold::Unfold, while_loop::{RepeatLoop, WhileLoop},
    },
    probe::Loc,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Export,
    Assign(Assign),
    InternalType(CarlaType),
    Declaration(Variable),
    BlockDecl(Variable, Vec<Node>),
    Expression(Compiled, bool),
    Extension(CarlaType, Vec<Node>),
    /// `namespace a { .. }`: the full path (`["a", "b"]` for `a.b`) and the body's nodes.
    Namespace(Vec<String>, Vec<Node>),
    STMTDefer(Compiled),
    STMTReturn(Compiled),
    STMTReturnTuple(Vec<Compiled>),
    /// `return;`, or `_` as the last thing of a block (`true`): leaves a `void` function.
    STMTReturnVoid(bool),
    Syscall(Expr, i128),
    Function(Lambda),
    Declare(Extern),
    Unfoldable(Unfold),
    Conditional(Conditional),
    While(WhileLoop),
    Repeat(RepeatLoop),
    Switch(SwitchStmt),
    For(ForLoop),
    /// `volatile! { ... }`
    Volatile(Vec<Node>),
    IncDec(IncDec),
    /// Where each one of the next nodes is. Only for the language server (see `probe`).
    Lines(Vec<Loc>),
    Break,
    Continue,
    Nop,
}
