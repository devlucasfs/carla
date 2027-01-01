use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::{
    compiler::{
        abi,
        builtin::pretty,
        iterator::ContextIterator,
        nesting::Context::{self, Block, Common},
        node::Node::{self, Expression, STMTReturnTuple},
        panic,
        patterns::{
            bits::{self, Bits},
            concept_fn,
            conditional::{self, Conditional},
            lambda::Arg,
            namespace,
            reg::{self, Loc, Slice},
            types::{self, Base, CarlaType, Variadic, ANY_DIM},
        },
        scanner::{
            self,
            BinOP as Cmp,
            BitOp::{AND, LSH, OR, RSH, XOR},
            Keywords::{As, Asm as AsmKw, Atomic, Fn as FnKw, If, NoPanic, Panic, Reg, RegOk, Syscall, Thread},
            MathOp::{self, Minus},
            PBB::{Brace, Bracket, Paren},
            Token,
            TokenKind::{
                self, And, Arrow, Bang, BinaryOperator, BitOperator, Bool, Comma, DoubleColon, Dot,
                Float, Hexa, Identifier, Integer, Keyword, MathOperator, Nil, Octal, Or, Semi,
                String as Str,
            },
        },
        symbols::{
            Overload, Signature,
            Symbol::{self, BType, Const, ExternFunction, TypeAlias, UnfoldFunction, Variable},
            Symbols, variable_name, written_name,
        },
        wide::{self, Big},
    },
    morgana::{self, MorganaType},
    utils::compiler_outputs::CompilerOutputs,
};

const DEFAULT_INT: &str = "int";
const DEFAULT_FLOAT: &str = "float64";
const DEFAULT_BOOL: &str = "bool";
const DEFAULT_CSTRZ: &str = "c_strz";
const DEFAULT_SYSCALL_RET: &str = "int";
const DEFAULT_FN_REF: &str = "fn_ref";
const DEFAULT_VOID: &str = "void";
const DEFAULT_COUNT: &str = "ulong";
const DEFAULT_STRING: &str = "string";
const DEFAULT_TO_STRING: &str = "to_string";

const BARE_SLICE: &str = "a bit slice `reg[KIND, target, .., lo..hi]` isn't a value: set it with `=` or read it with `.*` (a whole SIMD lane, without a range, is a value and needs neither)";
mod bp {
    pub const LOG_OR: (u8, u8) = (1, 2);
    pub const LOG_AND: (u8, u8) = (3, 4);
    pub const COMPARE: (u8, u8) = (5, 6);
    pub const BIT_OR: (u8, u8) = (7, 8);
    pub const BIT_XOR: (u8, u8) = (9, 10);
    pub const BIT_AND: (u8, u8) = (11, 12);
    pub const SHIFT: (u8, u8) = (13, 14);
    pub const ADDITIVE: (u8, u8) = (15, 16);
    pub const MULTIPLICATIVE: (u8, u8) = (17, 18);
    pub const CAST: u8 = 19;
    pub const PREFIX: u8 = 21;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitNot,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LogAnd,
    LogOr,
}

impl BinOp {
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }

    pub fn is_logical(self) -> bool {
        matches!(self, Self::LogAnd | Self::LogOr)
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitNot => "~",
            Self::BitXor => "^",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::LogAnd => "&&",
            Self::LogOr => "||",
        }
    }

    fn from_token(kind: &TokenKind) -> Option<(Self, u8, u8)> {
        let (op, (left, right)) = match kind {
            BitOperator(AND) => (Self::BitAnd, bp::BIT_AND),
            BitOperator(OR) => (Self::BitOr, bp::BIT_OR),
            BitOperator(XOR) => (Self::BitXor, bp::BIT_XOR),
            BitOperator(LSH) => (Self::Shl, bp::SHIFT),
            BitOperator(RSH) => (Self::Shr, bp::SHIFT),
            MathOperator(MathOp::Plus) => (Self::Add, bp::ADDITIVE),
            MathOperator(MathOp::Minus) => (Self::Sub, bp::ADDITIVE),
            MathOperator(MathOp::Star) => (Self::Mul, bp::MULTIPLICATIVE),
            MathOperator(MathOp::Slash) => (Self::Div, bp::MULTIPLICATIVE),
            MathOperator(MathOp::Mod) => (Self::Rem, bp::MULTIPLICATIVE),
            BinaryOperator(Cmp::Equals) => (Self::Eq, bp::COMPARE),
            BinaryOperator(Cmp::Different) => (Self::Ne, bp::COMPARE),
            BinaryOperator(Cmp::Less) => (Self::Lt, bp::COMPARE),
            BinaryOperator(Cmp::LessEqual) => (Self::Le, bp::COMPARE),
            BinaryOperator(Cmp::Greater) => (Self::Gt, bp::COMPARE),
            BinaryOperator(Cmp::GreaterEqual) => (Self::Ge, bp::COMPARE),
            And => (Self::LogAnd, bp::LOG_AND),
            Or => (Self::LogOr, bp::LOG_OR),
            _ => return None,
        };
        Some((op, left, right))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Integer(i128, CarlaType),
    /// An integer that doesn't fit in the one above.
    Big(Big, CarlaType),
    /// Already rounded to its type. The text is how it was written, for a wide float to read it
    /// again; what comes from a calculation doesn't have one.
    Float(f64, String, CarlaType),
    /// The bits of a float of more than 64 bits.
    WideFloat(Big, CarlaType),
    String(String, CarlaType),
    Boolean(bool, CarlaType),
    Nil,
    /// `.even`, until it is known of which `enum`.
    Name(String),
    /// What is in the hardware at this address, that is only known when it runs.
    Live(Box<Expr>, reg::Access, CarlaType),
    /// `place.field`
    Bits(Box<Bits>, CarlaType),
    Var(String, CarlaType),
    Pointer(String, CarlaType),
    Call(String, Vec<Expr>, CarlaType),
    /// `nopanic!(f(x))`: a call, and if it got to its end.
    NoPanic(Box<Expr>, CarlaType),
    CallIndirect(Box<Expr>, Vec<Expr>, CarlaType),
    Syscall(u64, Vec<Expr>, CarlaType),
    /// `atomic! op(...)` or `thread! op(...)`: the instruction of Morgana, the type in the memory (when it
    /// has one), the arguments and what it gives.
    Machine(String, Option<CarlaType>, Vec<Expr>, CarlaType),
    Asm(Box<Asm<Expr>>, CarlaType),
    Unary(UnOp, Box<Expr>, CarlaType),
    Binary(BinOp, Box<Expr>, Box<Expr>, CarlaType),
    Cast(Box<Expr>, CarlaType),
    Deref(Box<Expr>, CarlaType),
    Reg(Loc, CarlaType),
    RegSlice(Loc, Slice, CarlaType),
    RegSliceGet(Loc, Slice, CarlaType),
    TempRef(Box<Expr>, CarlaType),
    Pack(Vec<Expr>, CarlaType),
    Uninit(CarlaType),
    /// The address (of this type) of a new place in the stack. With a name, the size of the place is the
    /// one of the biggest type that this parameter of a function with concepts has (see `concept_fn`).
    Room(Option<String>, CarlaType),
    /// `if a : b else c`, or with blocks: it always has an `else`, and both branches have this type.
    If(Box<Conditional>, CarlaType),
}

/// Where what comes out of an `asm!` goes.
#[derive(Debug, Clone, PartialEq)]
pub enum AsmPlace {
    Var(String),
    /// The address, in `args`.
    At(usize),
    /// It's the value of the `asm!`.
    Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AsmPart {
    pub reg: String,
    pub ty: CarlaType,
    /// What goes in, in `args`.
    pub value: Option<usize>,
    pub place: Option<AsmPlace>,
}

/// `asm!("...", in(reg) x, out(rax) y, clobber(rdx))`, see `Parser::asm`.
#[derive(Debug, Clone, PartialEq)]
pub struct Asm<T> {
    pub text: String,
    pub parts: Vec<AsmPart>,
    pub clobbers: Vec<String>,
    pub args: Vec<T>,
}

impl Expr {
    pub fn ty(&self) -> CarlaType {
        match self {
            Expr::Nil => CarlaType::untyped_ptr(),
            Expr::Name(name) => CarlaType {
                base: Some(Base { id: format!(".{name}"), symbol: Const(Box::new(Expr::Nil), Default::default(), false) }),
                ..Default::default()
            },
            Expr::Integer(_, t)
            | Expr::Big(_, t)
            | Expr::Float(_, _, t)
            | Expr::WideFloat(_, t)
            | Expr::String(_, t)
            | Expr::Boolean(_, t)
            | Expr::Var(_, t)
            | Expr::Pointer(_, t)
            | Expr::Call(_, _, t)
            | Expr::NoPanic(_, t)
            | Expr::CallIndirect(_, _, t)
            | Expr::Syscall(_, _, t)
            | Expr::Machine(_, _, _, t)
            | Expr::Asm(_, t)
            | Expr::Bits(_, t)
            | Expr::Live(_, _, t)
            | Expr::Unary(_, _, t)
            | Expr::Binary(_, _, _, t)
            | Expr::Cast(_, t)
            | Expr::Deref(_, t)
            | Expr::Reg(_, t)
            | Expr::RegSlice(_, _, t)
            | Expr::RegSliceGet(_, _, t)
            | Expr::TempRef(_, t)
            | Expr::Pack(_, t)
            | Expr::Room(_, t)
            | Expr::If(_, t)
            | Expr::Uninit(t) => t.clone(),
        }
    }

    pub fn is_const(&self) -> bool {
        matches!(
            self,
            Expr::Integer(..)
                | Expr::Big(..)
                | Expr::Float(..)
                | Expr::WideFloat(..)
                | Expr::String(..)
                | Expr::Boolean(..)
                | Expr::Nil
                | Expr::Name(..)
        )
    }

    /// A constant, or an `if` that only chooses between them: it can still take another type.
    pub fn is_literal(&self) -> bool {
        match self {
            Expr::If(c, _) => c.is_literal(),
            _ => self.is_const(),
        }
    }

    /// Is it so for any part of it? Of the blocks of an `if`, only their value is looked at.
    pub fn any(&self, is: &dyn Fn(&Expr) -> bool) -> bool {
        let all = |list: &[Expr]| list.iter().any(|e| e.any(is));
        is(self)
            || match self {
                Expr::Call(_, args, _)
                | Expr::Syscall(_, args, _)
                | Expr::Machine(_, _, args, _)
                | Expr::Pack(args, _) => all(args),
                Expr::Asm(a, _) => all(&a.args),
                Expr::Bits(b, _) => b.read.any(is),
                Expr::Live(ptr, ..) => ptr.any(is),
                Expr::CallIndirect(callee, args, _) => callee.any(is) || all(args),
                Expr::Unary(_, x, _) | Expr::Cast(x, _) | Expr::Deref(x, _) | Expr::TempRef(x, _) | Expr::NoPanic(x, _) => x.any(is),
                Expr::Binary(_, l, r, _) => l.any(is) || r.any(is),
                Expr::If(c, _) => c.cond.expr().any(is) || c.values().into_iter().any(|v| v.any(is)),
                _ => false,
            }
    }

    /// Does an `if` run in any part of it?
    pub fn has_if(&self) -> bool {
        self.any(&|e| matches!(e, Expr::If(..)))
    }

    /// Does it read or point to one of these variables?
    pub fn mentions(&self, names: &[String]) -> bool {
        self.any(&|e| matches!(e, Expr::Var(name, _) | Expr::Pointer(name, _) if names.contains(name)))
    }

    /// The function whose value is lost if nothing uses this one, and the type of that value.
    fn ignored_call(&self) -> Option<(String, CarlaType)> {
        match self {
            Expr::Call(name, _, ty) if !is_void(ty) => {
                let name = abi::display_name(name);
                // the symbol of a method doesn't say where the type ends
                let known = !name.starts_with(abi::PREFIX);
                Some((if known { format!("`{name}`") } else { "this call".into() }, ty.clone()))
            }
            Expr::CallIndirect(_, _, ty) if !is_void(ty) => Some(("this call".into(), ty.clone())),
            Expr::Unary(_, x, _) | Expr::Cast(x, _) | Expr::Deref(x, _) => x.ignored_call(),
            Expr::Binary(_, l, r, _) => l.ignored_call().or_else(|| r.ignored_call()),
            Expr::If(c, _) => c.values().into_iter().find_map(Expr::ignored_call),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Compiled {
    Const(Expr),
    Lazy(ExprIterator),
}

impl Compiled {
    pub fn expr(&self) -> &Expr {
        match self {
            Compiled::Const(e) => e,
            Compiled::Lazy(it) => it.source(),
        }
    }

    /// The variable that it is, if it is only that.
    pub fn variable(&self) -> Option<&str> {
        let mut expr = self.expr();
        while let Expr::Cast(inner, _) = expr {
            expr = inner;
        }
        match expr {
            Expr::Var(name, _) => Some(name),
            _ => None,
        }
    }

    pub fn from_expr(expr: Expr) -> Self {
        if expr.is_const() {
            Compiled::Const(expr)
        } else {
            Compiled::Lazy(ExprIterator::new(expr))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExprId(pub [u64; 4]);

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl ExprId {
    fn fresh() -> Self {
        ExprId([NEXT_ID.fetch_add(1, Ordering::Relaxed), 0, 0, 0])
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Const(Expr),
    Var(String),
    Temp(ExprId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepOp {
    AddrOf(String),
    Unary(UnOp, Operand),
    Binary(BinOp, Operand, Operand),
    Call(String, Vec<Operand>),
    /// A call whose panics stop here. The name of the variable that says if there was none.
    Guarded(String, Vec<Operand>, String),
    Named(String),
    CallIndirect(Operand, Vec<Operand>),
    Syscall(u64, Vec<Operand>),
    Machine(String, Option<CarlaType>, Vec<Operand>),
    Asm(Box<Asm<Operand>>),
    LiveRead(Operand, reg::Access),
    Cast(Operand, CarlaType),
    Deref(Operand),
    AddrOfTemp(Operand),
    RegRead(Loc),
    RegSliceRead(Loc, Slice),
    Logical(BinOp, Operand, Vec<Step>, Operand),
    Pack(Vec<Operand>),
    Alloc,
    Room(Option<String>),
    If(Box<Conditional>),
    /// The value that a variable has now: Morgana only reads it where it's used.
    Keep(Operand),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub id: ExprId,
    pub ty: CarlaType,
    pub op: StepOp,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExprIterator {
    source: Expr,
    steps: Vec<Step>,
    pos: usize,
    result: Operand,
}

impl ExprIterator {
    pub fn new(expr: Expr) -> Self {
        let mut steps = vec![];
        let result = lower(&expr, &mut steps);
        Self {
            source: expr,
            steps,
            pos: 0,
            result,
        }
    }

    pub fn source(&self) -> &Expr {
        &self.source
    }

    pub fn result(&self) -> &Operand {
        &self.result
    }
}

impl Iterator for ExprIterator {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        let step = self.steps.get(self.pos)?.clone();
        self.pos += 1;
        Some(step)
    }
}

fn slice_value_bits(l: &Loc, s: &Slice) -> u32 {
    if let Some(lane) = &l.lane {
        lane.ty.bits
    } else if l.bits <= 128 {
        l.bits
    } else {
        s.width.next_power_of_two().max(8)
    }
}

fn emit(out: &mut Vec<Step>, ty: &CarlaType, op: StepOp) -> Operand {
    let id = ExprId::fresh();
    out.push(Step {
        id,
        ty: ty.clone(),
        op,
    });
    Operand::Temp(id)
}

fn lower_all(exprs: &[Expr], out: &mut Vec<Step>) -> Vec<Operand> {
    (0..exprs.len()).map(|i| lower_before(&exprs[i], &exprs[i + 1..], out)).collect()
}

/// A variable is only read when it's used, and the block of an `if` that comes after it can change it:
/// then its value is kept.
fn lower_before(e: &Expr, after: &[Expr], out: &mut Vec<Step>) -> Operand {
    let value = lower(e, out);
    match e {
        Expr::Var(_, t) if after.iter().any(Expr::has_if) => emit(out, t, StepOp::Keep(value)),
        _ => value,
    }
}

fn lower(e: &Expr, out: &mut Vec<Step>) -> Operand {
    match e {
        Expr::Var(n, _) => Operand::Var(n.clone()),
        Expr::Pointer(n, t) => emit(out, t, StepOp::AddrOf(n.clone())),
        Expr::Unary(op, x, t) => {
            let a = lower(x, out);
            emit(out, t, StepOp::Unary(*op, a))
        }
        Expr::Binary(op, l, r, t) if op.is_logical() => {
            let a = lower(l, out);
            let mut rhs_steps = vec![];
            let b = lower(r, &mut rhs_steps);
            emit(out, t, StepOp::Logical(*op, a, rhs_steps, b))
        }
        Expr::Binary(op, l, r, t) => {
            let a = lower_before(l, std::slice::from_ref(&**r), out);
            let b = lower(r, out);
            emit(out, t, StepOp::Binary(*op, a, b))
        }
        Expr::Call(n, args, t) => {
            let a = lower_all(args, out);
            emit(out, t, StepOp::Call(n.clone(), a))
        }
        Expr::NoPanic(call, t) => {
            let Expr::Call(name, args, ret) = &**call else { unreachable!() };
            let a = lower_all(args, out);
            let ok = format!("ok{}", crate::utils::uuid::name_hex());
            let value = emit(out, ret, StepOp::Guarded(name.clone(), a, ok.clone()));
            let Some([_, flag]) = t.tuple_items().filter(|_| !is_void(ret)) else {
                return emit(out, t, StepOp::Named(ok));
            };
            let went = emit(out, flag, StepOp::Named(ok));
            emit(out, t, StepOp::Pack(vec![value, went]))
        }
        Expr::CallIndirect(callee, args, t) => {
            let c = lower(callee, out);
            let a = lower_all(args, out);
            emit(out, t, StepOp::CallIndirect(c, a))
        }
        Expr::Syscall(n, args, t) => {
            let a = lower_all(args, out);
            emit(out, t, StepOp::Syscall(*n, a))
        }
        Expr::Machine(op, inside, args, t) => {
            let a = lower_all(args, out);
            emit(out, t, StepOp::Machine(op.clone(), inside.clone(), a))
        }
        Expr::Bits(b, _) => lower(&b.read, out),
        Expr::Live(ptr, access, t) => {
            let a = lower(ptr, out);
            emit(out, t, StepOp::LiveRead(a, *access))
        }
        Expr::Asm(a, t) => {
            let args = lower_all(&a.args, out);
            let same = Asm { text: a.text.clone(), parts: a.parts.clone(), clobbers: a.clobbers.clone(), args };
            emit(out, t, StepOp::Asm(Box::new(same)))
        }
        Expr::Cast(x, t) => {
            let a = lower(x, out);
            emit(out, t, StepOp::Cast(a, x.ty()))
        }
        // the value of an opaque type is its address
        Expr::Deref(x, t) if t.is_opaque() => {
            let a = lower(x, out);
            emit(out, t, StepOp::Cast(a, x.ty()))
        }
        Expr::Deref(x, t) => {
            let a = lower(x, out);
            emit(out, t, StepOp::Deref(a))
        }
        Expr::TempRef(x, t) => {
            let a = lower(x, out);
            emit(out, t, StepOp::AddrOfTemp(a))
        }
        Expr::Pack(items, t) => {
            let a = lower_all(items, out);
            emit(out, t, StepOp::Pack(a))
        }
        Expr::Reg(r, t) => emit(out, t, StepOp::RegRead(r.clone())),
        Expr::RegSliceGet(r, s, t) => emit(out, t, StepOp::RegSliceRead(r.clone(), *s)),
        Expr::RegSlice(..) => unreachable!("a bare reg slice is rejected by the parser"),
        Expr::Room(key, t) => emit(out, t, StepOp::Room(key.clone())),
        Expr::Uninit(t) => emit(out, t, StepOp::Alloc),
        Expr::If(c, t) => emit(out, t, StepOp::If(c.clone())),
        literal => Operand::Const(literal.clone()),
    }
}

fn morgana_of(ty: &CarlaType) -> Option<MorganaType> {
    let untyped = ty.levels == 0 && ty.tuple.is_empty() && ty.base.is_none();
    if !ty.dim.is_empty() || untyped {
        return None;
    }
    Some(ty.to_morgana())
}

fn is_int(m: &MorganaType) -> bool {
    matches!(m, MorganaType::Integer(_) | MorganaType::UInteger(_))
}

fn is_ptr(t: &CarlaType) -> bool {
    t.levels > 0
        || t.dim.is_empty() && match &t.base {
            Some(Base {
                symbol: BType(MorganaType::Ptr),
                ..
            }) => true,
            Some(Base {
                symbol: TypeAlias(ty),
                ..
            }) => is_ptr(ty.as_ref()),
            _ => false,
        }
}

fn is_untyped_ptr(t: &CarlaType) -> bool {
    t.levels > 0 && t.base.is_none() && t.tuple.is_empty()
}

fn is_fn_ref(t: &CarlaType) -> bool {
    t.to_string() == DEFAULT_FN_REF
}

pub fn is_void(t: &CarlaType) -> bool {
    !is_ptr(t) && matches!(morgana_of(t), Some(MorganaType::Void))
}

fn is_int_ty(t: &CarlaType) -> bool {
    !is_ptr(t) && morgana_of(t).map_or(false, |m| is_int(&m))
}

/// Bits of a float type.
fn float_size(t: &CarlaType) -> Option<i32> {
    match morgana_of(t) {
        Some(MorganaType::Float(bits)) if !is_ptr(t) => Some(bits),
        _ => None,
    }
}

fn is_float_ty(t: &CarlaType) -> bool {
    float_size(t).is_some()
}

/// A float that no processor operates: its operations are functions of the library `wide`.
pub fn is_wide_float(t: &CarlaType) -> bool {
    float_size(t).is_some_and(|bits| bits > 64)
}

/// Bits of an integer type of more than 64, and if it has a sign.
fn wide_int(t: &CarlaType) -> Option<(i32, bool)> {
    match morgana_of(t) {
        _ if is_ptr(t) => None,
        Some(MorganaType::Integer(bits)) if bits > 64 => Some((bits, true)),
        Some(MorganaType::UInteger(bits)) if bits > 64 => Some((bits, false)),
        _ => None,
    }
}

/// The value of an integer literal, of any size.
fn big_int(e: &Expr) -> Option<Big> {
    match e {
        Expr::Big(v, _) => Some(v.clone()),
        _ => literal_int(e).map(Big::from),
    }
}

/// The integer literal `v`, if it fits in `ty`.
fn int_expr(v: Big, ty: &CarlaType) -> Result<Expr, String> {
    let fits = match morgana_of(ty) {
        Some(MorganaType::Integer(0)) => v.fits(64, true),
        Some(MorganaType::UInteger(0)) => v.fits(64, false),
        Some(MorganaType::Integer(bits)) => v.fits(bits, true),
        Some(MorganaType::UInteger(bits)) => v.fits(bits, false),
        _ => false,
    };
    if !fits {
        return Err(format!(
            "the value {v} doesn't fit in `{}` (compile-time overflow)",
            ty.to_string()
        ));
    }
    Ok(match v.to_i128() {
        Some(small) => Expr::Integer(small, ty.clone()),
        None => Expr::Big(v, ty.clone()),
    })
}

/// The function of the library `wide` that does `name` with the type `ty`.
pub fn wide_symbol(ty: &CarlaType, name: &str) -> String {
    let base = CarlaType::from_basic(&format!("float{}", float_size(ty).unwrap_or_default()));
    abi::extension_symbol(&base, &format!("wide_{name}"))
}

fn wide_call(
    ty: &CarlaType,
    name: &str,
    args: Vec<Expr>,
    ret: CarlaType,
    syms: &Symbols,
) -> Result<Expr, String> {
    let symbol = wide_symbol(ty, name);
    if syms.lookup(&symbol).is_none() {
        return Err(format!("`{}` needs the library `wide`, which isn't installed", ty.to_string()));
    }
    Ok(Expr::Call(symbol, args, ret))
}

/// An operation with two values of the same wide float type. A comparison function gives one bit:
/// 1 less, 2 equal, 4 greater, 8 if one of them is a NaN.
fn wide_binary(op: BinOp, l: Expr, r: Expr, ty: CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let float = l.ty();
    let name = match op {
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::Mul => "mul",
        BinOp::Div => "div",
        BinOp::Rem => "rem",
        _ => "order",
    };
    if name != "order" {
        return wide_call(&float, name, vec![l, r], ty, syms);
    }

    let mask = match op {
        BinOp::Lt => 1,
        BinOp::Eq => 2,
        BinOp::Le => 3,
        BinOp::Gt => 4,
        BinOp::Ge => 6,
        _ => 13,
    };
    let int = builtin(syms, DEFAULT_INT)?;
    let order = wide_call(&float, name, vec![l, r], int.clone(), syms)?;
    let found = make_binary(BinOp::BitAnd, order, Expr::Integer(mask, int.clone()), syms)?;
    make_binary(BinOp::Ne, found, Expr::Integer(0, int), syms)
}

/// `x as to`, where one of the two types is a wide float.
///
/// The library converts from and to the integer of twice the size of the float (or the biggest one
/// there is, if the other integer is bigger), and from and to each one of the floats.
fn wide_cast(x: Expr, to: CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let from = x.ty();
    let int_of = |float: &CarlaType, int: &CarlaType, signed: bool| {
        let double = float_size(float).unwrap_or_default() * 2;
        let big = wide_int(int).is_some_and(|(bits, _)| bits > double);
        let bits = if big { 2048 } else { double };
        let ty = builtin(syms, &format!("{}{bits}", if signed { "int" } else { "uint" }))?;
        Ok::<_, String>((ty, if big { "_big" } else { "" }))
    };

    if is_int_ty(&from) {
        let signed = is_signed_int(&from);
        let (int, big) = int_of(&to, &from, signed)?;
        let name = format!("from_{}int{big}", if signed { "" } else { "u" });
        return wide_call(&to, &name, vec![make_cast(x, int, syms)?], to.clone(), syms);
    }
    if is_int_ty(&to) {
        let (int, big) = int_of(&from, &to, false)?;
        let value = wide_call(&from, &format!("to_int{big}"), vec![x], int, syms)?;
        return make_cast(value, to, syms);
    }

    let name = match (float_size(&from), float_size(&to)) {
        (Some(a), Some(b)) if a == b => return Ok(Expr::Cast(Box::new(x), to)),
        // a small one is exact in a float64
        (Some(bits), Some(_)) if bits < 64 => {
            let x = make_cast(x, builtin(syms, DEFAULT_FLOAT)?, syms)?;
            return wide_cast(x, to, syms);
        }
        (Some(64), Some(_)) => return wide_call(&to, "from_float64", vec![x], to.clone(), syms),
        (_, bits) => format!("to_float{}", bits.unwrap_or_default()),
    };
    wide_call(&from, &name, vec![x], to, syms)
}

/// The literal `v`, written as `text`, as a `ty`, which has `bits` bits.
fn float_literal(v: f64, text: &str, bits: i32, ty: &CarlaType) -> Result<Expr, String> {
    if bits > 64 {
        if text.is_empty() {
            return Ok(Expr::WideFloat(wide::from_f64(v, bits), ty.clone()));
        }
        return match wide::float_bits(text, bits) {
            Some(v) => Ok(Expr::WideFloat(v, ty.clone())),
            None => Err(format!(
                "the value {text} doesn't fit in `{}` (compile-time overflow)",
                ty.to_string()
            )),
        };
    }

    let rounded = morgana::float_round(v, bits);
    if rounded.is_infinite() && v.is_finite() {
        return Err(format!(
            "the value {v:?} doesn't fit in `{}` (compile-time overflow)",
            ty.to_string()
        ));
    }
    Ok(Expr::Float(rounded, text.to_string(), ty.clone()))
}

/// An integer literal used as a float. It has to be exact.
fn float_from_int(v: &Big, bits: i32, ty: &CarlaType) -> Result<Expr, String> {
    let value = int_as_float(v, bits, ty);
    if v.significant_bits() > wide::precision(bits) || value.is_err() {
        return Err(format!(
            "`{}` can't hold the integer {v} exactly (write it as a float, `{v}.0`, to round it)",
            ty.to_string()
        ));
    }
    value
}

/// The nearest float to an integer literal.
fn int_as_float(v: &Big, bits: i32, ty: &CarlaType) -> Result<Expr, String> {
    let text = v.to_string();
    let value = match v.to_i128() {
        Some(v) => v as f64,
        None => text.parse().unwrap_or(f64::INFINITY),
    };
    if value.is_infinite() && bits <= 64 {
        return Err(format!(
            "the value {text} doesn't fit in `{}` (compile-time overflow)",
            ty.to_string()
        ));
    }
    float_literal(value, &text, bits, ty)
}

fn is_signed_int(t: &CarlaType) -> bool {
    !is_ptr(t) && matches!(morgana_of(t), Some(MorganaType::Integer(_)))
}

/// An integer that can hold a pointer: the size of the target's `int` (its pointers: 32 bits on a
/// microcontroller), or 64 bits, which holds every pointer.
fn is_word(t: &CarlaType) -> bool {
    let word = crate::compiler::charsert::word_bits();
    !is_ptr(t)
        && match morgana_of(t) {
            Some(MorganaType::Integer(b)) | Some(MorganaType::UInteger(b)) => b == 0 || b == 64 || b == word,
            _ => false,
        }
}

fn check_fn_ref_target(id: &str, ret: &CarlaType) -> Result<(), String> {
    // who calls it says what it gives (`fn f() as float64`), and can forget it. What is bigger than a register goes to a
    // place that the caller makes, and there would be none
    if ret.tuple_items().is_none() && !ret.is_opaque() {
        return Ok(());
    }
    Err(format!(
        "can't take `::{id}`: it returns `{}`, that is bigger than a register. Give it the address of where to write it, \
         as in `void {id} = fn({0}* to)`",
        ret.to_string()
    ))
}

fn fits(v: i128, m: &MorganaType) -> bool {
    match m {
        MorganaType::Integer(b) if *b > 0 && *b < 128 => {
            let lim = 1i128 << (*b - 1);
            (-lim..lim).contains(&v)
        }
        MorganaType::UInteger(b) if *b > 0 && *b < 127 => v >= 0 && v < (1i128 << *b),
        MorganaType::UInteger(_) => v >= 0,
        _ => true,
    }
}

fn check_fits(v: i128, ty: &CarlaType) -> Result<(), String> {
    match morgana_of(ty) {
        Some(m) if !fits(v, &m) => Err(format!(
            "the value {v} doesn't fit in `{}` (compile-time overflow)",
            ty.to_string()
        )),
        _ => Ok(()),
    }
}

fn unsupported(op: impl std::fmt::Debug, tys: &[&CarlaType]) -> String {
    if let Some(t) = tys.iter().find(|t| t.is_opaque()) {
        return format!(
            "operator {op:?} doesn't apply to `{0}`: inside of the function only the methods of its concepts \
             are known (e.g. `a.compare(b) < 0`, with `{0}: Ordered`)",
            t.to_string()
        );
    }
    let names: Vec<String> = tys.iter().map(|t| format!("`{}`", t.to_string())).collect();
    format!(
        "operator {op:?} doesn't apply to {} (operator overloading isn't supported yet)",
        names.join(" and ")
    )
}

fn type_unary(op: UnOp, t: &CarlaType) -> Result<CarlaType, String> {
    match (op, morgana_of(t)) {
        (UnOp::Neg, Some(MorganaType::Integer(_) | MorganaType::Float(_))) => Ok(t.clone()),
        (UnOp::Neg, Some(MorganaType::UInteger(_))) => {
            Err(format!("can't negate `{}`: it is an unsigned type", t.to_string()))
        }
        (UnOp::Not, Some(m)) if is_int(&m) => Ok(t.clone()),
        _ => Err(unsupported(op, &[t])),
    }
}

fn type_binary(
    op: BinOp,
    l: &CarlaType,
    r: &CarlaType,
    bool_ty: &CarlaType,
) -> Result<CarlaType, String> {
    if op.is_logical() {
        let want = bool_ty.to_string();
        if l.to_string() != want || r.to_string() != want {
            return Err(format!(
                "operator `{}` needs `{want}` on both sides, found `{}` and `{}` \
                 (compare explicitly, e.g. `x != 0`)",
                op.symbol(),
                l.to_string(),
                r.to_string()
            ));
        }
        return Ok(bool_ty.clone());
    }

    if is_named_bits(l) || is_named_bits(r) {
        let (a, b) = (l.to_string(), r.to_string());
        if a != b {
            return Err(format!("operator `{}` between a `{a}` and a `{b}` (no implicit conversion; use `as`)", op.symbol()));
        }
        if !op.is_comparison() {
            return Err(format!("operator `{}` isn't for a `{a}`: use `as` to have its number", op.symbol()));
        }
        return Ok(bool_ty.clone());
    }

    if matches!(op, BinOp::Eq | BinOp::Ne) && is_ptr(l) && is_ptr(r) {
        if is_fn_ref(l) != is_fn_ref(r) && !is_untyped_ptr(l) && !is_untyped_ptr(r) {
            return Err(format!(
                "can't compare `{}` with `{}` (a `fn_ref` only compares with another `fn_ref`; \
                 use `as`)",
                l.to_string(),
                r.to_string()
            ));
        }
        return Ok(bool_ty.clone());
    }

    let (Some(ml), Some(mr)) = (morgana_of(l), morgana_of(r)) else {
        return Err(unsupported(op, &[l, r]));
    };

    let is_float = |m: &MorganaType| matches!(m, MorganaType::Float(_));
    let number = |m: &MorganaType| is_int(m) || is_float(m);
    let only_int = matches!(
        op,
        BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::BitNot | BinOp::Shl | BinOp::Shr
    );
    if !number(&ml) || !number(&mr) || (only_int && (is_float(&ml) || is_float(&mr))) {
        return Err(unsupported(op, &[l, r]));
    }

    if ml != mr {
        return Err(format!(
            "mismatched types in {op:?}: `{}` and `{}` (no implicit conversion; use `as`)",
            l.to_string(),
            r.to_string()
        ));
    }

    Ok(if op.is_comparison() {
        bool_ty.clone()
    } else {
        l.clone()
    })
}

/// An `enum` or a register with fields: only the same type goes in its place.
fn is_named_bits(ty: &CarlaType) -> bool {
    ty.enum_def().is_some() || ty.layout_def().is_some()
}

fn adapt(lit: Expr, to: &CarlaType) -> Result<Expr, String> {
    if let Expr::Name(name) = &lit {
        let Some(def) = to.enum_def() else {
            return Ok(lit);
        };
        return match def.value(name) {
            Some(v) => Ok(Expr::Integer(v, to.clone())),
            None => Err(format!("`{}` has no `.{name}`: it has {}", to.to_string(), def.list())),
        };
    }
    if is_named_bits(to) && matches!(lit, Expr::Integer(..) | Expr::Big(..)) {
        return Ok(lit);
    }
    if let Expr::If(mut c, ty) = lit {
        if !c.is_literal() {
            return Ok(Expr::If(c, ty));
        }
        c.adapt(to)?;
        let ty = c.ty.clone().unwrap_or(ty);
        return Ok(Expr::If(c, ty));
    }
    match (&lit, morgana_of(to)) {
        (Expr::Integer(v, _), Some(m)) if is_int(&m) => {
            check_fits(*v, to)?;
            Ok(Expr::Integer(*v, to.clone()))
        }
        (Expr::Big(v, _), Some(m)) if is_int(&m) => int_expr(v.clone(), to),
        (Expr::Integer(..) | Expr::Big(..), Some(MorganaType::Float(bits))) => {
            float_from_int(&big_int(&lit).unwrap_or_default(), bits, to)
        }
        // with the digits that were written, but not with a result that was already rounded
        (Expr::Float(_, text, from), Some(MorganaType::Float(bits)))
            if bits > 64 && text.is_empty() =>
        {
            Err(format!(
                "this value was calculated at compile time as a `{}`, with less precision than a \
                 `{}`: give a type to one of its literals (`1.0 as {}`)",
                from.to_string(),
                to.to_string(),
                to.to_string()
            ))
        }
        (Expr::Float(v, text, _), Some(MorganaType::Float(bits))) => {
            float_literal(*v, text, bits, to)
        }
        _ => Ok(lit),
    }
}

/// `nil`, or `nullptr`, which Norn writes as `0 as generic_ptr`: not yet a pointer to something.
pub fn is_untyped_null(e: &Expr) -> bool {
    match e {
        Expr::Nil => true,
        Expr::Cast(inner, ty) => {
            ty.to_string() == "generic_ptr" && matches!(**inner, Expr::Integer(0, _) | Expr::Nil)
        }
        _ => false,
    }
}

/// `adapt`, for a branch of an `if`, where `nil` also takes the type of the other one.
pub fn adapt_branch(value: &Compiled, to: &CarlaType) -> Result<Compiled, String> {
    let value = match value.expr().clone() {
        null if is_ptr(to) && is_untyped_null(&null) => Expr::Cast(Box::new(Expr::Nil), to.clone()),
        other => adapt(other, to)?,
    };
    Ok(Compiled::from_expr(value))
}

/// A literal where a float or an integer of more than 64 bits is expected (`float x = 1.5;`,
/// `return 2;`) takes that type. Anything else comes back as it is, for the caller to check.
pub fn adapt_float(value: &Compiled, to: &CarlaType) -> Compiled {
    match value {
        _ if value.expr().is_literal() && (is_float_ty(to) || wide_int(to).is_some() || to.enum_def().is_some()) => match adapt(value.expr().clone(), to) {
            Ok(e) => Compiled::from_expr(e),
            Err(e) => {
                CompilerOutputs::fatal(e);
                unreachable!()
            }
        },
        _ => value.clone(),
    }
}

/// The value of a `case` where the `switch` is over a `to`: a literal takes that type, and any other
/// integer has to have the same size.
pub fn adapt_case(value: &Compiled, to: &CarlaType) -> Result<Compiled, String> {
    let int = |t: &CarlaType| morgana_of(t).filter(is_int);
    if int(to).is_none() {
        return Ok(adapt_float(value, to));
    }

    if is_named_bits(to) {
        let value = adapt(value.expr().clone(), to)?;
        let (got, want) = (value.ty().to_string(), to.to_string());
        if got != want {
            return Err(format!("a `case` of type `{got}` in a `switch` over a `{want}`"));
        }
        return Ok(Compiled::from_expr(value));
    }

    let value = match value {
        Compiled::Const(e @ (Expr::Integer(..) | Expr::Big(..))) => Compiled::Const(adapt(e.clone(), to)?),
        other => other.clone(),
    };
    let ty = value.expr().ty();
    if int(&ty).is_some() && type_layout(&ty)?.0 != type_layout(to)?.0 {
        return Err(format!(
            "a `case` of type `{}` in a `switch` over a `{}` (there is no implicit conversion; use `as`)",
            ty.to_string(),
            to.to_string()
        ));
    }
    Ok(value)
}

/// A float is never mixed with another type, not even one of the same size. An integer of more than
/// 64 bits, only with one of the same size.
pub fn same_float(got: &CarlaType, want: &CarlaType) -> Result<(), String> {
    let wide = |t: &CarlaType| wide_int(t).map(|(bits, _)| bits);
    let floats = is_float_ty(got) || is_float_ty(want);
    if (floats && morgana_of(got) != morgana_of(want)) || wide(got) != wide(want) {
        return Err(format!(
            "expected a `{}`, found a `{}` (no implicit conversion; use `as`)",
            want.to_string(),
            got.to_string()
        ));
    }
    Ok(())
}

fn make_unary(op: UnOp, x: Expr) -> Result<Expr, String> {
    let ty = type_unary(op, &x.ty())?;
    let folded = match (op, &x) {
        (UnOp::Neg, Expr::Integer(i, _)) => {
            let Some(v) = i.checked_neg() else {
                return int_expr(Big::from(*i).neg(), &ty);
            };
            check_fits(v, &ty)?;
            Some(Expr::Integer(v, ty.clone()))
        }
        (UnOp::Neg, Expr::Big(v, _)) => Some(int_expr(v.neg(), &ty)?),
        (UnOp::Neg, Expr::Float(v, text, _)) => {
            let text = match text.strip_prefix('-') {
                Some(rest) => rest.to_string(),
                None if text.is_empty() => String::new(),
                None => format!("-{text}"),
            };
            Some(Expr::Float(-v, text, ty.clone()))
        }
        (UnOp::Neg, Expr::WideFloat(v, _)) => {
            let sign = wide::sign_bit(float_size(&ty).unwrap_or_default());
            Some(Expr::WideFloat(v.bitwise(&sign, |a, b| a ^ b), ty.clone()))
        }
        (UnOp::Not, Expr::Integer(..) | Expr::Big(..)) if wide_int(&ty).is_some() => {
            let v = big_int(&x).unwrap_or_default();
            let ones = Big::from(-1);
            let v = match wide_int(&ty) {
                Some((bits, false)) => Big::from(1).shl(bits as usize).add(&ones).sub(&v),
                _ => ones.sub(&v),
            };
            Some(int_expr(v, &ty)?)
        }
        (UnOp::Not, Expr::Boolean(b, _)) => Some(Expr::Boolean(!b, ty.clone())),
        (UnOp::Not, Expr::Integer(i, _)) => Some(Expr::Integer(!(*i as i128), ty.clone())),
        _ => None,
    };
    Ok(folded.unwrap_or_else(|| Expr::Unary(op, Box::new(x), ty)))
}

fn make_binary(op: BinOp, l: Expr, r: Expr, syms: &Symbols) -> Result<Expr, String> {
    if matches!(op, BinOp::Add | BinOp::Sub) {
        match (is_ptr(&l.ty()), is_ptr(&r.ty()), op) {
            (true, false, _) => return make_ptr_offset(op, l, r, syms),
            (false, true, BinOp::Add) => return make_ptr_offset(op, r, l, syms),
            (false, true, _) => return Err("can't subtract a pointer from a number".into()),
            (true, true, _) => {
                return Err(
                    "can't add or subtract two pointers (cast both to integers to get a distance)"
                        .into(),
                )
            }
            _ => {}
        }
    }

    let bool_ty = builtin(syms, DEFAULT_BOOL)?;

    let (l, r) = match (l.is_literal(), r.is_literal()) {
        (true, false) => (adapt(l, &r.ty())?, r),
        (false, true) => {
            let t = l.ty();
            (l, adapt(r, &t)?)
        }
        // `1.5 + 2`
        _ => match (&l, &r) {
            (Expr::Integer(..) | Expr::Big(..), Expr::Float(_, _, t)) => (adapt(l, t)?, r),
            (Expr::Float(_, _, t), Expr::Integer(..) | Expr::Big(..)) => {
                let t = t.clone();
                (l, adapt(r, &t)?)
            }
            // `.(1 as uint256) << 200`, `.(1 as float128) / 3`
            _ if has_wide_type(&l) && !has_wide_type(&r) => {
                let t = l.ty();
                (l, adapt(r, &t)?)
            }
            _ if has_wide_type(&r) && !has_wide_type(&l) => (adapt(l, &r.ty())?, r),
            // `.(8 as ulong) * 2`, as with a variable: the one that is only a number gives way
            _ if is_int_ty(&l.ty()) && is_int_ty(&r.ty()) => {
                let plain = |e: &Expr| e.ty().to_string() == DEFAULT_INT;
                match (plain(&l), plain(&r)) {
                    (false, true) => {
                        let t = l.ty();
                        (l, adapt(r, &t)?)
                    }
                    (true, false) => (adapt(l, &r.ty())?, r),
                    _ => (l, r),
                }
            }
            _ => (l, r),
        },
    };

    let ty = type_binary(op, &l.ty(), &r.ty(), &bool_ty)?;
    if let Some(folded) = fold_binary(op, &l, &r, &ty)? {
        return Ok(folded);
    }
    if is_wide_float(&l.ty()) {
        return wide_binary(op, l, r, ty, syms);
    }
    Ok(Expr::Binary(op, Box::new(l), Box::new(r), ty))
}

fn has_wide_type(e: &Expr) -> bool {
    let ty = e.ty();
    is_wide_float(&ty) || wide_int(&ty).is_some()
}

fn fold_logical(op: BinOp, l: &Expr, r: &Expr, ty: &CarlaType) -> Option<Expr> {
    let and = op == BinOp::LogAnd;
    match (l, r) {
        (Expr::Boolean(a, _), Expr::Boolean(b, _)) => Some(Expr::Boolean(
            if and { *a && *b } else { *a || *b },
            ty.clone(),
        )),
        (Expr::Boolean(a, _), other) => Some(if *a == and {
            other.clone()
        } else {
            Expr::Boolean(*a, ty.clone())
        }),
        (other, Expr::Boolean(b, _)) if *b == and => Some(other.clone()),
        _ => None,
    }
}

/// `nil`, whatever the pointer type it was given.
fn is_null(e: &Expr) -> bool {
    match e {
        Expr::Nil => true,
        Expr::Cast(inner, ty) => is_ptr(ty) && is_null(inner),
        _ => false,
    }
}

fn fold_binary(op: BinOp, l: &Expr, r: &Expr, ty: &CarlaType) -> Result<Option<Expr>, String> {
    use BinOp::*;

    if matches!(op, Eq | Ne) && is_null(l) && is_null(r) {
        return Ok(Some(Expr::Boolean(op == Eq, ty.clone())));
    }

    if op.is_logical() {
        return Ok(fold_logical(op, l, r, ty));
    }

    if let (Expr::Boolean(a, _), Expr::Boolean(b, _)) = (l, r) {
        return Ok(match op {
            BitAnd => Some(Expr::Boolean(a & b, ty.clone())),
            BitOr => Some(Expr::Boolean(a | b, ty.clone())),
            BitXor => Some(Expr::Boolean(a ^ b, ty.clone())),
            Eq => Some(Expr::Boolean(a == b, ty.clone())),
            Ne => Some(Expr::Boolean(a != b, ty.clone())),
            _ => None,
        });
    }

    if let (Expr::Float(a, _, t), Expr::Float(b, _, _)) = (l, r) {
        let compared = match op {
            Eq => Some(a == b),
            Ne => Some(a != b),
            Lt => Some(a < b),
            Le => Some(a <= b),
            Gt => Some(a > b),
            Ge => Some(a >= b),
            _ => None,
        };
        if let Some(v) = compared {
            return Ok(Some(Expr::Boolean(v, ty.clone())));
        }

        let v = match op {
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div => a / b,
            Rem => a % b,
            _ => unreachable!("rejected by type_binary"),
        };
        // a smaller float is rounded twice, which gives the same as once for these operations
        let v = float_size(t).map_or(v, |bits| morgana::float_round(v, bits));
        return Ok(Some(Expr::Float(v, String::new(), ty.clone())));
    }

    if has_wide_type(l) {
        let (Some(a), Some(b)) = (big_int(l), big_int(r)) else {
            return Ok(None);
        };
        return fold_wide(op, &a, &b, &l.ty(), ty).map(Some);
    }

    let (Expr::Integer(a, _), Expr::Integer(b, _)) = (l, r) else {
        return Ok(None);
    };

    if op.is_comparison() {
        let v = match op {
            Eq => a == b,
            Ne => a != b,
            Lt => a < b,
            Le => a <= b,
            Gt => a > b,
            Ge => a >= b,
            _ => unreachable!(),
        };
        return Ok(Some(Expr::Boolean(v, ty.clone())));
    }

    let v = match op {
        Div | Rem if *b == 0 => return Err("compile-time division by zero".into()),
        Add => a.checked_add(*b),
        Sub => a.checked_sub(*b),
        Mul => a.checked_mul(*b),
        Div => a.checked_div(*b),
        Rem => a.checked_rem(*b),
        BitAnd => Some(a & b),
        BitOr => Some(a | b),
        BitXor => Some(a ^ b),
        Shl | Shr if !(0..=126).contains(b) => {
            return Err(format!("the shift amount {b} is out of range (0 to 126)"))
        }
        Shl => {
            let shifted = a.wrapping_shl(*b as u32);
            if (shifted >> *b) == *a {
                Some(shifted)
            } else {
                None
            }
        }
        Shr => Some(a >> *b),
        _ => unreachable!("comparison and logical operators are handled above"),
    }
    .ok_or("compile-time overflow")?;

    check_fits(v, ty)?;
    Ok(Some(Expr::Integer(v, ty.clone())))
}

/// An operation between two literals of the wide integer type `int`.
fn fold_wide(op: BinOp, a: &Big, b: &Big, int: &CarlaType, ty: &CarlaType) -> Result<Expr, String> {
    use BinOp::*;

    if op.is_comparison() {
        let v = match op {
            Eq => a == b,
            Ne => a != b,
            Lt => a < b,
            Le => a <= b,
            Gt => a > b,
            _ => a >= b,
        };
        return Ok(Expr::Boolean(v, ty.clone()));
    }

    let amount = || {
        let size = wide_int(int).map_or(0, |(bits, _)| bits as i128);
        match b.to_i128() {
            Some(n) if (0..size).contains(&n) => Ok(n as usize),
            _ => Err(format!("the shift amount {b} is out of range (0 to {})", size - 1)),
        }
    };
    let v = match op {
        Div | Rem if b.is_zero() => return Err("compile-time division by zero".into()),
        Add => a.add(b),
        Sub => a.sub(b),
        Mul => a.mul(b),
        Div => a.div_rem(b).0,
        Rem => a.div_rem(b).1,
        BitAnd => a.bitwise(b, |a, b| a & b),
        BitOr => a.bitwise(b, |a, b| a | b),
        BitXor => a.bitwise(b, |a, b| a ^ b),
        Shl => a.shl(amount()?),
        Shr => a.shr(amount()?),
        _ => return Err(unsupported(op, &[int, int])),
    };
    int_expr(v, ty)
}

fn cast_allowed(from: &CarlaType, to: &CarlaType) -> bool {
    let (from_ptr, to_ptr) = (is_ptr(from), is_ptr(to));

    let is_bool = |t: &CarlaType| t.to_string() == DEFAULT_BOOL;
    let number = |t: &CarlaType| is_float_ty(t) || (is_int_ty(t) && !is_bool(t));

    (is_int_ty(from) && is_int_ty(to))
        || (number(from) && number(to))
        || (from_ptr && to_ptr)
        || (from_ptr && is_word(to))
        || (is_word(from) && to_ptr)
}

pub fn literal_int(e: &Expr) -> Option<i128> {
    match e {
        Expr::Integer(v, _) => Some(*v),
        Expr::Boolean(b, _) => Some(*b as i128),
        _ => None,
    }
}

fn make_cast(x: Expr, to: CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let from = x.ty();
    let (from_name, to_name) = (from.to_string(), to.to_string());

    if from_name == to_name {
        return Ok(x);
    }

    if !cast_allowed(&from, &to) {
        return Err(format!(
            "can't convert `{from_name}` to `{to_name}` (only number <-> number, pointer <-> pointer and pointer <-> an integer of the pointer's size or of 64 bits are allowed)"
        ));
    }

    match (&x, float_size(&to)) {
        (Expr::Float(v, text, _), Some(bits)) => return float_literal(*v, text, bits, &to),
        (Expr::Integer(..) | Expr::Big(..), Some(bits)) => {
            return int_as_float(&big_int(&x).unwrap_or_default(), bits, &to);
        }
        (Expr::Float(v, text, _), None) if wide_int(&to).is_some() => {
            let exact = format!("{v}");     // `f64` writes all the digits of an integer
            let whole = wide::integer(if text.is_empty() { &exact } else { text });
            let Some(whole) = whole else {
                return Err(format!(
                    "the value {v:?} doesn't fit in `{to_name}` (compile-time overflow)"
                ));
            };
            return int_expr(whole, &to);
        }
        (Expr::Float(v, _, _), None) => {
            // towards zero, like at run time
            if !v.is_finite() || v.abs() >= 2f64.powi(64) {
                return Err(format!(
                    "the value {v:?} doesn't fit in `{to_name}` (compile-time overflow)"
                ));
            }
            check_fits(*v as i128, &to)?;
            return Ok(Expr::Integer(*v as i128, to));
        }
        _ => {}
    }

    if is_int_ty(&to) {
        if let Some(v) = literal_int(&x) {
            check_fits(v, &to)?;
            return Ok(Expr::Integer(v, to));
        }
        if let Expr::Big(v, _) = x {
            return int_expr(v, &to);
        }
    }

    if is_wide_float(&from) || is_wide_float(&to) {
        return wide_cast(x, to, syms);
    }
    // no processor does these either: they go through a `float128`
    if is_float_ty(&from) && wide_int(&to).is_some() {
        let x = wide_cast(x, builtin(syms, "float128")?, syms)?;
        return wide_cast(x, to, syms);
    }
    if let (Some((bits, signed)), Some(_)) = (wide_int(&from), float_size(&to)) {
        let float = builtin(syms, "float128")?;
        let (size, big) = if bits > 256 { (2048, "_big") } else { (256, "") };
        let sign = if signed { "" } else { "u" };
        let int = builtin(syms, &format!("{sign}int{size}"))?;
        let args = vec![make_cast(x, int, syms)?];
        let x = wide_call(&float, &format!("odd_from_{sign}int{big}"), args, float.clone(), syms)?;
        return wide_cast(x, to, syms);
    }

    Ok(Expr::Cast(Box::new(x), to))
}

pub fn as_pointer(ty: &CarlaType) -> Option<CarlaType> {
    if ty.levels > 0 {
        return Some(ty.clone());
    }

    match &ty.base {
        Some(Base {
            symbol: TypeAlias(inner),
            ..
        }) if ty.dim.is_empty() => as_pointer(inner),
        _ => None,
    }
}

fn make_deref(x: Expr) -> Result<Expr, String> {
    let ty = x.ty();

    if is_fn_ref(&ty) {
        return Err(
            "cannot dereference a `fn_ref`; call it with `fn name(...)` (or cast it first, e.g. `as T*`)"
                .into(),
        );
    }

    let Some(mut pointee) = as_pointer(&ty) else {
        return Err(if is_ptr(&ty) {
            format!(
                "cannot dereference `{}`: it is an untyped pointer (cast it first, e.g. `as T*`)",
                ty.to_string()
            )
        } else {
            format!("cannot dereference `{}`: it is not a pointer", ty.to_string())
        });
    };
    pointee.levels -= 1;

    if pointee.levels == 0 && pointee.base.is_none() && pointee.tuple.is_empty() {
        return Err("cannot dereference an untyped pointer (cast it first, e.g. `as T*`)".into());
    }

    // A pointer to an array (`.[T; N]*`, `.[T; 3]*`) dereferences to the ARRAY type itself
    // (`pointee` keeps its `dim`). Nothing is copied here: `make_index` reads the elements
    // through the pointer, and `p.*.f()` passes `p` as `self`.
    Ok(Expr::Deref(Box::new(x), pointee))
}

/// `true` when the pointer points into a temporary slot (`TempRef`), directly or through
/// casts and offsets (e.g. the element of a temporary array).
fn points_into_temp(ptr: &Expr) -> bool {
    match ptr {
        Expr::TempRef(..) => true,
        Expr::Cast(inner, _) => points_into_temp(inner),
        Expr::Binary(BinOp::Add | BinOp::Sub, base, _, _) => points_into_temp(base),
        Expr::Call(_, args, _) => matches!(args.first(), Some(Expr::Room(..))),
        _ => false,
    }
}

/// Stride in bytes of one element of type `t`, used to scale `ptr + n` / `ptr - n` / `ptr[n]`.
///
/// It is exactly `sizeof(t)` (see `layout`), so it works for integers, pointers, tuples, aliases
/// (`string`, ...) and arrays alike. A tuple's size is already rounded up to its own alignment,
/// which is what makes consecutive elements line up (and match the `[]T` variadic lists).
fn elem_size(t: &CarlaType) -> Result<i128, String> {
    if is_ptr(t) {
        return Ok(ptr_bytes());
    }

    let (size, _) = layout(t).map_err(|e| {
        format!(
            "pointer arithmetic over `{}` isn't possible: {e}",
            t.to_string()
        )
    })?;

    if size == 0 {
        return Err(format!(
            "pointer arithmetic over `{}` isn't possible: its size is 0",
            t.to_string()
        ));
    }

    Ok(size)
}

fn is_zero(e: &Expr) -> bool {
    matches!(e, Expr::Integer(0, _))
}

fn make_ptr_offset(op: BinOp, ptr: Expr, off: Expr, syms: &Symbols) -> Result<Expr, String> {
    let pty = ptr.ty();

    if is_fn_ref(&pty) {
        return Err(
            "pointer arithmetic on a `fn_ref` isn't allowed (a function address has no elements)"
                .into(),
        );
    }

    if matches!(ptr, Expr::Pointer(..)) {
        return Err(
            "pointer arithmetic on `&variable` isn't supported yet; keep the pointer in a variable first"
                .into(),
        );
    }

    let Some(mut pointee) = as_pointer(&pty) else {
        return Err(format!(
            "pointer arithmetic needs a typed pointer, found `{}` (cast it first, e.g. `as T*`)",
            pty.to_string()
        ));
    };
    pointee.levels -= 1;
    // only the table knows the size of an opaque type
    let size = if pointee.is_opaque() { None } else { Some(elem_size(&pointee)?) };

    let word = builtin(syms, DEFAULT_SYSCALL_RET)?;
    let off = if off.is_const() { adapt(off, &word)? } else { off };

    let off_ty = off.ty();
    if !is_word(&off_ty) {
        return Err(format!(
            "a pointer offset must be an integer of the pointer's size (`int`/`uint`) or of 64 bits, found `{}` (use `as`)",
            off_ty.to_string()
        ));
    }

    let scaled = match size {
        Some(1) => off,
        Some(size) => make_binary(BinOp::Mul, off, Expr::Integer(size, off_ty), syms)?,
        None if is_zero(&off) => off,
        None if matches!(off, Expr::Integer(1, _)) => make_cast(concept_fn::size_of(&pointee, syms)?, off_ty, syms)?,
        None => {
            let size = make_cast(concept_fn::size_of(&pointee, syms)?, off_ty, syms)?;
            make_binary(BinOp::Mul, off, size, syms)?
        }
    };

    Ok(Expr::Binary(op, Box::new(ptr), Box::new(scaled), pty))
}

/// Bytes of a pointer of the target: 8, or 4 on a microcontroller (the size of its `int`).
fn ptr_bytes() -> i128 {
    (crate::compiler::charsert::word_bits() / 8) as i128
}

fn align_up(v: i128, a: i128) -> i128 {
    (v + a - 1) / a * a
}

/// (size, alignment) in bytes of a primitive.
fn layout_morgana(m: &MorganaType) -> Result<(i128, i128), String> {
    match m {
        MorganaType::Integer(b) | MorganaType::UInteger(b) if *b > 0 && *b % 8 == 0 => {
            let size = (*b / 8) as i128;
            Ok((size, size.min(8)))
        }
        MorganaType::Float(b) => Ok(((*b / 8) as i128, (*b / 8).min(8) as i128)),
        MorganaType::Integer(b) | MorganaType::UInteger(b) => {
            Err(format!("a {b}-bit integer doesn't have a whole number of bytes"))
        }
        MorganaType::Ptr => Ok((ptr_bytes(), ptr_bytes())),
        MorganaType::Void => Err("`void` has no size".into()),
        MorganaType::Tuple(items) => {
            let (mut offset, mut max) = (0i128, 1i128);
            for item in items {
                let (s, a) = layout_morgana(item)?;
                offset = align_up(offset, a) + s;
                max = max.max(a);
            }
            Ok((align_up(offset, max), max))
        }
    }
}

pub fn layout(t: &CarlaType) -> Result<(i128, i128), String> {
    if t.levels > 0 {
        return Ok((ptr_bytes(), ptr_bytes()));
    }

    let (size, align) = if !t.tuple.is_empty() {
        let (mut offset, mut max) = (0i128, 1i128);
        for item in &t.tuple {
            let (s, a) = layout(item)?;
            offset = align_up(offset, a)
                .checked_add(s)
                .ok_or("compile-time overflow in sizeof")?;
            max = max.max(a);
        }
        (align_up(offset, max), max)
    } else if let Some(base) = &t.base {
        match &base.symbol {
            BType(m) => layout_morgana(m)?,
            Symbol::Enum(_) | Symbol::Layout(_) => layout_morgana(&t.to_morgana())?,
            TypeAlias(alias) => layout(alias.as_ref())?,
            Symbol::Opaque => {
                return Err(format!(
                    "the size of `{}` is only known by who calls the function",
                    t.to_string()
                ))
            }
            _ => return Err(format!("`{}` isn't a type", t.to_string())),
        }
    } else {
        return Err(format!("`{}` has no size", t.to_string()));
    };

    let mut total = size;
    for dim in &t.dim {
        if *dim < 0 {
            return Err(format!("invalid array dimension in `{}`", t.to_string()));
        }
        total = total
            .checked_mul(*dim)
            .ok_or("compile-time overflow in sizeof")?;
    }

    Ok((total, align))
}

/// Byte offset of every element of a tuple, with the same layout rule `sizeof` uses
/// (each element aligned to its own alignment, in declaration order).
/// Destructuring reads element `i` at `&tuple + offsets[i]`.
pub fn tuple_offsets(items: &[CarlaType]) -> Result<Vec<i128>, String> {
    let mut offsets = Vec::with_capacity(items.len());
    let mut offset = 0i128;

    for item in items {
        let (size, align) = layout(item)?;
        offset = align_up(offset, align);
        offsets.push(offset);
        offset += size;
    }

    Ok(offsets)
}

/// A tuple whose members all have the same type is an array in disguise (it is what
/// `.[int32; 3] { .. }` produces): `|int32, int32, int32|` -> (`int32`, 3).
fn array_like(ty: &CarlaType) -> Option<(CarlaType, usize)> {
    let items = ty.tuple_items()?;
    let first = items.first()?;
    let name = first.to_string();

    items
        .iter()
        .all(|t| t.to_string() == name)
        .then(|| (first.clone(), items.len()))
}

/// The type `extend .[T; N] { .. }` is declared on, for an array `.[T; 3]` (a real array
/// or the array-like tuple `.[T; 3] { .. }` makes). `None` for anything else.
fn generic_array(ty: &CarlaType) -> Option<CarlaType> {
    if ty.levels == 0 && !ty.dim.is_empty() {
        let mut g = ty.clone();
        g.dim[0] = ANY_DIM;
        return Some(g);
    }

    Some(array_like(ty)?.0.in_array(ANY_DIM))
}

/// The `N` handed to a function of `extend .[T; N]`, as a `ulong`:
/// * calling it on a `.[T; 3]` (or the array-like tuple `.[T; 3] {..}`) -> the literal `3`;
/// * calling it from inside another `extend .[T; N]` function -> our own `N`, passed along.
fn array_len(syms: &Symbols, owner: &CarlaType) -> Result<Expr, String> {
    let count = builtin(syms, DEFAULT_COUNT)?;

    if owner.dim.first() == Some(&ANY_DIM) {
        return match syms.lookup("N") {
            Some(Variable(_, _, false)) => Ok(Expr::Var("N".to_string(), count)),
            _ => Err("`N` isn't in scope here, so it can't be passed to the extended function"
                .into()),
        };
    }

    let len = if owner.levels == 0 && !owner.dim.is_empty() {
        owner.dim[0]
    } else {
        let (_, n) = array_like(owner)
            .ok_or_else(|| format!("`{}` isn't an array", owner.to_string()))?;
        n as i128
    };

    Ok(Expr::Integer(len, count))
}

fn make_index(base: Expr, index: Expr, syms: &Symbols) -> Result<Expr, String> {
    // the name of an array (`using A = .[int; 2];`) is indexed as the array
    let ty = match base.ty() {
        ty if !ty.dim.is_empty() => ty,
        ty => match ty.shape() {
            Some(types::Shape::Array { len, elem }) => elem.in_array(len),
            _ => ty,
        },
    };

    // `p.*[i]` / `self.*[i]` / `a[i]` on an array (`.[T; N]` or `.[T; 3]`): the element is read
    // through a pointer to the first one. For a dynamic array (`N`) the length isn't known, so
    // there is no bounds check; for a sized one a constant index is checked.
    if ty.levels == 0 && !ty.dim.is_empty() {
        let len = ty.dim[0];

        if let Expr::Integer(i, _) = &index {
            if len != ANY_DIM && (*i < 0 || *i >= len) {
                return Err(format!(
                    "index {i} is out of bounds for `{}` ({len} elements)",
                    ty.to_string()
                ));
            }
        }

        let ptr = match base {
            Expr::Deref(ptr, _) => *ptr,
            Expr::Var(name, t) => Expr::Pointer(name, t.pointer_to()),
            Expr::RegSlice(..) => return Err(BARE_SLICE.into()),
            _ => {
                return Err(format!(
                    "cannot index `{}` here; use it through a pointer (`p.*[i]`)",
                    ty.to_string()
                ))
            }
        };

        let elem = ty.item();
        let first = make_cast(ptr, elem.pointer_to(), syms)?;
        return make_index(first, index, syms);
    }

    // `a[i]` on an array-like tuple: read element `i` through a pointer to its first member.
    // Every member has the same size and alignment, so the stride is just `sizeof(elem)`.
    if let Some((elem, len)) = array_like(&ty) {
        if let Expr::Integer(i, _) = &index {
            if *i < 0 || *i >= len as i128 {
                return Err(format!(
                    "index {i} is out of bounds for `{}` ({len} elements)",
                    ty.to_string()
                ));
            }
        }

        let tuple_ptr = match base {
            Expr::Var(name, t) => Expr::Pointer(name, t.pointer_to()),
            Expr::Deref(ptr, _) => *ptr,
            Expr::RegSlice(..) => return Err(BARE_SLICE.into()),
            other => Expr::TempRef(Box::new(other), ty.pointer_to()),
        };

        let first = make_cast(tuple_ptr, elem.pointer_to(), syms)?;
        return make_index(first, index, syms);
    }

    if as_pointer(&ty).is_none() {
        return Err(format!("cannot index `{}`: it is not a pointer", ty.to_string()));
    }

    make_deref(make_ptr_offset(BinOp::Add, base, index, syms)?)
}

/// `p -> i`: pointer to field `i` of the tuple `p` points to. Nothing is read or copied,
/// so `p -> i .*` reads or writes the real field.
fn make_field_ptr(ptr: Expr, index: i128, syms: &Symbols) -> Result<Expr, String> {
    let pty = ptr.ty();
    let not_tuple = || format!("`->` needs a pointer to a tuple, found `{}`", pty.to_string());

    let mut pointee = as_pointer(&pty).ok_or_else(not_tuple)?;
    pointee.levels -= 1;
    if pointee.levels != 0 {
        return Err(not_tuple());
    }

    let items = pointee.tuple_items().ok_or_else(not_tuple)?;
    let i = usize::try_from(index)
        .ok()
        .filter(|i| *i < items.len())
        .ok_or_else(|| {
            format!("field {index} is out of bounds for a tuple with {} fields", items.len())
        })?;

    let offset = tuple_offsets(&items)?[i];
    let field_ptr = items[i].pointer_to();

    let address = if offset == 0 {
        ptr
    } else {
        // the address of a variable is a name, and not yet a number to add to
        let (ptr, pty) = match ptr {
            Expr::Pointer(..) => (make_cast(ptr, builtin(syms, "uint")?, syms)?, builtin(syms, "uint")?),
            ptr => (ptr, pty.clone()),
        };
        // the offset is already in bytes, so it must not be scaled by `make_ptr_offset`
        let bytes = Expr::Integer(offset, builtin(syms, DEFAULT_SYSCALL_RET)?);
        Expr::Binary(BinOp::Add, Box::new(ptr), Box::new(bytes), pty)
    };

    make_cast(address, field_ptr, syms)
}

/// `&value` of an opaque type: its value already is its address.
fn opaque_address(value: Expr) -> Expr {
    let ty = value.ty().pointer_to();
    Expr::Cast(Box::new(value), ty)
}

/// Builds the `self` argument of an extended call: always a POINTER to the receiver.
///
/// * a variable          -> `&variable`
/// * `p.*` / `p[i]`      -> `p` (nothing is copied, `f` works on the real object)
/// * any other value     -> only with `by_temp` (the `::` operator): the value is materialized
///   in a temporary slot and `self` is the address of that slot, never the value itself.
fn self_ref(receiver: Expr, by_temp: bool) -> Result<Expr, String> {
    match receiver {
        Expr::Var(_, ref ty) if ty.is_opaque() => Ok(opaque_address(receiver)),
        Expr::Var(name, ty) => Ok(Expr::Pointer(name, ty.pointer_to())),
        // `p.*.f()` / `p[i].f()`: `&(*p)` is just `p`. Nothing is copied, so `f` works on the
        // real object (a `let x := p.*` would work on a copy of it).
        Expr::Deref(ptr, _) => Ok(*ptr),
        Expr::RegSlice(..) => Err(BARE_SLICE.into()),
        other if by_temp => {
            let ty = other.ty();
            if is_void(&ty) {
                return Err("can't use a `void` value as `self`".into());
            }
            if ty.is_opaque() {
                return Ok(opaque_address(other));
            }
            // `self` is a pointer to the temporary, never the value itself
            Ok(Expr::TempRef(Box::new(other), ty.pointer_to()))
        }
        other => Err(format!(
            "cannot take a reference to a temporary value of type `{}` to use as `self` with `.`; \
             call it with `::` (e.g. `value::f()`), store it in a variable first, \
             or call it on a pointer: `p.*.f()`",
            other.ty().to_string()
        )),
    }
}

pub fn can_make_ptr(sym: &Symbol) -> bool {
    matches!(sym, Variable(_, _, _) | ExternFunction(_, _))
}

pub fn builtin(syms: &Symbols, id: &str) -> Result<CarlaType, String> {
    CarlaType::named(id, syms).ok_or_else(|| format!("type '{id}' isn't registered in Symbols"))
}

fn private(name: &str, file: &str) -> String {
    format!("`{name}` is private to {file} (declare it with `our const` to use it here)")
}

fn symbol_ty(id: &str, sym: &Symbol) -> Result<CarlaType, String> {
    match sym {
        Variable(Some(t), _, _) => Ok((**t).clone()),
        Variable(None, _, _) => Err(format!("variable '{id}' doesn't have a type yet")),
        ExternFunction(ret, _) | UnfoldFunction(ret, _) => Ok((**ret).clone()),
        _ => Err(format!("'{id}' isn't a value")),
    }
}

fn int_literal(v: i128, syms: &Symbols) -> Result<Expr, String> {
    big_literal(Big::from(v), syms)
}

/// An integer literal is an `int`, a `long`/`ulong` when `int` is smaller (a 32- or 16-bit
/// target), or the smallest wide integer that holds it.
fn big_literal(v: Big, syms: &Symbols) -> Result<Expr, String> {
    let plain = int_expr(v.clone(), &builtin(syms, DEFAULT_INT)?);
    if plain.is_ok() {
        return plain;
    }
    let longs = ["long", "ulong"].into_iter().map(String::from);
    let wides = wide::INT_SIZES.iter().flat_map(|n| [format!("int{n}"), format!("uint{n}")]);
    let names = longs.chain(wides);
    names
        .filter_map(|name| CarlaType::named(&name, syms))
        .find_map(|ty| int_expr(v.clone(), &ty).ok())
        .map_or(plain, Ok)
}

// ---------------------------------------------------------------------------------------------
// Argument overload
//
// Several functions can share a name when their parameter lists differ
// (`int add = fn(int a, int b)` and `float add = fn(float a, float b)`). Every function is
// registered in `Symbols` as an `Overload` of its base symbol (see `declaration.rs`); the
// first one keeps the plain symbol and the others get an `abi::overload_symbol` suffix.
//
// At a call site the arguments are parsed first and then matched against the overloads:
//   * a name with a single function has the same rules, without anything to choose;
//   * with more than one, each argument must be accepted WITHOUT `as` (see `arg_cost`) and
//     the overload with the lowest total cost wins; a tie is an error;
//   * the receiver (`self`) and the implicit `N` of `extend [T; N]` are not matched.
//
// Return type, emitted symbol and variadic packing all come from the chosen overload.
// ---------------------------------------------------------------------------------------------

/// How hard it is to pass `arg` to a parameter of type `param` without a cast
/// (`None` = it can't be passed).
///   0  exactly the same type
///   1  number literal that fits in `param` (an integer one into an integer, a float one into a
///      float), or `nil` into a pointer
///   2  an integer literal into a float; a pointer into the generic pointer (or the generic pointer into a typed one)
pub fn arg_cost(arg: &Expr, param: &CarlaType) -> Option<u32> {
    let got = arg.ty();

    if got.to_string() == param.to_string() {
        return Some(0);
    }
    if got.is_same(param) {
        return Some(1);
    }

    match arg {
        Expr::Name(name) => return param.enum_def().and_then(|def| def.value(name)).map(|_| 0),
        Expr::Integer(..) | Expr::Big(..) if is_named_bits(param) => return None,
        Expr::Integer(v, _) if is_int_ty(param) && check_fits(*v, param).is_ok() => {
            return Some(1)
        }
        Expr::Big(v, _) if is_int_ty(param) && int_expr(v.clone(), param).is_ok() => return Some(1),
        Expr::Float(..) if is_float_ty(param) => {
            return adapt(arg.clone(), param).is_ok().then_some(1);
        }
        Expr::Integer(..) | Expr::Big(..) if is_float_ty(param) => {
            return adapt(arg.clone(), param).is_ok().then_some(2);
        }
        Expr::Nil if is_ptr(param) => return Some(1),
        // as much as its most expensive branch
        Expr::If(c, _) if c.is_literal() => {
            return c.values().into_iter().map(|v| arg_cost(v, param)).collect::<Option<Vec<_>>>()?.into_iter().max();
        }
        _ => {}
    }

    let generic = |t: &CarlaType| is_untyped_ptr(t) || t.to_string() == "generic_ptr";
    if is_ptr(&got) && is_ptr(param) && (generic(&got) || generic(param)) {
        return Some(2);
    }

    None
}

/// Total cost of calling `ov` with `args`; `None` when it doesn't accept them.
fn overload_cost(ov: &Overload, args: &[Expr]) -> Option<u32> {
    let fixed = &ov.sig.fixed;

    match &ov.sig.variadic {
        None if args.len() != fixed.len() => return None,
        Some(_) if args.len() < fixed.len() => return None,
        _ => {}
    }

    let mut total = 0;
    for (arg, param) in args.iter().zip(fixed) {
        total += arg_cost(arg, param)?;
    }

    if let Some(kind) = &ov.sig.variadic {
        // a function that isn't variadic always wins over one that is
        total += 100;

        for extra in &args[fixed.len()..] {
            total += match kind {
                Variadic::Any => 3,
                Variadic::Typed(t) => arg_cost(extra, t)?,
            };
        }
    }

    Some(total)
}

/// Is there a function without concepts that takes these arguments?
pub fn accepts(syms: &Symbols, name: &str, args: &[Expr]) -> bool {
    syms.overloads_of(name).iter().any(|o| overload_cost(o, args).is_some())
}

fn describe_overload(label: &str, ov: &Overload) -> String {
    let mut params: Vec<String> = ov.sig.fixed.iter().map(|t| t.to_string()).collect();

    match &ov.sig.variadic {
        Some(Variadic::Typed(t)) => params.push(format!("[]{}", t.to_string())),
        Some(Variadic::Any) => params.push("[]any".to_string()),
        None => {}
    }

    format!("{label}({}) -> {}", params.join(", "), ov.ret.to_string())
}

/// An array, or a pointer to one, is the tuple with as many values.
pub fn same_shape(a: &CarlaType, b: &CarlaType) -> bool {
    let flat = |ty: &CarlaType| CarlaType { levels: 0, ..ty.clone() }.as_tuple();
    a.levels == b.levels && flat(a).is_same(&flat(b))
}

/// The arguments of a function without overloads: the same rules of the ones with them, and a clear error.
fn check_args(label: &str, sig: &Signature, args: Vec<Expr>) -> Result<Vec<Expr>, String> {
    let (wanted, given) = (sig.fixed.len(), args.len());
    if given < wanted || (given > wanted && sig.variadic.is_none()) {
        let least = if sig.variadic.is_some() { "at least " } else { "" };
        return Err(format!("`{label}` takes {least}{wanted} argument(s), and got {given}"));
    }
    args.into_iter()
        .enumerate()
        .map(|(i, arg)| {
            let Some(param) = sig.fixed.get(i) else {
                return Ok(arg);
            };
            let arg = adapt(arg, param).map_err(|e| format!("argument {} of `{label}`: {e}", i + 1))?;
            // a text is the address of its bytes
            let is_text = arg.ty().to_string() == "c_strz" && param.to_string() == "byte*";
            // `.[int; 3] { ... }` is made as the tuple `|int, int, int|`
            let is_array = same_shape(&arg.ty(), param);
            if !is_text && !is_array && arg_cost(&arg, param).is_none() {
                let (want, got) = (param.to_string(), arg.ty().to_string());
                return Err(format!("argument {} of `{label}` has to be a `{want}`, and it's a `{got}`: use `as {want}` if that is what you mean", i + 1));
            }
            Ok(arg)
        })
        .collect()
}

/// Only a function with concepts knows what to do with the value of an opaque type.
fn no_opaque(label: &str, args: &[Expr]) -> Result<(), String> {
    match args.iter().map(Expr::ty).find(CarlaType::is_opaque) {
        None => Ok(()),
        Some(ty) => Err(format!(
            "`{label}` can't receive a `{0}`: only a function with a concept can (`fn<{0}: Concept>`), or one \
             that takes its address (`&value`)",
            ty.to_string()
        )),
    }
}

/// Picks the function that a call to `base` really invokes.
/// `label` is how the user wrote the name (it is only used in error messages).
/// Returns the symbol to call, its return type and the arguments (integer literals adapted
/// to the parameter they fill).
fn pick_overload(
    syms: &Symbols,
    base: &str,
    label: &str,
    ret: CarlaType,
    args: Vec<Expr>,
) -> Result<(String, CarlaType, Vec<Expr>), String> {
    no_opaque(label, &args)?;
    let all = syms.overloads_of(base);

    match all.len() {
        0 => {
            let args = match syms.lookup(base) {
                Some(ExternFunction(_, params) | UnfoldFunction(_, params)) => check_args(label, &Signature::new(params, false), args)?,
                _ => args,
            };
            return Ok((base.to_string(), ret, args));
        }
        1 => {
            syms.check_denied(&all[0].symbol, label)?;
            let args = check_args(label, &all[0].sig, args)?;
            return Ok((all[0].symbol.clone(), all[0].ret.clone(), args));
        }
        _ => {}
    }

    let given = args
        .iter()
        .map(|a| a.ty().to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let candidates = |list: &[&Overload]| {
        list.iter()
            .map(|o| format!("  {}", describe_overload(label, o)))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let scored: Vec<(u32, &Overload)> = all
        .iter()
        .filter_map(|o| overload_cost(o, &args).map(|c| (c, o)))
        .collect();

    let Some(best) = scored.iter().map(|(c, _)| *c).min() else {
        let every: Vec<&Overload> = all.iter().collect();
        return Err(format!(
            "no overload of `{label}` accepts ({given}) (there is no implicit conversion; \
             use `as`). Candidates:\n{}",
            candidates(&every)
        ));
    };

    let winners: Vec<&Overload> = scored
        .iter()
        .filter(|(c, _)| *c == best)
        .map(|(_, o)| *o)
        .collect();

    if winners.len() > 1 {
        return Err(format!(
            "the call `{label}({given})` is ambiguous (use `as` to choose). Candidates:\n{}",
            candidates(&winners)
        ));
    }

    let chosen = winners[0];
    syms.check_denied(&chosen.symbol, label)?;

    let args = args
        .into_iter()
        .enumerate()
        .map(|(i, a)| match chosen.sig.fixed.get(i) {
            Some(param) => adapt(a, param),
            None => Ok(a),
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok((chosen.symbol.clone(), chosen.ret.clone(), args))
}

// ---------------------------------------------------------------------------------------------
// Variadic calls
//
// A function whose last parameter is `[]T` / `[]any` takes any number (zero included) of extra
// arguments. At the call site they are packed into the tuple the parameter really is:
//
//   []T    ->  |ulong, T*|                       count, pointer to the list of T
//   []any  ->  |ulong, string*, generic_ptr|     count, pointer to the type names, pointer to
//                                                the values
//
// Everything lives on the CALLER's stack (a temporary slot that lasts until the end of the
// statement), so nothing is allocated and nothing has to be freed.
//
// Layout of the lists:
//   * `[]T`:   n values of `T`, one after the other (stride = sizeof(T)).
//   * `[]any`: n `string`s with the type name of each value (`int`, `byte*`, `string`, ...) and
//              n slots of 8 bytes, one per value, in the same order. A pointer or a 64-bit
//              integer is stored as it is, a smaller integer is widened to 64 bits (sign- or
//              zero-extended by its own signedness), a float is widened to `float64` and anything bigger (a `string`, a tuple)
//              is stored as a POINTER to a copy of it. So `list[i]` is at `8 * i`.
// ---------------------------------------------------------------------------------------------

thread_local! {
    /// function name (the same one pushed into `Symbols`) -> (fixed parameters, variadic kind)
    static VARIADICS: RefCell<HashMap<String, (usize, Variadic)>> = RefCell::new(HashMap::new());
}

/// Tells the call parser how the function `name` takes its arguments.
///
/// Call it where a function is declared, with the same `name` it pushes into `Symbols`
/// (the mangled `abi::extension_symbol(..)` name for extended functions) and its parsed
/// parameters: `register_signature(&name, &lambda.args)`. A function without a variadic
/// parameter clears any previous entry, so calling it for every function is fine.
pub fn register_signature(name: &str, params: &[Arg]) {
    let variadic = params.last().and_then(|a| a.variadic.clone());
    let fixed: usize = params
        .iter()
        .filter(|a| a.variadic.is_none())
        .map(|a| a.ids.len())
        .sum();

    VARIADICS.with(|v| {
        let mut v = v.borrow_mut();
        match variadic {
            Some(kind) => {
                v.insert(name.to_string(), (fixed, kind));
            }
            None => {
                v.remove(name);
            }
        }
    });
}

fn variadic_signature(name: &str) -> Option<(usize, Variadic)> {
    VARIADICS.with(|v| v.borrow().get(name).cloned())
}

fn tuple_of(items: Vec<CarlaType>) -> CarlaType {
    CarlaType {
        tuple: items.into(),
        ..Default::default()
    }
}

fn count_of(n: usize, syms: &Symbols) -> Result<Expr, String> {
    Ok(Expr::Integer(n as i128, builtin(syms, DEFAULT_COUNT)?))
}

/// Packs `items` (a tuple of type `list_ty`) into a stack slot and yields its address.
fn stack_list(items: Vec<Expr>, list_ty: CarlaType, ptr_ty: CarlaType) -> Expr {
    Expr::TempRef(Box::new(Expr::Pack(items, list_ty)), ptr_ty)
}

/// The extra arguments of a call to a variadic function become its last argument.
/// Functions that aren't variadic are left alone.
fn pack_variadic(syms: &Symbols, id: &str, mut args: Vec<Expr>) -> Result<Vec<Expr>, String> {
    let Some((fixed, kind)) = variadic_signature(id) else {
        return Ok(args);
    };

    if args.len() < fixed {
        return Err(format!(
            "`{id}` takes at least {fixed} argument(s) before its variadic part, found {}",
            args.len()
        ));
    }

    let extra = args.split_off(fixed);

    let packed = match kind {
        Variadic::Typed(elem) => pack_typed(syms, id, &elem, extra)?,
        Variadic::Any => pack_any(syms, id, extra)?,
    };

    args.push(packed);
    Ok(args)
}

/// `[]T`: every extra argument has to be exactly a `T` (same rule as an assignment: integer
/// literals adapt to `T`, `nil` goes into a pointer, anything else needs `as`).
fn pack_typed(
    syms: &Symbols,
    id: &str,
    elem: &CarlaType,
    extra: Vec<Expr>,
) -> Result<Expr, String> {
    if !elem.dim.is_empty() || is_void(elem) {
        return Err(format!(
            "`{id}`: `[]{}` isn't a valid variadic parameter (the element can't be `void` or an array)",
            elem.to_string()
        ));
    }

    let header = CarlaType::variadic_of(elem, syms)?;
    let n = extra.len();

    let mut items = Vec::with_capacity(n);
    for (i, value) in extra.into_iter().enumerate() {
        let value = adapt(value, elem)?;

        let nil_in_ptr = matches!(value, Expr::Nil) && is_ptr(elem);
        let (want, got) = (elem.to_string(), value.ty().to_string());

        if !elem.is_same(&value.ty()) && !nil_in_ptr {
            return Err(format!(
                "variadic argument {} of `{id}` must be a `{want}`, found `{got}` \
                 (no implicit conversion; use `as`)",
                i + 1
            ));
        }

        items.push(value);
    }

    let list = if n == 0 {
        Expr::Nil
    } else {
        stack_list(items, tuple_of(vec![elem.clone(); n]), elem.pointer_to())
    };

    Ok(Expr::Pack(vec![count_of(n, syms)?, list], header))
}

/// `[]any`: accepts every value, and remembers the type of each one by name.
fn pack_any(syms: &Symbols, id: &str, extra: Vec<Expr>) -> Result<Expr, String> {
    let header = CarlaType::variadic_dyn(syms)?;
    let n = extra.len();

    if n == 0 {
        return Ok(Expr::Pack(
            vec![count_of(0, syms)?, Expr::Nil, Expr::Nil],
            header,
        ));
    }

    let string_ty = builtin(syms, DEFAULT_STRING)?;

    let mut names = Vec::with_capacity(n);
    let mut slots = Vec::with_capacity(n);
    let mut slot_tys = Vec::with_capacity(n);

    for (i, value) in extra.into_iter().enumerate() {
        if matches!(value, Expr::Nil) {
            return Err(format!(
                "variadic argument {} of `{id}` is a bare `nil`, which has no type for `[]any` \
                 (cast it, e.g. `nil as byte*`)",
                i + 1
            ));
        }

        let mut value = value;
        let mut ty = value.ty();
        // what prints a value doesn't know the types of the program: it gets the number
        if is_named_bits(&ty) {
            ty = reg::int_type(syms, ty.enum_def().map_or_else(|| ty.layout_def().map_or(8, |l| l.bits), |e| e.bits), false)?;
            value = Expr::Cast(Box::new(value), ty.clone());
        }
        if is_void(&ty) || !ty.dim.is_empty() {
            return Err(format!(
                "variadic argument {} of `{id}` is a `{}`, which can't go in a `[]any`",
                i + 1,
                ty.to_string()
            ));
        }

        names.push(type_name(syms, &ty)?);

        let (slot, slot_ty) = any_slot(syms, value)?;
        slots.push(slot);
        slot_tys.push(slot_ty);
    }

    let names_list = stack_list(
        names,
        tuple_of(vec![string_ty.clone(); n]),
        string_ty.pointer_to(),
    );
    let values_list = stack_list(slots, tuple_of(slot_tys), CarlaType::from_basic("generic_ptr"));

    Ok(Expr::Pack(
        vec![count_of(n, syms)?, names_list, values_list],
        header,
    ))
}

/// The 8-byte slot a value takes inside a `[]any` list (see the layout above).
fn any_slot(syms: &Symbols, value: Expr) -> Result<(Expr, CarlaType), String> {
    let ty = value.ty();
    let bits64 = |t: &CarlaType| matches!(
        morgana_of(t),
        Some(MorganaType::Integer(64)) | Some(MorganaType::UInteger(64))
    );

    // a pointer of 4 bytes (a microcontroller) is widened to `ulong`: every slot has 8
    if is_ptr(&ty) && crate::compiler::charsert::word_bits() != 64 {
        let wide = reg::int_type(syms, 64, false)?;
        return Ok((make_cast(value, wide.clone(), syms)?, wide));
    }

    if is_ptr(&ty) || bits64(&ty) {
        return Ok((value, ty));
    }

    let wide = is_wide_float(&ty) || wide_int(&ty).is_some();

    if is_int_ty(&ty) && !wide {
        let wide = reg::int_type(syms, 64, is_signed_int(&ty))?;
        return Ok((make_cast(value, wide.clone(), syms)?, wide));
    }

    if is_float_ty(&ty) && !wide {
        let wide = builtin(syms, DEFAULT_FLOAT)?;
        return Ok((make_cast(value, wide.clone(), syms)?, wide));
    }

    let slot = ty.pointer_to();
    let at = Expr::TempRef(Box::new(value), slot.clone());

    if crate::compiler::charsert::word_bits() != 64 {
        let wide = reg::int_type(syms, 64, false)?;
        return Ok((make_cast(at, wide.clone(), syms)?, wide));
    }

    Ok((at, slot))
}

/// `"<type name>"::to_string()`: the `string` that names the type of a `[]any` value. After its NUL
/// there is what `%:#` needs, if the program has one (see `builtin::pretty`).
fn type_name(syms: &Symbols, ty: &CarlaType) -> Result<Expr, String> {
    let cstrz = builtin(syms, DEFAULT_CSTRZ)?;
    let full = abi::extension_symbol(&cstrz, DEFAULT_TO_STRING);

    let Some(sym) = syms.lookup(&full) else {
        return Err(format!(
            "`[]any` needs `{}.{DEFAULT_TO_STRING}` in scope to name the type of each argument \
             (import the strings module)",
            cstrz.to_string()
        ));
    };

    let ret = symbol_ty(&full, sym)?;
    let mut name = ty.to_string();
    if syms.modules.has_pretty() {
        // one char per byte, like any literal
        let shape = pretty::describe(ty);
        name = format!("{name}\0{shape}").bytes().map(char::from).collect();
    }
    let receiver = self_ref(Expr::String(name, cstrz), true)?;

    let label = format!("c_strz.{DEFAULT_TO_STRING}");
    let (full, ret, _) = pick_overload(syms, &full, &label, ret, vec![])?;

    Ok(Expr::Call(full, vec![receiver], ret))
}

/// `T { v0, v1, ... }` for tuples and arrays. The number of values has to match the type
/// exactly, and each value must be exactly the type of its slot (same rule as a variadic
/// argument: integer literals adapt, `nil` goes into a pointer, anything else needs `as`).
/// An inner `{ ... }` without a type name takes the type of its slot, so
/// `.[.[int8; 2]; 2] { { 0, 1 }, { 2, 3 } }` works.
/// Can a field of `width` bits be one of these?
pub fn is_unsigned(ty: &CarlaType, width: u32) -> bool {
    matches!(morgana_of(ty), Some(MorganaType::UInteger(bits @ ..=64)) if bits as u32 >= width) && !is_named_bits(ty)
}

/// Can it be a whole register of a peripheral?
pub fn is_register_int(ty: &CarlaType) -> bool {
    matches!(morgana_of(ty), Some(MorganaType::Integer(..=64) | MorganaType::UInteger(..=64)))
}

fn build_constructor(
    syms: &mut Symbols,
    ty: &CarlaType,
    body: &[Context],
) -> Result<Expr, String> {
    if ty.layout_def().is_some() {
        return bits::build(syms, ty, body, None);
    }
    let Some(shape) = ty.shape() else {
        return Err(format!(
            "`{}` can't be built with `{{ ... }}`: only tuples and arrays can",
            ty.to_string()
        ));
    };

    if shape.len() == ANY_DIM {
        return Err(format!(
            "`{}` has no fixed size, so it can't be built; use a number (e.g. `.[int32; 3]`)",
            ty.to_string()
        ));
    }

    // `{ :: }`: only allocates, without initial values
    if matches!(body, [Common(t)] if t.kind == DoubleColon) {
        return Ok(Expr::Uninit(ty.as_tuple()));
    }

    let parts = split_commas(body)?;
    let (expected, found) = (shape.len(), parts.len() as i128);

    if found != expected {
        let kind = if found > expected { "too many" } else { "too few" };
        return Err(format!(
            "{kind} values for `{}`: expected {expected}, found {found}",
            ty.to_string()
        ));
    }

    let mut items = Vec::with_capacity(parts.len());

    for (i, &part) in parts.iter().enumerate() {
        let elem = shape.elem(i);

        let value = if let [Block(Brace, inner)] = part {
            build_constructor(syms, elem, inner.as_slice())?
        } else {
            let mut sub = ContextIterator::new(part, 0);
            let value = Parser::new(syms, &mut sub).expr(0)?;
            if sub.remaining() > 0 {
                return Err(format!(
                    "unexpected tokens after value {} of `{}`",
                    i + 1,
                    ty.to_string()
                ));
            }
            value
        };

        let value = adapt(value, elem)?;
        let nil_in_ptr = matches!(value, Expr::Nil) && is_ptr(elem);
        // a nested array value is a tuple too (see `as_tuple`)
        let (want, got) = (elem.as_tuple().to_string(), value.ty().to_string());

        if !elem.is_same(&value.ty()) && !same_shape(&value.ty(), elem) && !nil_in_ptr {
            return Err(format!(
                "value {} of `{}` must be a `{want}`, found `{got}` \
                 (no implicit conversion; use `as`)",
                i + 1,
                ty.to_string()
            ));
        }

        items.push(value);
    }

    // arrays are packed as tuples: `.[int32; 3]` -> `|int32, int32, int32|`
    Ok(Expr::Pack(items, ty.as_tuple()))
}

/// Splits the body of a `{ ... }` on top-level commas. A trailing comma is allowed;
/// an empty value (`{ 1,, 2 }`, `{ , }`) is an error.
fn split_commas(body: &[Context]) -> Result<Vec<&[Context]>, String> {
    let mut parts = Vec::new();
    let mut start = 0;

    for (i, c) in body.iter().enumerate() {
        if matches!(c, Common(t) if t.kind == Comma) {
            if i == start {
                return Err("empty value in `{ ... }`: found ',' with nothing before it".into());
            }
            parts.push(&body[start..i]);
            start = i + 1;
        }
    }

    if start < body.len() {
        parts.push(&body[start..]);
    }

    Ok(parts)
}

pub fn starts_with(kind: &TokenKind) -> bool {
    matches!(
        kind,
        Identifier(_)
            | Keyword(Syscall)
            | Keyword(AsmKw)
            | Keyword(Atomic)
            | Keyword(Thread)
            | Keyword(Panic)
            | Keyword(NoPanic)
            | Keyword(Reg)
            | Keyword(RegOk)
            | Keyword(FnKw)
            | Keyword(If)
            | DoubleColon
            | Dot
            | Bool(_)
            | BitOperator(AND | OR)
            | And
            | Integer(_)
            | Hexa(_)
            | TokenKind::BinaryLiteral(..)
            | Octal(_)
            | Float(..)
            | TokenKind::Big(_)
            | Str(_)
            | MathOperator(Minus)
            | Bang
            | Nil
    )
}

struct Parser<'a, 'c> {
    syms: &'a mut Symbols,
    it: &'a mut ContextIterator<'c>,
    /// This is the left side of an assignment: a write-only field can be there.
    place: bool,
}

impl<'a, 'c> Parser<'a, 'c> {
    fn new(syms: &'a mut Symbols, it: &'a mut ContextIterator<'c>) -> Self {
        Self { syms, it, place: false }
    }

    fn at(&mut self, kind: &TokenKind) -> bool {
        matches!(self.it.peek(), Some(Common(tk)) if tk.kind == *kind)
    }

    fn at_bracket(&mut self) -> bool {
        matches!(self.it.peek(), Some(Block(Bracket, _)))
    }

    fn peek_binary_op(&mut self) -> Option<(BinOp, u8, u8)> {
        match self.it.peek() {
            Some(Common(tk)) => BinOp::from_token(&tk.kind),
            _ => None,
        }
    }

    fn sizeof(&mut self) -> Result<Expr, String> {
        let err = "Expected a type between parentheses after `sizeof`, e.g. `sizeof(int)`";

        let Some(Block(Paren, ctx)) = self.it.next() else {
            return Err(err.into());
        };

        let mut sub = ContextIterator::new(ctx.as_slice(), 0);
        let Some(Common(first)) = sub.next() else {
            return Err(err.into());
        };

        let Node::InternalType(ty) = types::work(first, self.syms, &mut sub)? else {
            return Err(err.into());
        };

        if sub.remaining() > 0 {
            return Err("leftover tokens inside `sizeof(...)`".into());
        }

        size_value(&ty, self.syms)
    }

    fn next_token(&mut self) -> Option<&'c Token> {
        match self.it.next() {
            Some(Common(tk)) => Some(tk),
            _ => None,
        }
    }

    fn next_identifier(&mut self) -> Option<&'c str> {
        match &self.next_token()?.kind {
            Identifier(id) => Some(id.as_str()),
            _ => None,
        }
    }

    fn expr(&mut self, min_bp: u8) -> Result<Expr, String> {
        let head = match self.it.next() {
            None => return Err("incomplete expression".into()),
            Some(Block(Paren, inner)) => self.group(inner)?,
            Some(Common(tk)) => self.prefix(tk)?,
            Some(_) => return Err("unexpected block at the start of an expression".into()),
        };
        self.continue_expr(head, min_bp)
    }

    fn continue_expr(&mut self, head: Expr, min_bp: u8) -> Result<Expr, String> {
        let lhs = self.postfix(head)?;
        if matches!(lhs, Expr::RegSlice(..)) {
            return Err(BARE_SLICE.into());
        }
        self.climb(lhs, min_bp)
    }

    fn group(&mut self, inner: &[Context]) -> Result<Expr, String> {
        let mut sub = ContextIterator::new(inner, 0);
        let value = Parser::new(self.syms, &mut sub).expr(0)?;
        if sub.remaining() > 0 {
            return Err("leftover tokens inside the parentheses".into());
        }
        Ok(value)
    }

    fn climb(&mut self, mut lhs: Expr, min_bp: u8) -> Result<Expr, String> {
        loop {
            if self.at(&Keyword(As)) {
                if bp::CAST < min_bp {
                    break;
                }
                self.it.next();
                lhs = self.cast(lhs)?;
                lhs = self.postfix(lhs)?;
                continue;
            }

            let Some((op, left, right)) = self.peek_binary_op() else {
                break;
            };
            if left < min_bp {
                break;
            }
            self.it.next();
            let rhs = self.expr(right)?;
            lhs = make_binary(op, lhs, rhs, self.syms)?;

            if op.is_comparison()
                && matches!(self.peek_binary_op(), Some((next, _, _)) if next.is_comparison())
            {
                return Err("comparison operators can't be chained (use `a < b && b < c`)".into());
            }
        }
        Ok(lhs)
    }

    fn cast(&mut self, value: Expr) -> Result<Expr, String> {
        let Some(first) = self.next_token() else {
            return Err("Expected a type after `as`".into());
        };
        let target = types::parse_path(first, self.syms, self.it)?;
        make_cast(value, target, self.syms)
    }

    /// Postfix:
    ///   `value.*`              reads the value behind a pointer
    ///   `value[i]`             reads element `i` (same as `(value + i).*`)
    ///   `value.function(args)` calls an extended function, passing `&value` as `self`
    ///   `value::function(args)` like `.`, but it also accepts a temporary as the receiver
    ///                           (`"text"::print()`): `self` is a pointer to a temporary slot
    ///                           that lives until the end of the statement, never the value itself
    fn postfix(&mut self, mut lhs: Expr) -> Result<Expr, String> {
        loop {
            if self.at(&Dot) {
                self.it.next();

                if self.at(&MathOperator(MathOp::Star)) {
                    self.it.next();
                    lhs = match lhs {
                        Expr::RegSlice(r, s, t) => Expr::RegSliceGet(r, s, t),
                        Expr::RegSliceGet(r, s, t) if r.is_whole_lane(&s) => {
                            Expr::RegSliceGet(r, s, t)
                        }
                        // what the register has now, for a `let` that isn't another name of it
                        place @ (Expr::Reg(..) | Expr::Live(..)) => {
                            let ty = place.ty();
                            Expr::Cast(Box::new(place), ty)
                        }
                        other => match bits::pointed(&other) {
                            Some(register) => register,
                            None => make_deref(other)?,
                        },
                    };
                    continue;
                }

                let Some(member) = self.next_identifier() else {
                    return Err("Expected a function name or `*` after '.'".into());
                };
                // `port.open()` and `self.ready`, by the pointer. Its own functions come first
                let own = abi::extension_symbol(&lhs.ty(), member);
                if self.syms.lookup(&own).is_none() {
                    if let Some(register) = bits::pointed(&lhs) {
                        lhs = register;
                    } else if let (true, Some((ptr, _))) = (matches!(self.it.peek(), Some(Block(Paren, _))), bits::block_of(&lhs)) {
                        lhs = make_deref(ptr)?;
                    }
                }
                if !matches!(self.it.peek(), Some(Block(Paren, _))) {
                    if let Some((ptr, block)) = bits::block_of(&lhs) {
                        let register = block.wanted(member, &ptr)?;
                        let index = match register.many {
                            Some(_) if self.at_bracket() => {
                                let Some(Block(_, inner)) = self.it.next() else { unreachable!() };
                                Some(self.group(inner)?)
                            }
                            _ => None,
                        };
                        lhs = bits::register(ptr, register, index, self.syms)?;
                        continue;
                    }
                    if let Some(found) = bits::access(&lhs, member, self.syms)? {
                        if found.field.mode == bits::Mode::Wo && matches!(lhs, Expr::Reg(..) | Expr::Live(..)) && !self.place {
                            return Err(format!("the field `{member}` is write-only (`wo`)"));
                        }
                        let ty = found.field.ty.clone();
                        lhs = Expr::Bits(Box::new(found), ty);
                        continue;
                    }
                }
                let owner = lhs.ty();
                lhs = self.extended_call(&owner, Some(lhs), member, false)?;
                continue;
            }

            if self.at(&DoubleColon) {
                self.it.next();

                let Some(member) = self.next_identifier() else {
                    return Err(
                        "Expected a function name after `::` (e.g. `\"text\"::print()`)".into(),
                    );
                };
                let owner = lhs.ty();
                lhs = self.extended_call(&owner, Some(lhs), member, true)?;
                continue;
            }

            if self.at(&Arrow) {
                self.it.next();
                let index = match self.next_token().map(|tk| &tk.kind) {
                    Some(Integer(i)) => *i,
                    _ => return Err("Expected a field number after `->` (e.g. `p -> 0`)".into()),
                };
                lhs = make_field_ptr(lhs, index, self.syms)?;
                continue;
            }

            if self.at_bracket() {
                let Some(Block(_, inner)) = self.it.next() else {
                    unreachable!("at_bracket just saw a block");
                };
                let index = self.group(inner)?;
                lhs = make_index(lhs, index, self.syms)?;
                continue;
            }

            break;
        }
        Ok(lhs)
    }

    fn prefix(&mut self, token: &Token) -> Result<Expr, String> {
        match &token.kind {
            Keyword(Syscall) => self.syscall(),
            Keyword(AsmKw) => self.asm(),
            Keyword(Atomic) => self.atomic(),
            Keyword(Thread) => self.thread(),
            Keyword(Panic) => self.panic(token),
            Keyword(NoPanic) => self.no_panic(),
            Keyword(Reg) => self.reg(false),
            Keyword(RegOk) => self.reg(true),

            DoubleColon => self.fn_address(),
            Keyword(FnKw) => self.fn_call(),
            Keyword(If) => conditional::value(self.syms, self.it),

            MathOperator(Minus) => make_unary(UnOp::Neg, self.expr(bp::PREFIX)?),
            Bang => make_unary(UnOp::Not, self.expr(bp::PREFIX)?),
            BitOperator(AND) => self.address_of(),
            And => self.address_of_temp(),

            // `|int32, bool| { 12, false }`
            BitOperator(OR) => {
                let Node::InternalType(ty) = types::work(token, self.syms, self.it)? else {
                    unreachable!("types::work always returns an InternalType");
                };
                self.constructor(ty)
            }

            Integer(i) | Hexa(i) | Octal(i) | TokenKind::BinaryLiteral(i, _) => {
                int_literal(*i, self.syms)
            }
            TokenKind::Big(v) => big_literal(v.clone(), self.syms),
            Bool(b) => Ok(Expr::Boolean(*b, builtin(self.syms, DEFAULT_BOOL)?)),
            Str(s) => {
                let text = Expr::String(s.clone(), builtin(self.syms, DEFAULT_CSTRZ)?);
                Ok(self.joined(text))
            }
            Nil => Ok(Expr::Nil),
            Float(v, text) => float_literal(*v, text, 64, &builtin(self.syms, DEFAULT_FLOAT)?),

            Identifier(id) => self.identifier(token, id),

            Dot => {
                // `.[int32; 2] { 1, 2 }`: an array type, so the type parser owns the `.`
                if self.at_bracket() {
                    let Node::InternalType(ty) = types::work(token, self.syms, self.it)? else {
                        unreachable!("types::work always returns an InternalType");
                    };
                    return self.constructor(ty);
                }

                match self.it.next() {
                    Some(Block(Paren, inner)) => self.group(inner),
                    Some(Common(Token { kind: Identifier(name), .. })) => Ok(Expr::Name(name.clone())),
                    _ => Err("Expected `(` or `[` after `.` at the start of an expression (e.g. `.(1 + 3) * 2` or `.[int32; 2] { 1, 2 }`)".into()),
                }
            }

            _ => Err(format!(
                "unsupported token in expression: {:?}",
                token.kind
            )),
        }
    }

    fn constructor(&mut self, ty: CarlaType) -> Result<Expr, String> {
        let Some(Block(Brace, body)) = self.it.next() else {
            return Err(format!(
                "`{0}` is a type, not a value; build it with `{0} {{ ... }}`",
                ty.to_string()
            ));
        };

        build_constructor(self.syms, &ty, body.as_slice())
    }

    fn address_of(&mut self) -> Result<Expr, String> {
        let head = match self.it.next() {
            None => return Err("Expected a value after `&` (pointer operator)".into()),
            Some(Block(Paren, inner)) => self.group(inner)?,
            Some(Common(tk)) => match &tk.kind {
                Identifier(id) if id != "sizeof" && self.syms.member(id).is_none() && self.extension_owner_of(id).is_none() && self.syms.constant(id).is_none() => {
                    let (name, label) = self.resolve_name(id)?;
                                if !matches!(self.it.peek(), Some(Block(Paren, _))) {
                        match self.syms.lookup(&name) {
                            Some(Variable(_, _, true) | ExternFunction(..)) => {
                                return Ok(Expr::Pointer(name, CarlaType::untyped_ptr()))
                            }
                            Some(UnfoldFunction(..)) => {
                                return Err(format!(
                                    "can't take `&{label}`: `unfold` functions have no address"
                                ))
                            }
                            _ => {}
                        }
                    }
                    self.named_value(tk, &name, &label)?
                }
                _ => self.prefix(tk)?,
            },
            Some(_) => return Err("unexpected block after `&`".into()),
        };

        match self.postfix(head)? {
            Expr::Var(name, ty) if ty.is_opaque() => Ok(opaque_address(Expr::Var(name, ty))),
            Expr::Var(name, ty) => Ok(Expr::Pointer(name, ty.pointer_to())),
            Expr::Deref(ptr, _) if !points_into_temp(&ptr) => Ok(*ptr),
            Expr::RegSlice(..) => Err(BARE_SLICE.into()),
            Expr::Live(ptr, ..) => Ok(*ptr),
            place @ Expr::Reg(..) if place.ty().layout_def().is_some() => {
                bits::address(&place, self.syms)?.ok_or_else(|| "it has no address".into())
            }
            other => Err(format!(
                "`&` can't take the address of a temporary value of type `{}`; use `&&`",
                other.ty().to_string()
            )),
        }
    }

    fn address_of_temp(&mut self) -> Result<Expr, String> {
        match self.expr(bp::PREFIX)? {
            Expr::Var(name, _) => Err(format!(
                "`{name}` is a variable, not a temporary value; use `&{name}`"
            )),
            Expr::Deref(ptr, _) if points_into_temp(&ptr) => Ok(*ptr),
            Expr::Deref(..) => Err("this value isn't a temporary; use `&`".into()),
            value => {
                let ty = value.ty();
                if is_void(&ty) {
                    return Err("can't take the address of a `void` value".into());
                }
                if ty.is_opaque() {
                    return Ok(opaque_address(value));
                }
                Ok(Expr::TempRef(Box::new(value), ty.pointer_to()))
            }
        }
    }

    fn fn_address(&mut self) -> Result<Expr, String> {
        let err = "Expected a function name after `::` (e.g. `::print` or `::string.print`)";
        let Some(token) = self.next_token() else {
            return Err(err.into());
        };

        let Identifier(id) = &token.kind else {
            return Err(err.into());
        };

        if let Some(owner) = self.extension_owner_of(id) {
            let full = abi::extension_symbol(&owner, id);
            let label = format!("{}.{id}", owner.to_string());
            return self.fn_ref_to(&label, &full);
        };

        let (name, label) = self.resolve_name(id)?;
        if let Some(found) = concept_fn::address(&name, &label, self.it, self.syms) {
            let (symbol, ret) = found?;
            check_fn_ref_target(&label, &ret)?;
            return Ok(Expr::Pointer(symbol, builtin(self.syms, DEFAULT_FN_REF)?));
        }
        let Some(sym) = self.syms.lookup(&name) else {
            return Err(format!("unknown symbol: '{label}'"));
        };

        if matches!(sym, BType(_) | TypeAlias(_)) {
            let owner = self.type_of(token, &name, &label)?;
            return self.type_fn_address(owner);
        }

        self.fn_ref_to(&label, &name)
    }

    fn type_fn_address(&mut self, owner: CarlaType) -> Result<Expr, String> {
        let err = || {
            format!(
                "Expected `::{0}.function` to take the address of an extended function of `{0}`",
                owner.to_string()
            )
        };

        let Some(dot) = self.next_token() else {
            return Err(err());
        };
        if dot.kind != Dot {
            return Err(err());
        }
        let Some(member) = self.next_identifier() else {
            return Err(err());
        };

        let full = abi::extension_symbol(&owner, member);
        if self.syms.lookup(&full).is_none() {
            return Err(format!(
                "`{}` has no extended function `{member}` ({full})",
                owner.to_string()
            ));
        }

        let label = format!("{}.{member}", owner.to_string());
        self.fn_ref_to(&label, &full)
    }

    fn fn_ref_to(&self, label: &str, name: &str) -> Result<Expr, String> {
        if !self.syms.concept_fns_of(name).is_empty() && self.syms.overloads_of(name).is_empty() {
            return Err(format!(
                "can't take `::{label}`: it has type parameters, so it also needs a table (`::{label}<T>`, where \
                 `T` is one, and `@vtable(T)`)"
            ));
        }
        let overloads = self.syms.overloads_of(name);
        let name = match overloads.len() {
            0 => name.to_string(),
            1 => overloads[0].symbol.clone(),
            n => {
                return Err(format!(
                    "can't take `::{label}`: it has {n} overloads and the address of an \
                     overloaded function is ambiguous"
                ))
            }
        };
        let name = name.as_str();

        let Some(sym) = self.syms.lookup(name) else {
            return Err(format!("unknown symbol: '{label}'"));
        };

        match sym {
            // an `unfold` is a function that comes later: Norn writes one for each function of the file
            Variable(_, _, true) | ExternFunction(..) | UnfoldFunction(..) => {}
            _ => return Err(format!("can't take `::{label}`: '{label}' isn't a function")),
        }

        self.syms.check_denied(name, label)?;
        let ret = symbol_ty(name, sym)?;
        check_fn_ref_target(label, &ret)?;

        let ty = builtin(self.syms, DEFAULT_FN_REF)?;
        Ok(Expr::Pointer(name.to_string(), ty))
    }

    fn fn_call(&mut self) -> Result<Expr, String> {
        let err = "Expected a `fn_ref` variable after `fn` (e.g. `fn callback(...)`)";
        let Some(raw) = self.next_identifier() else {
            return Err(err.into());
        };
        let (callee, id) = match self.syms.member(raw).cloned() {
            Some(member) => (field_value(Expr::Var(member.pointer, member.ty), member.index, self.syms)?, raw.to_string()),
            None => {
                let (name, id) = self.resolve_name(raw)?;
                let callee = match self.syms.lookup(&name) {
                    None => return Err(format!("unknown symbol: '{id}'")),
                    Some(Variable(Some(t), _, false)) => Expr::Var(name.clone(), (**t).clone()),
                    Some(Variable(None, _, false)) => return Err(format!("variable '{id}' doesn't have a type yet")),
                    Some(_) => return Err(err.into()),
                };
                (callee, id)
            }
        };
        let id = id.as_str();

        if !is_fn_ref(&callee.ty()) {
            return Err(format!(
                "`fn {id}(...)` needs a `{DEFAULT_FN_REF}`, but '{id}' is a `{}` \
                 (get one with `::name`)",
                callee.ty().to_string()
            ));
        }

        let args = self.arguments(&format!("fn {id}"))?;
        no_opaque(&format!("fn {id}"), &args)?;
        // `fn f(1) as int`: a `fn_ref` doesn't say what its function gives, and who calls it does
        let ret = if self.at(&Keyword(As)) {
            self.it.next();
            let Some(token) = self.next_token() else {
                return Err(format!("expected the type of what `fn {id}(...)` gives after the `as`"));
            };
            match types::work(token, self.syms, self.it)? {
                Node::InternalType(ty) => ty,
                _ => return Err(format!("expected the type of what `fn {id}(...)` gives after the `as`")),
            }
        } else {
            builtin(self.syms, DEFAULT_VOID)?
        };
        Ok(Expr::CallIndirect(Box::new(callee), args, ret))
    }

    fn extension_owner_of(&self, id: &str) -> Option<CarlaType> {
        let variable = variable_name(id);
        if [id, &variable].iter().any(|n| matches!(self.syms.lookup(n), Some(Variable(_, _, false)))) {
            return None;
        }

        let owner = self.syms.extending()?.clone();
        let full = abi::extension_symbol(&owner, id);

        match self.syms.lookup(&full) {
            Some(Variable(_, _, true) | ExternFunction(..) | UnfoldFunction(..)) => Some(owner),
            _ => None,
        }
    }

    fn identifier(&mut self, token: &Token, id: &str) -> Result<Expr, String> {
        if id == "sizeof" {
            return self.sizeof();
        }

        // `@typeinfo(T)`, `@note(T, 0, "id")`, ...: see `compiler::builtin`
        if id.starts_with('@') {
            if let Some(run) = crate::compiler::builtin::value(id) {
                let Some(Block(Paren, body)) = self.it.next() else {
                    return Err(format!("`{id}` needs its arguments between parentheses: `{id}(...)`"));
                };
                let args = crate::compiler::builtin::Args::new(id, body.as_slice())?;
                return run(&args, self.syms).map_err(|e| format!("{id}: {e}"));
            }

            if crate::compiler::builtin::ty(id).is_some() {
                return Err(format!("`{id}(...)` is a type, not a value (use it where a type goes)"));
            }
        }

        if let Some(place) = self.member(id) {
            return place;
        }

        if self.syms.type_var(id).is_some() {
            let owner = types::parse_path(token, self.syms, self.it)?;
            return self.type_call(owner);
        }

        if let Some(owner) = self.extension_owner_of(id) {
            return self.extended_call(&owner, None, id, false);
        }

        if let Some(value) = self.syms.constant(id) {
            return Ok(self.joined(value));
        }

        let (name, label) = self.resolve_name(id)?;
        self.named_value(token, &name, &label)
    }

    /// A name of `@destruct(pointer)`: the member itself. With a `(` after it, it's the function with that name.
    fn member(&mut self, id: &str) -> Option<Result<Expr, String>> {
        let member = self.syms.member(id)?.clone();
        if matches!(self.it.peek(), Some(Block(Paren, _))) {
            return None;
        }
        Some(field_value(Expr::Var(member.pointer, member.ty), member.index, self.syms))
    }

    /// `"text" end "text"`: a text next to a constant that is also one. (Norn joins the literals.)
    fn joined(&mut self, value: Expr) -> Expr {
        let Expr::String(mut text, ty) = value else {
            return value;
        };
        while let Some(Common(token)) = self.it.peek() {
            let next = match &token.kind {
                Str(next) => next.clone(),
                Identifier(id) => match self.syms.constant(id) {
                    Some(Expr::String(next, _)) => next,
                    _ => break,
                },
                _ => break,
            };
            text.push_str(&next);
            self.it.next();
        }
        Expr::String(text, ty)
    }

    fn resolve_name(&mut self, id: &str) -> Result<(String, String), String> {
        if let Some((name, label)) = namespace::read_path(id, self.syms, self.it)? {
            return Ok((self.syms.real_name(&name), label));
        }
        let name = self.syms.resolve(id).unwrap_or_else(|| id.to_string());
        Ok((name, id.to_string()))
    }

    fn type_of(&mut self, token: &Token, name: &str, label: &str) -> Result<CarlaType, String> {
        if name == label {
            return types::parse_path(token, self.syms, self.it);
        }
        CarlaType::of_symbol(name.to_string(), self.syms)
            .ok_or_else(|| format!("type '{label}' isn't registered in Symbols"))
    }

    fn named_value(&mut self, token: &Token, name: &str, label: &str) -> Result<Expr, String> {
        let Some(sym) = self.syms.lookup(name) else {
            if let Some(why) = self.syms.ambiguity(label) {
                return Err(why);
            }
            if let Some(file) = self.syms.modules.hidden(name) {
                return Err(private(label, file));
            }
            return Err(format!("unknown symbol: '{label}'"));
        };

        if let Const(value, file, our) = sym {
            if !our && *file != self.syms.modules.file() {
                return Err(private(label, scanner::file_path(*file)));
            }
            let value = (**value).clone();
            return Ok(self.joined(value));
        }

        if matches!(sym, BType(_) | TypeAlias(_)) {
            let owner = self.type_of(token, name, label)?;
            return self.type_call(owner);
        }

        let is_call = match sym {
            Variable(_, _, func) => *func,
            ExternFunction(..) | UnfoldFunction(..) => true,
            _ => return Err(format!("{label} isn't a valid identifier")),
        };
        let ty = symbol_ty(label, sym)?;

        if is_call {
            self.call(name, label, ty)
        } else {
            Ok(Expr::Var(name.to_string(), ty))
        }
    }

    fn type_call(&mut self, owner: CarlaType) -> Result<Expr, String> {

        if matches!(self.it.peek(), Some(Block(Brace, _))) {
            return self.constructor(owner);
        }

        let err = || {
            format!(
                "`{0}` is a type, not a value; use `{0}.function(...)`",
                owner.to_string()
            )
        };

        let Some(dot) = self.next_token() else {
            return Err(err());
        };
        if dot.kind != Dot {
            return Err(err());
        }
        let Some(member) = self.next_identifier() else {
            return Err(err());
        };
        if owner.enum_def().is_some() && !matches!(self.it.peek(), Some(Block(Paren, _))) {
            return adapt(Expr::Name(member.into()), &owner);
        }

        self.extended_call(&owner, None, member, false)
    }

    fn extended_call(
        &mut self,
        owner: &CarlaType,
        receiver: Option<Expr>,
        member: &str,
        by_temp: bool,
    ) -> Result<Expr, String> {
        if owner.is_opaque() {
            let this = receiver.map(|r| self_ref(r, by_temp)).transpose()?;
            let args = self.arguments(member)?;
            return concept_fn::method_call(owner, this, member, args, self.syms);
        }

        let mut full = abi::extension_symbol(owner, member);

        let mut generic = None;
        let mut tried = None;
        if self.syms.lookup(&full).is_none() {
            if let Some(g) = generic_array(owner) {
                let alt = abi::extension_symbol(&g, member);
                if self.syms.lookup(&alt).is_some() {
                    full = alt;
                    generic = Some(g);
                } else {
                    tried = Some(alt);
                }
            }
        }

        let Some(sym) = self.syms.lookup(&full) else {
            let also = tried
                .map(|alt| format!(", nor the generic array form {alt}"))
                .unwrap_or_default();
            return Err(format!(
                "`{}` has no extended function `{member}` ({full}{also})",
                owner.to_string()
            ));
        };

        if !matches!(
            sym,
            Variable(_, _, true) | ExternFunction(..) | UnfoldFunction(..)
        ) {
            return Err(format!("`{full}` isn't a function"));
        }

        let ret = symbol_ty(&full, sym)?;
        let mut args = self.arguments(&full)?;

        let label = format!("{}.{member}", owner.to_string());
        // a method with type parameters: its `self` is one more argument
        if !self.syms.concept_fns_of(&full).is_empty() {
            let mut all = args.clone();
            if let Some(receiver) = &receiver {
                all.insert(0, self_ref(receiver.clone(), by_temp)?);
            }
            if let Some(call) = concept_fn::call(&full, &label, &all, self.syms) {
                return call;
            }
        }
        // `other(self, 1)`, or `Point.other(&p, 1)`: a method called as a function, with its `self` (and the
        // length, for an array of any size) written by who calls it
        let by_hand = match (&receiver, self.syms.overloads_of(&full).first()) {
            (None, Some(o)) if o.takes_self => 1 + (owner.dim.first() == Some(&ANY_DIM)) as usize,
            (None, Some(_)) => (owner.dim.first() == Some(&ANY_DIM)) as usize,
            _ => 0,
        };
        if args.len() < by_hand {
            return Err(format!("`{label}` needs its `self`: `value.{member}(...)`, or `{label}(&value, ...)`"));
        }
        let own: Vec<Expr> = args.drain(..by_hand).collect();
        if let (Some(this), true) = (own.first(), by_hand > (owner.dim.first() == Some(&ANY_DIM)) as usize) {
            let want = owner.pointer_to();
            if arg_cost(this, &want).is_none() {
                return Err(format!("the `self` of `{label}` has to be a `{}`, and it's a `{}`", want.to_string(), this.ty().to_string()));
            }
        }
        let (full, ret, args) = pick_overload(self.syms, &full, &label, ret, args)?;

        let mut args = pack_variadic(self.syms, &full, args)?;
        args.splice(0..0, own);

        if let Some(receiver) = receiver {
            let this = match bits::address(&receiver, self.syms)? {
                Some(at) => at,
                None => self_ref(receiver, by_temp)?,
            };
            let this = match &generic {
                Some(g) => make_cast(this, g.pointer_to(), self.syms)?,
                None => this,
            };
            args.insert(0, this);

            if generic.is_some() || owner.dim.first() == Some(&ANY_DIM) {
                args.insert(1, array_len(self.syms, owner)?);
            }
        }

        Ok(Expr::Call(full, args, ret))
    }

    fn call(&mut self, name: &str, label: &str, ret: CarlaType) -> Result<Expr, String> {
        let args = self.arguments(label)?;
        if let Some(call) = concept_fn::call(name, label, &args, self.syms) {
            return call;
        }
        let (name, ret, args) = pick_overload(self.syms, name, label, ret, args)?;
        let args = pack_variadic(self.syms, &name, args)?;
        Ok(Expr::Call(name, args, ret))
    }

    fn arguments(&mut self, id: &str) -> Result<Vec<Expr>, String> {
        Ok(self.arguments_and_name(id, false)?.0)
    }

    /// The arguments of a call and, if it is `named` and the last one is a dot and a name (`.monotonic`), that name.
    fn arguments_and_name(&mut self, id: &str, named: bool) -> Result<(Vec<Expr>, Option<String>), String> {
        let err = format!("Invalid {id} call");
        let Some(Block(Paren, ctx)) = self.it.next() else {
            return Err(err);
        };

        let mut args = vec![];
        let mut sub = ContextIterator::new(ctx.as_slice(), 0);
        while sub.remaining() > 0 {
            if let [Common(dot), Common(name), rest @ ..] = &ctx.as_slice()[sub.position()..] {
                if let (true, Dot, Identifier(name)) = (named, &dot.kind, &name.kind) {
                    if !rest.is_empty() {
                        return Err(format!("`.{name}` has to be the last argument of `{id}`"));
                    }
                    return Ok((args, Some(name.clone())));
                }
            }
            args.push(Parser::new(self.syms, &mut sub).expr(0)?);
            match sub.next() {
                None => break,
                Some(Common(t)) if matches!(t.kind, Comma) => {}
                _ => return Err(err),
            }
        }
        Ok((args, None))
    }

    /// `reg[...]` / `reg_ok[...]`, see the `reg` module.
    ///
    /// The arguments are read straight from the tokens (not as expressions): `ax` is a register
    /// name, not a variable.
    fn reg(&mut self, probe: bool) -> Result<Expr, String> {
           let kw = if probe { "reg_ok" } else { "reg" };

           let Some(Block(Bracket, ctx)) = self.it.next() else {
               return Err(format!(
                   "Expected `[...]` after `{kw}`, e.g. `{kw}[reg, ax, 64]`, `{kw}[io, 0x24]` or `{kw}[vreg, xmm0, 128, u32, 2]`"
               ));
           };

           let named = bits::type_in_location(self.syms, ctx.as_slice()).map_err(|e| format!("`{kw}[...]`: {e}"))?;
           let size = named.as_ref().map(|(ty, ..)| Integer(ty.layout_def().map_or(8, |l| l.bits as i128)));
           let mut plain: Vec<Context> = vec![];
           if let (Some((_, from, to)), Some(size)) = (&named, size) {
               let Common(token) = &ctx[*from] else { unreachable!() };
               plain.extend_from_slice(&ctx[..*from]);
               plain.push(Common(Token { kind: size, ..token.clone() }));
               plain.extend_from_slice(&ctx[*to..]);
           }

           if named.is_none() {
               plain.extend_from_slice(ctx.as_slice());
           }
           let mut address = None;
           if matches!(plain.first(), Some(Common(t)) if t.kind == Identifier("mem".into())) {
               let end = plain.iter().skip(2).position(|c| matches!(c, Common(t) if t.kind == Comma)).map_or(plain.len(), |n| n + 2);
               let single = matches!(plain.get(2..end), Some([Common(t)]) if reg::number(&t.kind).is_some());
               if let (false, Some(at), Some(Common(comma))) = (single, plain.get(2..end).filter(|a| !a.is_empty()), plain.get(1)) {
                   let value = self.group(at).map_err(|e| format!("`{kw}[...]`: the address: {e}"))?;
                   // the rest is read as with any other address
                   let shown = literal_int(&value).unwrap_or(0);
                   if literal_int(&value).is_none() {
                       address = Some(value);
                   }
                   let token = Common(Token { kind: Integer(shown), ..comma.clone() });
                   plain.splice(2..end, [token]);
               }
           }

           let mut sub = ContextIterator::new(&plain, 0);
           let mut toks: Vec<&TokenKind> = vec![];
           while let Some(c) = sub.next() {
               match c {
                   Common(tk) => toks.push(&tk.kind),
                   _ => {
                       return Err(format!(
                           "`{kw}[...]` only takes names, numbers, `,` and `..`"
                       ))
                   }
               }
           }

           let raw = reg::parse_args(&toks).map_err(|e| format!("`{kw}[...]`: {e}"))?;
           let checked = reg::validate(&raw);

           if probe {
               let bool_ty = builtin(self.syms, DEFAULT_BOOL)?;
               return Ok(Expr::Boolean(checked.is_ok(), bool_ty));
           }

           let (l, slice) = checked.map_err(|e| format!("`reg[...]`: {e}"))?;
           let block = named.as_ref().is_some_and(|(ty, ..)| ty.block_def().is_some());
           if block && (!l.is_mem() || l.access != reg::Access::Rw || slice.is_some()) {
               return Err("`reg[...]`: a peripheral is only `reg[mem, address, T]`".into());
           }
           if let Some(at) = address {
               if slice.is_some() {
                   return Err("`reg[..., lo..hi]` needs an address that is a number: with one of run time, use a type with fields (`reg[8] { ... }`)".into());
               }
               let ty = match named {
                   Some((ty, ..)) => ty,
                   None => reg::int_type(self.syms, l.bits, true)?,
               };
               return bits::at_address(at, &ty, l.access, self.syms).map_err(|e| format!("`reg[...]`: {e}"));
           }
           if let Some((ty, ..)) = named {
               if slice.is_some() || l.is_vreg() {
                   return Err("`reg[...]`: a type with fields is for a whole register, that isn't a `vreg`".into());
               }
               if let (true, reg::Space::Mem(at)) = (block, &l.space) {
                   let at = Expr::Integer(*at as i128, builtin(self.syms, "uint")?);
                   return Ok(Expr::Cast(Box::new(at), ty.pointer_to()));
               }
               return Ok(Expr::Reg(l, ty));
           }
           match slice {
               None => {
                   let ty = reg::int_type(self.syms, l.bits, true)?;
                   Ok(Expr::Reg(l, ty))
               }
               Some(s) => {
                    let whole_lane = l.lane.is_some() && raw.range.is_none();

                    let ty = match (&l.lane, raw.range) {
                        (Some(lane), None) => lane.ty.value_type(self.syms)?,
                        _ => reg::int_type(self.syms, slice_value_bits(&l, &s), false)?,
                    };

                    if whole_lane {
                        Ok(Expr::RegSliceGet(l, s, ty))   // already a value
                    } else {
                        Ok(Expr::RegSlice(l, s, ty))      // bit slice: needs `.*` or `= 0b...`
                    }
                }
           }
       }

    fn syscall(&mut self) -> Result<Expr, String> {
        let err = "Expected a hexadecimal syscall number after `syscall` (e.g. `syscall 0x01(...)`)";
        let Some(Hexa(n)) = self.next_token().map(|tk| &tk.kind) else {
            return Err(err.into());
        };
        let n = u64::try_from(*n).map_err(|_| format!("invalid syscall number: {n}"))?;

        let args = self.arguments(&format!("syscall {n:#x}"))?;
        no_opaque("syscall!", &args)?;
        let ret = builtin(self.syms, DEFAULT_SYSCALL_RET)?;
        Ok(Expr::Syscall(n, args, ret))
    }

    /// `asm!("text", "more text", operands...)`: instructions of the machine, as they are written. An operand is
    /// `in(R) value`, `out(R) place`, `inout(R) place`, or `out(R) type`, that is the value of the `asm!`. `R` is a register,
    /// or `reg` / `vreg` for any one that is free; `{0}` in the text is the first operand. `clobber(R, ...)` is
    /// for the other registers that the text changes.
    fn asm(&mut self) -> Result<Expr, String> {
        const HOW: &str = "`asm!` expects its text and then its operands, e.g. `asm!(\"add {0}, {1}\", inout(reg) x, in(reg) y)`";
        let Some(Block(Paren, ctx)) = self.it.next() else {
            return Err(HOW.into());
        };
        let mut sub = ContextIterator::new(ctx.as_slice(), 0);
        let mut inner = Parser::new(self.syms, &mut sub);
        let mut asm = Asm { text: String::new(), parts: vec![], clobbers: vec![], args: vec![] };
        let mut ret = None;
        let mut texts = 0;

        while inner.it.remaining() > 0 {
            let Some(Common(token)) = inner.it.next() else {
                return Err(HOW.into());
            };
            let text = match &token.kind {
                Str(s) => Some(s.clone()),
                Identifier(id) if !matches!(inner.it.peek(), Some(Block(Paren, _))) => match inner.syms.constant(id) {
                    Some(Expr::String(s, _)) => Some(s),
                    _ => None,
                },
                _ => None,
            };
            if let Some(text) = text {
                if !asm.parts.is_empty() || !asm.clobbers.is_empty() {
                    return Err("the text of an `asm!` comes before its operands".into());
                }
                let ty = builtin(inner.syms, DEFAULT_CSTRZ)?;
                let Expr::String(text, _) = inner.joined(Expr::String(text, ty)) else { unreachable!() };
                if texts > 0 {
                    asm.text.push('\n');
                }
                asm.text.push_str(&text);
                texts += 1;
            } else if let Identifier(kind) = &token.kind {
                if texts == 0 {
                    return Err(HOW.into());
                }
                inner.asm_operand(kind, &mut asm, &mut ret)?;
            } else {
                return Err(HOW.into());
            }
            match inner.it.next() {
                None => break,
                Some(Common(t)) if matches!(t.kind, Comma) => {}
                _ => return Err("Expected `,` between the parts of an `asm!`".into()),
            }
        }
        if texts == 0 {
            return Err(HOW.into());
        }
        check_asm_text(&asm.text, asm.parts.len())?;
        let ty = match ret {
            Some(ty) => ty,
            None => builtin(self.syms, "void")?,
        };
        Ok(Expr::Asm(Box::new(asm), ty))
    }

    fn asm_operand(&mut self, kind: &str, asm: &mut Asm<Expr>, ret: &mut Option<CarlaType>) -> Result<(), String> {
        let (goes_in, comes_out) = match kind {
            "in" => (true, false),
            "out" => (false, true),
            "inout" => (true, true),
            "clobber" => (false, false),
            _ => return Err(format!("an operand of an `asm!` is in, out, inout or clobber, not `{kind}`")),
        };
        let Some(Block(Paren, names)) = self.it.next() else {
            return Err(format!("Expected a register after `{kind}`, e.g. `{kind}(rax)`"));
        };
        let mut regs = vec![];
        for (i, name) in names.as_slice().iter().enumerate() {
            match name {
                Common(t) if i % 2 == 1 && matches!(t.kind, Comma) => {}
                Common(t) if i % 2 == 0 => match &t.kind {
                    Identifier(name) => regs.push(name.clone()),
                    Keyword(Reg) => regs.push("reg".into()),
                    _ => return Err(format!("`{kind}(...)` expects the name of a register")),
                },
                _ => return Err(format!("`{kind}(...)` expects the name of a register")),
            }
        }
        if !goes_in && !comes_out {
            if regs.is_empty() || regs.iter().any(|r| r == "reg" || r == "vreg") {
                return Err("`clobber(...)` expects the registers that the text changes, e.g. `clobber(rax, rdx)`".into());
            }
            asm.clobbers.extend(regs);
            return Ok(());
        }
        let [reg] = regs.as_slice() else {
            return Err(format!("`{kind}(...)` expects one register, or `reg` for any one that is free"));
        };

        let (ty, value, place) = if !comes_out {
            let value = self.expr(0)?;
            let ty = value.ty();
            asm.args.push(value);
            (ty, Some(asm.args.len() - 1), None)
        } else {
            let missing = || format!("Expected where the value goes after `{kind}({reg})`: a variable, `p.*` or, in an `out`, a type");
            let Some(Common(token)) = self.it.next() else {
                return Err(missing());
            };
            let variable = match &token.kind {
                Identifier(id) => matches!(self.syms.lookup(&self.syms.resolve(id).unwrap_or_else(|| id.clone())), Some(Variable(..))),
                Dot => !self.at_bracket(),
                _ => false,
            };
            if !variable {
                if goes_in {
                    return Err(format!("`inout({reg})` expects a place that has a value: a variable or `p.*`"));
                }
                let Node::InternalType(ty) = types::work(token, self.syms, self.it).map_err(|_| missing())? else {
                    return Err(missing());
                };
                if ret.is_some() {
                    return Err("an `asm!` has only one value: put the others in variables (`out(rdx) high`)".into());
                }
                *ret = Some(ty.clone());
                (ty, None, Some(AsmPlace::Value))
            } else {
                let head = self.prefix(token)?;
                let target = self.postfix(head)?;
                let ty = target.ty();
                if goes_in && has_side_effects(&target) {
                    return Err(format!("the place of an `inout({reg})` is read and written: it can't have a call"));
                }
                let value = goes_in.then(|| {
                    asm.args.push(target.clone());
                    asm.args.len() - 1
                });
                let place = match target {
                    Expr::Var(name, _) => AsmPlace::Var(name),
                    Expr::Deref(address, _) => {
                        asm.args.push(*address);
                        AsmPlace::At(asm.args.len() - 1)
                    }
                    _ => return Err(missing()),
                };
                (ty, value, Some(place))
            }
        };
        let fits = !ty.is_opaque()
            && (is_ptr(&ty)
                || matches!(
                    ty.to_morgana(),
                    MorganaType::Integer(..=64) | MorganaType::UInteger(..=64) | MorganaType::Float(32 | 64)
                ));
        if !fits {
            return Err(format!(
                "`{kind}({reg})` takes an integer of up to 64 bits, a pointer, a float32 or a float64, not `{}`",
                ty.to_string()
            ));
        }
        asm.parts.push(AsmPart { reg: reg.clone(), ty, value, place });
        Ok(())
    }

    fn operation(&mut self, of: &str) -> Result<String, String> {
        match self.next_token().map(|tk| &tk.kind) {
            Some(Identifier(op)) => Ok(op.clone()),
            _ => Err(format!("Expected the name of an operation after `{of}` (e.g. `{of} {}(...)`)", if of == "atomic!" { "add" } else { "start" })),
        }
    }

    /// `atomic! add(p, v)`: the other threads never see it half done. `p` points to an integer of up to
    /// 64 bits or to a pointer, and what was there comes back (except in `store`, `fence` and `pause`).
    /// The last argument can be the order of the memory around it, `.seq_cst` if there is none.
    fn atomic(&mut self) -> Result<Expr, String> {
        let op = self.operation("atomic!")?;
        let label = format!("atomic! {op}");
        let count = match op.as_str() {
            "fence" | "pause" => 0,
            "load" => 1,
            "store" | "swap" | "add" | "sub" | "and" | "or" | "xor" => 2,
            "cas" => 3,
            _ => {
                return Err(format!(
                    "there is no `{label}`: it can be load, store, swap, add, sub, and, or, xor, cas, fence or pause"
                ))
            }
        };
        let (args, order) = self.arguments_and_name(&label, true)?;
        let machine = match order {
            None => format!("atomic {op}"),
            Some(order) => {
                let orders: &[&str] = match op.as_str() {
                    "pause" => &[],
                    "fence" => &["acquire", "release", "acq_rel", "seq_cst"],
                    "load" => &["monotonic", "acquire", "seq_cst"],
                    "store" => &["monotonic", "release", "seq_cst"],
                    _ => &["monotonic", "acquire", "release", "acq_rel", "seq_cst"],
                };
                if orders.is_empty() {
                    return Err(format!("`{label}` has no order, got `.{order}`"));
                }
                if !orders.contains(&order.as_str()) {
                    return Err(format!("`{label}` can't be `.{order}`: it can be .{}", orders.join(", .")));
                }
                format!("atomic {op} {order}")
            }
        };
        if args.len() != count {
            return Err(format!("`{label}` expects {count} arguments, got {}", args.len()));
        }
        let void = builtin(self.syms, "void")?;
        if count == 0 {
            return Ok(Expr::Machine(machine, None, vec![], void));
        }

        let inside = make_deref(args[0].clone())
            .map_err(|_| format!("`{label}` expects a pointer to the value, got `{}`", args[0].ty().to_string()))?
            .ty();
        if !(is_ptr(&inside) || matches!(inside.to_morgana(), MorganaType::Integer(..=64) | MorganaType::UInteger(..=64))) {
            return Err(format!(
                "`{label}` works on an integer of up to 64 bits or on a pointer, not on `{}`",
                inside.to_string()
            ));
        }
        let mut args = args.into_iter();
        let mut all = vec![args.next().unwrap()];
        for a in args {
            all.push(adapt(a, &inside).map_err(|e| format!("`{label}`: {e}"))?);
        }
        let ret = if op == "store" { void } else { inside.clone() };
        Ok(Expr::Machine(machine, Some(inside), all, ret))
    }

    /// `panic!("text")`: the program ends here, unless a `nopanic!` function is on the way.
    /// `nopanic!(f(x))`: a `|T, bool|`, with what the call gives and if it got to its end. One that gives nothing is
    /// only the `bool`.
    fn no_panic(&mut self) -> Result<Expr, String> {
        let mut args = self.arguments("nopanic!")?;
        let err = "`nopanic!(...)` expects one call of a function of Carla, as in `nopanic!(read(n))`";
        let (Some(call), true) = (args.pop(), args.is_empty()) else {
            return Err(err.into());
        };
        let Expr::Call(name, ..) = &call else { return Err(err.into()) };
        if matches!(self.syms.lookup(name), Some(ExternFunction(..))) || call.ty().is_opaque() {
            return Err(err.into());
        }
        let ok = builtin(self.syms, "bool")?;
        let ty = match is_void(&call.ty()) {
            true => ok,
            false => CarlaType { tuple: vec![call.ty(), ok].into(), ..Default::default() },
        };
        Ok(Expr::NoPanic(Box::new(call), ty))
    }

    fn panic(&mut self, token: &Token) -> Result<Expr, String> {
        let mut args = self.arguments("panic!")?;
        if args.len() != 1 {
            return Err("`panic!` expects one text, that says why".into());
        }
        let text = builtin(self.syms, DEFAULT_CSTRZ)?;
        let why = args.remove(0);
        if why.ty().to_string() != text.to_string() {
            return Err(format!("`panic!` expects a `c_strz`, got `{}`", why.ty().to_string()));
        }

        let path = std::path::Path::new(scanner::file_path(token.file));
        let short = match std::env::current_dir().ok().and_then(|d| path.strip_prefix(d).ok()) {
            Some(inside) => inside.to_path_buf(),
            // of a library, only the name: where it's installed is nobody's business
            None if path.is_absolute() => path.file_name().unwrap_or_default().into(),
            None => path.to_path_buf(),
        };
        let place = format!("{}:{}:{}", short.display(), token.line, token.column);
        let void = builtin(self.syms, "void")?;
        Ok(Expr::Machine(panic::RAISE.into(), None, vec![why, Expr::String(place, text)], void))
    }

    /// `thread! start(function, argument, top of the stack, flags, address of the id)` and
    /// `thread! end(stack, size)`: only on Linux, and for the library `threads`.
    fn thread(&mut self) -> Result<Expr, String> {
        let op = self.operation("thread!")?;
        let label = format!("thread! {op}");
        let (count, ret) = match op.as_str() {
            "start" => (5, DEFAULT_SYSCALL_RET),
            "end" => (2, "void"),
            _ => return Err(format!("there is no `{label}`: it can be start or end")),
        };
        let args = self.arguments(&label)?;
        if args.len() != count {
            return Err(format!("`{label}` expects {count} arguments, got {}", args.len()));
        }
        let ret = builtin(self.syms, ret)?;
        Ok(Expr::Machine(label.replace('!', ""), None, args, ret))
    }
}

pub fn parse_postfix(
    lhs: Expr,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Expr, String> {
    Parser::new(syms, it).postfix(lhs)
}

pub fn parse_call(
    id: &str,
    ret: CarlaType,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Expr, String> {
    // `id` may come raw (`f`, inside a namespace) or already resolved (`__carla_abi_ns_..`)
    let name = syms.resolve(id).unwrap_or_else(|| id.to_string());
    let label = abi::display_name(id);
    Parser::new(syms, it).call(&name, &label, ret)
}

pub fn parse(syms: &mut Symbols, iterator: &mut ContextIterator<'_>) -> Result<Compiled, String> {
    let expr = Parser::new(syms, iterator).expr(0)?;
    Ok(Compiled::from_expr(expr))
}

/// The value of a `const`, adapted to its type if it says one.
pub fn constant_value(
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
    ty: Option<&CarlaType>,
) -> Result<Expr, String> {
    let value = Parser::new(syms, it).expr(0)?;
    let Some(ty) = ty else {
        return Ok(value);
    };

    let value = adapt(value, ty)?;
    if value.ty().to_string() != ty.to_string() {
        return Err(format!(
            "the value is a `{}`, not a `{}` (no implicit conversion; use `as`)",
            value.ty().to_string(),
            ty.to_string()
        ));
    }
    Ok(value)
}

impl Symbols {
    /// The value of the constant `id`, seen from here. A local name hides one of the file.
    pub fn constant(&self, id: &str) -> Option<Expr> {
        if self.is_local_name(id) {
            return match self.lookup(id) {
                Some(Const(value, ..)) => Some((**value).clone()),
                _ => None,
            };
        }
        if self.is_local_name(&variable_name(id)) {
            return None;
        }
        self.modules.constant(id).cloned()
    }

    /// A constant as the size of an array.
    pub fn constant_size(&self, id: &str) -> Option<i128> {
        match self.constant(id) {
            Some(Expr::Integer(v, _)) => Some(v),
            _ => None,
        }
    }
}

pub fn is_number(ty: &CarlaType) -> bool {
    is_int_ty(ty) || is_float_ty(ty)
}

pub fn range_bounds(
    start: Compiled,
    end: Compiled,
    hint: Option<&CarlaType>,
) -> Result<(Compiled, Compiled, CarlaType), String> {
    let (mut a, mut b) = (start.expr().clone(), end.expr().clone());

    if let Some(h) = hint {
        a = adapt(a, h)?;
        b = adapt(b, h)?;
    }

    match (a.is_const(), b.is_const()) {
        (true, false) => a = adapt(a, &b.ty())?,
        (false, true) => b = adapt(b, &a.ty())?,
        _ => {}
    }

    let (ta, tb) = (a.ty(), b.ty());
    if !is_int_ty(&ta) || !is_int_ty(&tb) {
        return Err(format!(
            "the bounds of a range must be integers, found `{}` and `{}`",
            ta.to_string(),
            tb.to_string()
        ));
    }

    if morgana_of(&ta) != morgana_of(&tb) {
        return Err(format!(
            "mismatched range bounds: `{}` and `{}` (no implicit conversion; use `as`)",
            ta.to_string(),
            tb.to_string()
        ));
    }

    if let Some(h) = hint {
        if morgana_of(h) != morgana_of(&ta) {
            return Err(format!(
                "the range is `{}` but the loop variable is `{}`",
                ta.to_string(),
                h.to_string()
            ));
        }
    }

    let ty = hint.cloned().unwrap_or(ta);
    Ok((Compiled::from_expr(a), Compiled::from_expr(b), ty))
}

pub fn require_bool(c: &Compiled, syms: &Symbols, what: &str) -> Result<(), String> {
    let want = builtin(syms, DEFAULT_BOOL)?.to_string();
    let got = c.expr().ty().to_string();
    if got != want {
        return Err(format!(
            "{what} must be `{want}`, found `{got}` (compare explicitly, e.g. `x != 0`)"
        ));
    }
    Ok(())
}

/// Parses something that can be assigned to: a variable (`x`), `p.*` or `p[i]`.
/// It stops right after the postfix operators, so `raw + i` is NOT a place.
/// `p[i]` / `p.*` come back as `Expr::Deref(pointer, element_type)`.
pub fn parse_place(
    token: &Token,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Expr, String> {
    let mut parser = Parser::new(syms, it);
    parser.place = true;
    let head = parser.prefix(token)?;
    parser.postfix(head)
}

/// Every `{...}` of the text of an `asm!` has to be one of its operands.
fn check_asm_text(text: &str, count: usize) -> Result<(), String> {
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let from = &rest[at..];
        if from.starts_with("{{") || from.starts_with("}}") {
            rest = &from[2..];
            continue;
        }
        let end = from.find('}').filter(|_| from.starts_with('{'));
        let Some(end) = end else {
            return Err("a `{` or `}` of the text of an `asm!` is written twice: `{{`".into());
        };
        let name = from[1..end].split(':').next().unwrap_or_default();
        match name.parse::<usize>() {
            Ok(k) if k < count => {}
            Ok(k) => return Err(format!("`{{{k}}}` in the text of an `asm!` that has {count} operands: the first one is `{{0}}`, and `clobber` isn't one")),
            Err(_) => return Err(format!("`{{{name}}}` isn't an operand of the `asm!`: they are `{{0}}`, `{{1}}`... (a brace of the text is written twice)")),
        }
        rest = &from[end + 1..];
    }
    Ok(())
}

/// Calls run again when a place is read AND written (`p[f()] += 1`), so they're refused there.
pub fn has_side_effects(e: &Expr) -> bool {
    match e {
        Expr::Call(..) | Expr::NoPanic(..) | Expr::CallIndirect(..) | Expr::Syscall(..) | Expr::Machine(..) | Expr::Asm(..) | Expr::If(..) => true,
        Expr::Unary(_, x, _) | Expr::Cast(x, _) | Expr::Deref(x, _) | Expr::TempRef(x, _) => {
            has_side_effects(x)
        }
        Expr::Binary(_, l, r, _) => has_side_effects(l) || has_side_effects(r),
        Expr::Bits(b, _) => has_side_effects(&b.place),
        Expr::Live(ptr, ..) => has_side_effects(ptr),
        Expr::Pack(items, _) => items.iter().any(has_side_effects),
        _ => false,
    }
}

fn place_name(place: &Expr) -> String {
    match place {
        Expr::Var(n, _) => format!("`{}`", written_name(n)),
        _ => "this place".into(),
    }
}

/// Parses the right-hand side of an assignment to `place` (see [`parse_place`]).
///
/// * `op == None`      -> `place = <rhs>`
/// * `op == Some(op)`  -> `place <op>= <rhs>`, built as `place <op> <rhs>`, so it gets the same
///   type checks, literal adaptation and pointer arithmetic as any other expression.
///
/// The type of the final value must be exactly the type of the place.
/// What goes in some bits of a register: an integer of any type, or a bool.
pub fn slice_value(value: Expr, ty: &CarlaType, syms: &Symbols) -> Result<Expr, String> {
    let got = value.ty();
    if got.to_string() != "bool" && !is_int_ty(&got) {
        return Err(format!("the bits of a register are an integer or a `bool`, and not a `{}`", got.to_string()));
    }
    match value {
        Expr::Integer(v, _) => Ok(Expr::Integer(v, ty.clone())),
        value if got.is_same(ty) => Ok(value),
        value => make_cast(value, ty.clone(), syms),
    }
}

pub fn assignment(
    place: &Expr,
    op: Option<BinOp>,
    syms: &mut Symbols,
    it: &mut ContextIterator<'_>,
) -> Result<Compiled, String> {
    let ty = place.ty();
    let rhs = Parser::new(syms, it).expr(0)?;

    let value = match op {
        None => adapt(rhs, &ty)?,
        Some(op) => {
            if has_side_effects(place) {
                return Err(
                    "the left side of a compound assignment has a call in it, which would run \
                     twice; store the call's result in a variable first"
                        .into(),
                );
            }
            make_binary(op, place.clone(), rhs, syms)?
        }
    };

    let nil_in_ptr = matches!(value, Expr::Nil) && is_ptr(&ty);

    let (want, got) = (ty.to_string(), value.ty().to_string());
    if !ty.is_same(&value.ty()) && !nil_in_ptr {
        return Err(format!(
            "can't assign a `{got}` to {}, which is a `{want}` (no implicit conversion; use `as`)",
            place_name(place)
        ));
    }

    Ok(Compiled::from_expr(value))
}

pub fn step(place: &Expr, increment: bool, syms: &Symbols) -> Result<Compiled, String> {
    let ty = place.ty();

    if !is_number(&ty) {
        return Err(format!(
            "can't apply ++/-- to {}: `{}` isn't a number",
            place_name(place),
            ty.to_string()
        ));
    }
    if has_side_effects(place) {
        return Err(
            "the place in `++`/`--` has a call in it, which would run twice; store the call's \
             result in a variable first"
                .into(),
        );
    }

    let op = if increment { BinOp::Add } else { BinOp::Sub };
    let one = adapt(int_literal(1, syms)?, &ty)?;
    let value = make_binary(op, place.clone(), one, syms)?;
    Ok(Compiled::from_expr(value))
}

pub fn work(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let mut parser = Parser::new(syms, iterator);

    let head = parser.prefix(token)?;
    let expr = parser.continue_expr(head, 0)?;
    let compiled = Compiled::from_expr(expr);

    let mut values = vec![compiled];

    while matches!(parser.it.peek(), Some(Common(tk)) if tk.kind == Comma) {
        parser.it.next();
        let expr = parse(parser.syms, parser.it)?;
        values.push(expr);
    }

    let Some(next) = parser.it.next() else {
        return if values.len() == 1 {
            Ok(Expression(values.remove(0), true))
        } else {
            Ok(STMTReturnTuple(values))
        };
    };

    if values.len() > 1 {
        return Err("Expected end of block after tuple expression without `return`".into());
    }

    match next {
        Common(finish) if finish.kind == Semi => Ok(Expression(values.remove(0), false)),
        Common(tok) => Err(format!(
            "Expected ; or , after an expression, found {:?}",
            tok.kind
        )),
        _ => Err("Expected ; or , after an expression, found a block `(...)`/`[...]`/`{...}`".into()),
    }
}

/// What a function returns isn't lost in silence: a statement that is only a call gets a warning, and
/// `_ =` says that it's on purpose. The builtins (`@setfield(...);`) aren't functions of the program. A tuple with the note
/// `ignore:"yes"` in a member is only for who wants to go on with it, as in `add_flag("x")::needed();`: it's never lost.
/// `first` is the token it starts with. Was there something to say?
pub fn warn_unused(value: &Compiled, first: &Token) -> bool {
    if matches!(&first.kind, Identifier(id) if id.starts_with('@')) {
        return false;
    }
    let Some((name, ty)) = value.expr().ignored_call() else {
        return false;
    };
    if ty.member_by_note("ignore", "yes").is_some() {
        return false;
    }
    let ty = ty.to_string();
    super::warn(first, &format!("{name} returns a `{ty}` that nothing uses: ignore it with `_ = ...;`"));
    true
}

/// An expression that is a whole statement, or the `initial` value of the declaration before it.
pub fn statement(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
    initial: bool,
) -> Result<Node, String> {
    let node = work(token, syms, iterator)?;
    if let (Expression(value, false), false) = (&node, initial) {
        warn_unused(value, token);
    }
    Ok(node)
}

/// `_ = value;`, after the `_`: does what the value needs, and ignores it. It can also be `void`, for who
/// doesn't know what it calls: `main` returns an `int` or nothing.
pub fn ignored(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Node, String> {
    it.next(); // the `=`
    let value = parse(syms, it)?;
    match it.next() {
        None => {}
        Some(Common(tk)) if tk.kind == Semi => {}
        _ => return Err("Expected `;` after `_ = ...`".into()),
    }
    Ok(Expression(value, false))
}

/// The `if` that a declaration starts with (`let x := if ...;`), after the word. If it ends with a block,
/// the `;` is optional, as in the `if` that is a statement.
pub fn initial_if(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<Node, String> {
    let mut parser = Parser::new(syms, it);
    let head = conditional::value(parser.syms, parser.it)?;
    let end = parser.it.position();
    let value = parser.continue_expr(head, 0)?;

    match it.peek() {
        Some(Common(tk)) if tk.kind == Semi => {
            it.next();
        }
        _ => {
            let whole = it.position() == end;
            it.def(end - 1);
            let braced = matches!(it.next(), Some(Block(Brace, _)));
            if !(whole && braced) {
                return Err("Expected `;` after the value of the declaration".into());
            }
        }
    }
    Ok(Expression(Compiled::from_expr(value), false))
}

// ---------------------------------------------------------------------------------------------
// API used by `compiler::builtin` (the `@typeinfo(..)`-like builtins). Everything a builtin
// produces goes through here, so its values are plain `Expr`s this parser already understands.
// ---------------------------------------------------------------------------------------------

/// Parses `ctx` as one whole expression. Nothing is emitted: the value is only inspected.
pub fn parse_expr_in(ctx: &[Context], syms: &mut Symbols) -> Result<Expr, String> {
    let mut sub = ContextIterator::new(ctx, 0);
    let value = Parser::new(syms, &mut sub).expr(0)?;

    if sub.remaining() > 0 {
        return Err("leftover tokens after the expression".into());
    }

    Ok(value)
}

/// `a, b, c` -> `[a, b, c]` (commas inside nested blocks don't split, nor the ones of a type: `|int, byte|`).
pub fn split_args(body: &[Context]) -> Result<Vec<&[Context]>, String> {
    let (mut parts, mut start, mut deep) = (Vec::new(), 0, 0usize);
    for (i, c) in body.iter().enumerate() {
        let Common(t) = c else { continue };
        // a `|` where a type can start opens a tuple, and any other one closes it
        let begins = i == start || matches!(&body[i - 1], Common(p) if p.kind == Comma || deep > 0 && p.kind == BitOperator(OR));
        match t.kind {
            BitOperator(OR) if begins => deep += 1,
            BitOperator(OR) => deep = deep.saturating_sub(1),
            Or => deep = deep.saturating_sub(2),
            Comma if deep == 0 => {
                if i == start {
                    return Err("there is a `,` with nothing before it".into());
                }
                parts.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < body.len() {
        parts.push(&body[start..]);
    }
    Ok(parts)
}

/// (size, alignment) in bytes, the same rule `sizeof` uses.
pub fn type_layout(t: &CarlaType) -> Result<(i128, i128), String> {
    layout(t)
}

/// The size of `ty` as an `int`: a literal, except for the `T` of a function with concepts.
pub fn size_value(ty: &CarlaType, syms: &Symbols) -> Result<Expr, String> {
    if ty.is_opaque() {
        return make_cast(concept_fn::size_of(ty, syms)?, builtin(syms, DEFAULT_INT)?, syms);
    }
    int_literal(layout(ty)?.0, syms)
}

/// `ptr[index]`.
pub fn index_value(ptr: Expr, index: i128, syms: &Symbols) -> Result<Expr, String> {
    make_index(ptr, int_literal(index, syms)?, syms)
}

/// An `int` literal.
pub fn int_value(v: i128, syms: &Symbols) -> Result<Expr, String> {
    int_literal(v, syms)
}

/// A `bool` literal.
pub fn bool_value(b: bool, syms: &Symbols) -> Result<Expr, String> {
    Ok(Expr::Boolean(b, builtin(syms, DEFAULT_BOOL)?))
}

/// A `c_strz` literal, like `"text"`.
pub fn cstr_value(s: impl Into<String>, syms: &Symbols) -> Result<Expr, String> {
    Ok(Expr::String(s.into(), builtin(syms, DEFAULT_CSTRZ)?))
}

/// A `c_strz` literal with the bytes of `s`: a literal holds one char per byte (see the scanner).
pub fn bytes_value(s: &str, syms: &Symbols) -> Result<Expr, String> {
    cstr_value(s.bytes().map(char::from).collect::<String>(), syms)
}

/// `value` where a `ty` is expected: a literal takes that type, anything else stays as it is.
pub fn adapt_value(value: Expr, ty: &CarlaType) -> Result<Expr, String> {
    adapt(value, ty)
}

/// `ptr.*`
pub fn deref_value(ptr: Expr) -> Result<Expr, String> {
    make_deref(ptr)
}

/// `value as ty`.
pub fn cast_value(value: Expr, ty: &CarlaType, syms: &Symbols) -> Result<Expr, String> {
    make_cast(value, ty.clone(), syms)
}

/// An anonymous tuple value `|T0, T1, ..| { v0, v1, .. }` made of `items`.
pub fn tuple_value(items: Vec<Expr>) -> Expr {
    let ty = tuple_of(items.iter().map(Expr::ty).collect());
    Expr::Pack(items, ty)
}

/// `p -> index .*`: the field itself (an l-value), read through the pointer `ptr`.
pub fn field_value(ptr: Expr, index: usize, syms: &Symbols) -> Result<Expr, String> {
    make_deref(make_field_ptr(ptr, index as i128, syms)?)
}

/// A `ulong` literal.
pub fn ulong_value(v: i128, syms: &Symbols) -> Result<Expr, String> {
    Ok(Expr::Integer(v, builtin(syms, DEFAULT_COUNT)?))
}

/// The address of `value`, which is evaluated once: a temporary gets a slot that lasts until
/// the end of the statement.
pub fn address_value(value: Expr) -> Result<Expr, String> {
    self_ref(value, true)
}

/// `ptr as generic_ptr`.
pub fn generic_ptr_value(ptr: Expr, syms: &Symbols) -> Result<Expr, String> {
    make_cast(ptr, builtin(syms, "generic_ptr")?, syms)
}

/// `owner.name(args)`, for an extended function without `self` or overloads.
/// `None` when it isn't declared.
pub fn extension_call(owner: &str, name: &str, args: Vec<Expr>, syms: &Symbols) -> Option<Expr> {
    let full = abi::extension_symbol(&builtin(syms, owner).ok()?, name);
    let ret = symbol_ty(&full, syms.lookup(&full)?).ok()?;
    Some(Expr::Call(full, args, ret))
}

/// `reg[...];`, or the name of one, when it has fields and is the whole value. The caller goes back if it isn't.
pub fn register_alone(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Option<Expr> {
    let start = it.position();
    let mut only = true;
    while let Some(next) = it.next() {
        match next {
            Common(t) if t.kind == Semi => break,
            Common(t) if matches!(t.kind, Identifier(_) | Dot | Keyword(Reg)) => {}
            Block(Bracket, _) => {}
            _ => only = false,
        }
    }
    it.def(start);
    if !only {
        return None;
    }
    let value = Parser::new(syms, it).expr(0).ok()?;
    let fits = matches!(&value, Expr::Reg(_, ty) if ty.layout_def().is_some()) || matches!(&value, Expr::Live(..));
    match it.next() {
        Some(Common(t)) if fits && t.kind == Semi => Some(value),
        _ => None,
    }
}
