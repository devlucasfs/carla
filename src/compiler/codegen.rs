use std::collections::{HashMap, HashSet};

use crate::{
    compiler::{
        abi, node::{Deferred, Node::{
            self, Declaration, Declare, Expression, Extension, Function, Namespace, Nop, STMTDefer,
            STMTReturn, STMTReturnTuple, STMTReturnVoid, Unfoldable,
        }}, patterns::{
            assign::{Assign, Target}, binding::Binding, concept_fn, conditional::Conditional, expressions::{
                self, AsmPlace, BinOp, Compiled, Expr, Operand, Step, StepOp, UnOp, register_signature,
            }, r#extern::Extern, flow, for_loop::ForLoop, incdec::IncDec, lambda::{LambdaRunner, Modifiers}, reg::{Access, Loc, Slice}, switch::SwitchStmt, types::CarlaType, unfold::Unfold, while_loop::{RepeatLoop, WhileLoop},
        }, symbols::{
            Symbol::{ExternFunction, UnfoldFunction, Variable},
            Symbols,
        }, panic, probe, visitor, wide,
    }, morgana::{
        self, MorganaContext, MorganaExpr, MorganaGenerator,
        MorganaType::{self, Void},
    }, utils::{compiler_outputs::CompilerOutputs, uuid},
};

#[derive(Debug, Clone, Default)]
pub struct Codegen {
    pub nodes: Vec<Node>,
    pub code: String,
    pub extending: Option<CarlaType>,
    /// Where a `continue` and a `break` go, and how many of `outer_defers` are of who is around the loop.
    pub loops: Vec<(String, String, usize)>,
    pub value_to: Option<String>,
    pub ret: Option<CarlaType>,
    /// Where the nodes are, and how many there were after the list (see `Node::Lines`).
    pub lines: (Vec<probe::Loc>, usize),
    /// Label of the end of the function, where a `return;` goes.
    pub end: String,
    /// The `defer`s of this block so far, and the ones of the blocks around it.
    pub defers: Vec<Deferred>,
    pub outer_defers: Vec<Deferred>,
    /// Type of the variables that a block or a branch can give a value to (see `value_to`).
    pub dests: HashMap<String, CarlaType>,

    // Variáveis que representam localizações de registradores ou endereços de I/O.
    pub registers: HashMap<String, (Loc, Option<Slice>)>,
    /// How much of `code` has what is done after a panic (see `after_panics`).
    pub checked: usize,
    /// The function can get to its end without a value.
    pub falls: bool,
}

fn require(res: Result<(), String>) {
    if let Err(e) = res {
        CompilerOutputs::fatal(e);
    }
}

/// Can the function get to its end without a value? Then it says it, in the code of the user.
pub fn falls(ret: &CarlaType, nodes: &[Node], body: &[crate::compiler::nesting::Context], symbol: &str) -> bool {
    let falls = ret.to_morgana() != Void && !flow::leaves(nodes);
    if let (true, Some(last)) = (falls, flow::last_token(body)) {
        let name = abi::display_name(symbol.split(abi::OVERLOAD_MARK).next().unwrap_or(symbol));
        let name = crate::compiler::symbols::written_name(&name).to_string();
        // the symbol of a method doesn't say where its type ends
        let name = if name.starts_with(abi::PREFIX) { "this method".into() } else { format!("`{name}`") };
        super::patterns::warn(last, &format!("{name} can end here without a value, and then it gives zero: it has to return a `{}`", ret.to_string()));
    }
    falls
}

/// An argument is a value, and not a place: one that is changed becomes a variable of the function.
pub fn own_arguments(args: &mut [(String, MorganaType)], body: String) -> String {
    let mut own = String::new();
    for (name, ty) in args {
        if matches!(ty, MorganaType::Tuple(_)) || !body.contains(&format!("store {name} ")) {
            continue;
        }
        let given = fresh_name("g");
        own += &format!("{}\n", ir_declare(name, ty, &given));
        *name = given;
    }
    own + &body
}

fn fresh_name(prefix: &str) -> String {
    [prefix, &uuid::name_hex()].concat()
}

fn binop_name(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::Mul => "mul",
        BinOp::Div => "div",
        BinOp::Rem => "rem",
        BinOp::BitAnd => "and",
        BinOp::BitOr => "or",
        BinOp::BitNot => "not",
        BinOp::BitXor => "xor",
        BinOp::Shl => "shl",
        BinOp::Shr => "shr",
        BinOp::Eq => "eq",
        BinOp::Ne => "ne",
        BinOp::Lt => "lt",
        BinOp::Le => "le",
        BinOp::Gt => "gt",
        BinOp::Ge => "ge",
        BinOp::LogAnd => "and",
        BinOp::LogOr => "or",
    }
}

fn is_signed(t: &MorganaType) -> bool {
    !matches!(t, MorganaType::UInteger(_) | MorganaType::Ptr)
}

/// `++` / `--` of a value of type `ty`.
fn ir_step(dst: &str, increment: bool, carla: &CarlaType, value: &str) -> String {
    let ty = &carla.to_morgana();
    let one = match ty {
        MorganaType::Float(bits @ 65..) => {
            let function = expressions::wide_symbol(carla, if increment { "add" } else { "sub" });
            return format!("{dst} = call {function}({value}, {})", wide::from_f64(1.0, *bits));
        }
        MorganaType::Float(bits) => morgana::float_bits(1.0, *bits).to_string(),
        _ => "1".to_string(),
    };
    morgana::ir_operation(dst, if increment { "add" } else { "sub" }, ty, value, &one)
}

fn is_literal(v: &str) -> bool {
    let digits = v.strip_prefix('-').unwrap_or(v);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Before the reads and writes of a `volatile!`. Morgana only takes it on the ones that go through a
/// pointer; for the variables see `volatile_locals`.
const VOLATILE: &str = "volatile ";

fn volatile(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    for line in code.lines() {
        if line.starts_with("storep ") || line.starts_with("store ") {
            out += VOLATILE;
            out += line;
        } else if let Some((to, from)) = line
            .split_once(" = ")
            .filter(|(_, from)| from.starts_with("deref ") || from.starts_with("load "))
        {
            out += &format!("{to} = {VOLATILE}{from}");
        } else {
            out += line;
        }
        out.push('\n');
    }
    out
}

/// A variable only has to be in the memory if something else knows its address (`&x`): in a
/// `volatile!` it's read and written through that address. The others stay in registers.
fn volatile_locals(body: &str) -> String {
    let made = |kind: &'static str| {
        body.lines().filter_map(move |l| {
            let (name, value) = l.split_once(" = ")?;
            Some((name, value.strip_prefix(kind)?))
        })
    };
    let known: HashSet<&str> = made("ptr_to ").map(|(_, of)| of).collect();
    let types: HashMap<&str, &str> = made("alloc ")
        .filter(|(name, ty)| known.contains(name) && !ty.starts_with('{'))
        .collect();

    let mut out = String::with_capacity(body.len());
    for line in body.lines() {
        if let Some((name, value)) = line
            .strip_prefix(VOLATILE)
            .and_then(|l| l.strip_prefix("store "))
            .and_then(|l| l.split_once(' '))
        {
            match types.get(name) {
                Some(ty) => {
                    let at = fresh_name("a");
                    out += &format!("{at} = ptr_to {name}\n{VOLATILE}storep {ty} {at}, {value}\n");
                }
                None => out += &format!("store {name} {value}\n"),
            }
            continue;
        }
        if let Some((to, name)) = line.split_once(" = volatile load ") {
            match types.get(name) {
                Some(ty) => {
                    let at = fresh_name("a");
                    out += &format!("{at} = ptr_to {name}\n{to} = {VOLATILE}deref {ty} {at}\n");
                }
                None => out += &format!("{to} = load {name}\n"),
            }
            continue;
        }
        out += line;
        out.push('\n');
    }
    out
}

fn ir_declare(name: &str, ty: &MorganaType, value: &str) -> String {
    match ty {
        MorganaType::Tuple(_) => morgana::ir_move(name, value),
        _ => format!(
            "{}\n{}",
            morgana::ir_alloc(name, ty),
            morgana::ir_store(name, value)
        ),
    }
}

fn ensure_symbol(sym: &mut Symbols, id: &str, ty: &CarlaType) {
    if sym.lookup(id).is_none() {
        sym.push(id, Variable(Some(Box::new(ty.clone())), true, false));
    }
}

fn encode_literal(s: &str) -> String {
    let bytes: Vec<u8> = if s.chars().all(|c| (c as u32) <= 0xFF) {
        s.chars().map(|c| c as u8).collect()
    } else {
        s.as_bytes().to_vec()
    };

    let mut out = String::with_capacity(3 + bytes.len() * 2);
    out.push('h');
    for b in bytes {
        for digit in [b >> 4, b & 15] {
            out.push(char::from(b"0123456789abcdef"[digit as usize]));
        }
    }
    out.push_str("00"); // terminador NUL
    out
}

impl<'a> MorganaExpr<'a> {
    fn fresh(&mut self) -> String {
        ["t", &uuid::name_hex()].concat()
    }

    fn fresh_label(&mut self) -> String {
        fresh_name("L")
    }

    fn line(&mut self, s: String) {
        self.out.push_str(&s);
        self.out.push('\n');
    }

    /// Reads a location (`reg[...]` or its alias) into a new temporary of type `ty`. Morgana reads
    /// it without a sign, so a signed one is converted: `>>`, `<` and `pack` look at the type.
    fn read_location(&mut self, loc: &Loc, slice: Option<&Slice>, ty: &CarlaType) -> String {
        let read = self.fresh();
        self.line(match slice {
            Some(slice) => loc.ir_get(&read, slice),
            None => loc.ir_load(&read),
        });

        let ty = ty.to_morgana();
        if !matches!(ty, MorganaType::Integer(_)) {
            return read;
        }

        let t = self.fresh();
        self.line(format!("{t} = cast {} {read}", ty.to_string()));
        t
    }

    /// A value that goes in a tuple. `pack` looks at the sign, and the result of a comparison
    /// doesn't have the one of `bool`.
    fn as_item(&mut self, v: &str, ty: &CarlaType) -> String {
        if is_literal(v) || ty.to_string() != "bool" {
            return self.as_name(v, ty);
        }
        let t = fresh_name("c");
        self.line(format!("{t} = cast {} {v}", ty.to_morgana().to_string()));
        t
    }

    fn as_name(&mut self, v: &str, ty: &CarlaType) -> String {
        if !is_literal(v) {
            return v.to_string();
        }

        let t = fresh_name("c");
        self.line(ir_declare(&t, &ty.to_morgana(), v));
        t
    }

    fn step(&mut self, s: &Step) -> Result<(), String> {
        let (val, ty) = match &s.op {
            StepOp::Call(name, args) if concept_fn::is_copy(name) => {
                let mut parts = vec![];
                for a in args {
                    parts.push(self.value(a)?.0);
                }
                let copy = concept_fn::ir_copy(&fresh_name("k"), &parts[0], &parts[1], &parts[2]);
                self.out.push_str(&copy);
                (parts.swap_remove(0), s.ty.clone())
            }

            StepOp::Named(name) => (name.clone(), s.ty.clone()),

            StepOp::Call(name, args) | StepOp::Guarded(name, args, _) => {
                let mut parts = vec![];

                for a in args {
                    let (v, _) = self.value(a)?;
                    parts.push(v);
                }

                let ty = match self.syms.lookup(name).unwrap() {
                    Variable(Some(ty), _, _) => ty.as_ref().clone(),
                    ExternFunction(ty, _) | UnfoldFunction(ty, _) => ty.as_ref().clone(),
                    _ => todo!(),
                };

                let t = self.fresh();
                if let StepOp::Guarded(.., ok) = &s.op {
                    self.line(format!("{}{ok}", panic::CATCH));
                }

                if ty.to_morgana() == MorganaType::Void {
                    self.line(format!("call {name}({})", parts.join(", ")));
                } else {
                    self.line(format!("{t} = call {name}({})", parts.join(", ")));
                }
                if self.syms.modules.has_nopanic() && !matches!(s.op, StepOp::Guarded(..)) {
                    self.line(format!("{}{name}", panic::CALLED));
                }

                (t, s.ty.clone())
            }

            StepOp::CallIndirect(callee, args) => {
                let (target, kind) = self.value(callee)?;
                // through the table of a concept (see `concept_fn`): the arguments have to go exactly as
                // the method wants them
                let exact = kind.to_string() == "generic_ptr";

                let mut parts = vec![];

                for a in args {
                    let (v, ty) = self.value(a)?;
                    // nothing else says that the bits are a float, or that the integer is so wide
                    let named = exact || matches!(
                        ty.to_morgana(),
                        MorganaType::Float(_) | MorganaType::Integer(65..) | MorganaType::UInteger(65..)
                    );
                    parts.push(if named { self.as_name(&v, &ty) } else { v });
                }

                let t = self.fresh();

                if s.ty.to_morgana() == MorganaType::Void {
                    self.line(format!("call_indirect {target}({})", parts.join(", ")));
                } else {
                    self.line(format!(
                        "{t} = call_indirect {} {target}({})",
                        s.ty.to_morgana().to_string(),
                        parts.join(", ")
                    ));
                }

                (t, s.ty.clone())
            }

            StepOp::AddrOf(id) => {
                let ty = match self.syms.lookup(id).unwrap() {
                    Variable(Some(ty), _, _) => ty.as_ref().clone(),
                    _ => todo!(),
                };

                let t = self.fresh();
                self.line(format!("{t} = ptr_to {id}"));

                (t, ty.pointer_to())
            }

            StepOp::AddrOfTemp(op) => {
                let (v, vty) = self.value(op)?;

                let slot = fresh_name("tmp");
                self.line(ir_declare(&slot, &vty.to_morgana(), &v));

                let t = self.fresh();
                self.line(format!("{t} = ptr_to {slot}"));

                (t, s.ty.clone())
            }

            StepOp::Syscall(number, args) => {
                let mut parts = vec![number.to_string()];

                for a in args {
                    let (v, _) = self.value(a)?;
                    parts.push(v);
                }

                let t = self.fresh();
                self.line(format!("{t} = syscall {}", parts.join(", ")));

                (t, s.ty.clone())
            }

            StepOp::Machine(op, inside, args) => {
                let mut parts = vec![];
                for a in args {
                    parts.push(self.value(a)?.0);
                }
                let kind = inside.as_ref().map_or(String::new(), |t| format!(" {}", t.to_morgana().to_string()));
                let line = format!("{op}{kind} {}", parts.join(", "));

                let t = self.fresh();
                if s.ty.to_morgana() == MorganaType::Void {
                    self.line(line);
                } else {
                    self.line(format!("{t} = {line}"));
                }
                (t, s.ty.clone())
            }

            StepOp::Asm(asm) => {
                let mut args = vec![];
                for a in &asm.args {
                    args.push(self.value(a)?.0);
                }
                let hex: String = asm.text.chars().map(|c| format!("{:02x}", c as u32 as u8)).collect();
                let mut line = format!("asm h{hex}");
                let mut after = vec![];
                for p in &asm.parts {
                    let (reg, ty) = (&p.reg, p.ty.to_morgana().to_string());
                    let input = p.value.map(|v| format!(" {}", args[v]));
                    let kind = if input.is_some() { "inout" } else { "out" };
                    let input = input.unwrap_or_default();
                    match &p.place {
                        None => line += &format!(", in {reg} {ty}{input}"),
                        Some(AsmPlace::Value) => line += &format!(", give {reg} {ty}"),
                        Some(AsmPlace::At(at)) => line += &format!(", {kind} {reg} {ty}{input} {}", args[*at]),
                        // only this new one has an address: the variable can still live in a register
                        Some(AsmPlace::Var(name)) => {
                            let (slot, at, new) = (fresh_name("o"), fresh_name("a"), fresh_name("v"));
                            self.line(morgana::ir_alloc(&slot, &p.ty.to_morgana()));
                            self.line(format!("{at} = ptr_to {slot}"));
                            line += &format!(", {kind} {reg} {ty}{input} {at}");
                            after.push(format!("{new} = load {slot}"));
                            after.push(format!("store {name} {new}"));
                        }
                    }
                }
                for c in &asm.clobbers {
                    line += &format!(", clobber {c}");
                }
                let t = self.fresh();
                self.line(if s.ty.to_morgana() == MorganaType::Void { line } else { format!("{t} = {line}") });
                for l in after {
                    self.line(l);
                }
                (t, s.ty.clone())
            }

            StepOp::Cast(op, from) => {
                let (v, _) = self.value(op)?;

                if from.to_morgana() == s.ty.to_morgana() || is_literal(&v) {
                    (v, s.ty.clone())
                } else {
                    let t = self.fresh();
                    self.line(format!(
                        "{t} = cast {} {v}",
                        s.ty.to_morgana().to_string()
                    ));
                    (t, s.ty.clone())
                }
            }

            StepOp::Deref(op) => {
                let (p, _) = self.value(op)?;
                let t = self.fresh();

                self.line(format!(
                    "{t} = deref {} {p}",
                    s.ty.to_morgana().to_string()
                ));

                (t, s.ty.clone())
            }

            // A checagem de permissão de leitura (`check_load`) não é feita aqui:
            // ela acontece em `Compiled::Lazy`, que sabe se esta leitura é apenas
            // o vínculo de um `let x := reg[...]` (alias) ou uma leitura de verdade.
            StepOp::RegRead(r) => {
                let start = self.out.len();
                let t = self.read_location(r, None, &s.ty);

                self.register_steps
                    .insert(s.id, (r.clone(), None, start));

                (t, s.ty.clone())
            }

            StepOp::LiveRead(ptr, access) => {
                if *access == Access::Wo {
                    return Err("this register is write-only (`wo`): it can't be read".into());
                }
                let (p, _) = self.value(ptr)?;
                let t = self.fresh();
                self.line(format!("{t} = {VOLATILE}deref {} {p}", s.ty.to_morgana().to_string()));
                (t, s.ty.clone())
            }

            StepOp::RegSliceRead(r, slice) => {
                let start = self.out.len();
                let t = self.read_location(r, Some(slice), &s.ty);

                self.register_steps
                    .insert(s.id, (r.clone(), Some(*slice), start));

                (t, s.ty.clone())
            }

            StepOp::Binary(op, a, b) => {
                let (x, tx) = self.value(a)?;
                let (y, _) = self.value(b)?;

                let t = self.fresh();

                self.line(morgana::ir_operation(
                    &t,
                    // a `>>` keeps the sign, as the one of two literals does
                    match (op, &tx.to_morgana()) {
                        (BinOp::Shr, MorganaType::Integer(_)) => "sar",
                        _ => binop_name(*op),
                    },
                    &tx.to_morgana(),
                    &x,
                    &y,
                ));

                (t, s.ty.clone())
            }

            StepOp::Logical(op, lhs, rhs_steps, rhs) => {
                let (l, tl) = self.value(lhs)?;
                let cond = self.as_name(&l, &tl);

                let res = self.fresh();
                let skip = self.fresh_label();

                self.line(morgana::ir_alloc(&res, &s.ty.to_morgana()));
                self.line(morgana::ir_store(&res, &l));

                self.line(if *op == BinOp::LogAnd {
                    morgana::ir_jz(&cond, &skip)
                } else {
                    morgana::ir_jnz(&cond, &skip)
                });

                for st in rhs_steps {
                    self.step(st)?;
                }

                let (r, _) = self.value(rhs)?;
                self.line(morgana::ir_store(&res, &r));
                self.line(morgana::ir_label(&skip));

                (res, s.ty.clone())
            }

            // Monta uma tupla a partir dos operandos (usado pelos argumentos
            // variádicos `[]T` / `[]any`, e por qualquer `Expr::Pack`).
            StepOp::Pack(items) => {
                let irty = s.ty.to_morgana();

                let MorganaType::Tuple(expected) = &irty else {
                    return Err(format!(
                        "`{}` isn't a tuple type, so it can't be packed",
                        s.ty.to_string()
                    ));
                };

                if expected.len() != items.len() {
                    return Err(format!(
                        "packing {} value(s) into `{}`, which has {} element(s)",
                        items.len(),
                        s.ty.to_string(),
                        expected.len()
                    ));
                }

                let mut names = Vec::with_capacity(items.len());

                for (i, (item, want)) in items.iter().zip(expected).enumerate() {
                    let (v, ty) = self.value(item)?;

                    if ty.to_morgana() != *want {
                        return Err(format!(
                            "tuple element {i}: found `{}`, but `{}` expects `{}`",
                            ty.to_string(),
                            s.ty.to_string(),
                            want.to_string()
                        ));
                    }

                    names.push(self.as_item(&v, &ty));
                }

                let t = self.fresh();
                self.line(morgana::ir_pack(&t, &irty, &names));

                (t, s.ty.clone())
            }

            StepOp::Unary(op, a) => {
                let (v, ty) = self.value(a)?;
                let x = self.as_name(&v, &ty);
                let irty = s.ty.to_morgana();

                // only the sign changes
                if let MorganaType::Float(bits @ 65..) = &irty {
                    let t = self.fresh();
                    self.line(format!("{t} = xor {x}, {}", wide::sign_bit(*bits)));
                    self.vals.insert(s.id, (t, s.ty.clone()));
                    return Ok(());
                }

                // -0.0 - x, and not 0.0 - x: the second one turns 0.0 into 0.0, not into -0.0
                if let MorganaType::Float(bits) = &irty {
                    let zero = morgana::float_bits(-0.0, *bits).to_string();
                    let t = self.fresh();
                    self.line(morgana::ir_operation(&t, "sub", &irty, &zero, &x));
                    self.vals.insert(s.id, (t, s.ty.clone()));
                    return Ok(());
                }

                let (name, lhs, rhs) = match op {
                    UnOp::Neg => {
                        let zero = self.as_name("0", &s.ty);
                        (binop_name(BinOp::Sub), zero, x)
                    }
                    UnOp::Not => {
                        // `!` of a bool is "is it zero?": one that came from a cast can be any number
                        if s.ty.to_string() == "bool" {
                            let t = self.fresh();
                            self.line(morgana::ir_operation(&t, "eq", &irty, &x, "0"));
                            self.vals.insert(s.id, (t, s.ty.clone()));
                            return Ok(());
                        }
                        let mask = {
                            match &irty {
                                MorganaType::UInteger(bits) if *bits <= 64 => {
                                    // 0 = tamanho de palavra (64)
                                    let bits = if *bits == 0 { 64 } else { *bits as u32 };
                                    (u128::MAX >> (128 - bits)).to_string()
                                }
                                _ => "-1".to_string(),
                            }
                        };
                        let mask = self.as_name(&mask, &s.ty);
                        (binop_name(BinOp::BitXor), x, mask)
                    }
                };

                let t = self.fresh();
                self.line(morgana::ir_binary(&t, name, is_signed(&irty), &lhs, &rhs));

                (t, s.ty.clone())
            }

            StepOp::Room(key) => {
                let ty = match key {
                    Some(key) => concept_fn::room_type(key),
                    None => {
                        let mut ty = s.ty.clone();
                        ty.levels -= 1;
                        ty.to_morgana().to_string()
                    }
                };
                let (slot, t) = (fresh_name("room"), self.fresh());
                self.line(format!("{slot} = alloc {ty}\n{t} = ptr_to {slot}"));
                (t, s.ty.clone())
            }

            StepOp::Keep(op) => {
                let (v, ty) = self.value(op)?;
                match ty.to_morgana() {
                    // reading a tuple gives its place, so it's copied from there
                    irty @ MorganaType::Tuple(_) => {
                        let Operand::Var(name) = op else { return Err("only a variable is kept".into()) };
                        let (at, t) = (self.fresh(), self.fresh());
                        self.line(morgana::ir_addr_of(&at, name));
                        self.line(morgana::ir_deref(&t, &irty, &at));
                        (t, ty)
                    }
                    irty => {
                        let slot = fresh_name("t");
                        self.line(ir_declare(&slot, &irty, &v));
                        (slot, ty)
                    }
                }
            }

            StepOp::If(c) => {
                let Some(mut inside) = self.flow.clone() else {
                    return Err("an `if` can't be used here".into());
                };
                let place = fresh_name("t");
                inside.alloc_dest(&place, &s.ty);
                inside.conditional(self.syms, c, Some(place.clone()));
                self.out.push_str(&inside.code);

                match s.ty.to_morgana() {
                    // reading a tuple gives its place
                    MorganaType::Tuple(_) => (place, s.ty.clone()),
                    _ => {
                        let t = self.fresh();
                        self.line(format!("{t} = load {place}"));
                        (t, s.ty.clone())
                    }
                }
            }

            StepOp::Alloc => {
                let t = self.fresh();
                self.line(morgana::ir_alloc(&t, &s.ty.to_morgana()));
                (t, s.ty.clone())
            }
        };

        self.vals.insert(s.id, (val, ty));

        Ok(())
    }

    fn value(&mut self, op: &Operand) -> Result<(String, CarlaType), String> {
        match op {
            Operand::Const(e) => Ok(match e {
                Expr::Integer(i, ty) => (i.to_string(), ty.clone()),

                Expr::Big(v, ty) | Expr::WideFloat(v, ty) => (v.to_string(), ty.clone()),

                Expr::Float(v, _, ty) => match ty.to_morgana() {
                    MorganaType::Float(bits) => {
                        (morgana::float_bits(*v, bits).to_string(), ty.clone())
                    }
                    _ => return Err(format!("`{}` isn't a float type", ty.to_string())),
                },

                Expr::Boolean(b, ty) => (
                    // 1, like the result of a comparison
                    (if *b { "1" } else { "0" }).into(),
                    ty.clone(),
                ),

                Expr::Name(name) => {
                    CompilerOutputs::fatal(format!("`.{name}` is a name of which `enum`? Give it a type: `T x = .{name};` or `T.{name}`"));
                    unreachable!()
                }

                Expr::Nil => (
                    "0".into(),
                    CarlaType::from_basic("generic_ptr"),
                ),

                Expr::String(s, ty) => {
                    let t = self.fresh();
                    self.line(format!("{t} = str {}", encode_literal(s)));
                    (t, ty.clone())
                }

                _ => {
                    return Err(
                        "constante não suportada no emissor (ex.: string)".into()
                    );
                }
            }),

            Operand::Temp(id) => self
                .vals
                .get(id)
                .cloned()
                .ok_or_else(|| {
                    "temporário usado antes de ser definido".to_string()
                }),

            Operand::Var(name) => {
                let ty = match self.syms.lookup(name).unwrap() {
                    Variable(Some(ty), _, _) => ty.as_ref().clone(),
                    _ => todo!(),
                };

                if let Some((reg, slice)) = self.registers.get(name).cloned() {
                    reg.check_load()?;
                    let t = self.read_location(&reg, slice.as_ref(), &ty);
                    return Ok((t, ty));
                }

                let t = self.fresh();
                self.line(format!("{t} = load {name}"));

                Ok((t, ty))
            }
        }
    }
}

impl<'a> MorganaGenerator<Compiled> for MorganaExpr<'a> {
    fn to_morgana(&mut self, data: &Compiled) -> (String, CarlaType) {
        match data {
            Compiled::Const(expr) => {
                self.value(&Operand::Const(expr.clone())).unwrap()
            }

            Compiled::Lazy(iterator) => {
                let mut it = iterator.clone();
                let result = it.result().clone();

                self.result_register = None;

                // Não engole mais os erros dos steps: mostra a mensagem real
                // em vez de deixar o temporário sem definir e cair no unwrap.
                for step in &mut it {
                    if let Err(e) = self.step(&step) {
                        CompilerOutputs::fatal(e);
                    }
                }

                let result_id = match &result {
                    Operand::Temp(id) => Some(id.clone()),
                    _ => None,
                };

                // Toda leitura real de registrador precisa de permissão de load,
                // exceto a que está sendo apenas vinculada por `let x := reg[...]`.
                for (id, (r, _, _)) in self.register_steps.clone() {
                    if self.allow_bind && Some(&id) == result_id.as_ref() {
                        continue;
                    }

                    if let Err(e) = r.check_load() {
                        CompilerOutputs::fatal(e);
                    }
                }

                if let Some(id) = &result_id {
                    if let Some(location) = self.register_steps.get(id).cloned() {
                        self.result_register = Some(location);
                    }
                }

                self.value(&result).unwrap()
            }
        }
    }
}

impl Codegen {
    pub fn new(nodes: Vec<Node>) -> Self {
        Codegen {
            nodes,
            ..Default::default()
        }
    }

    pub fn append<T: ToString>(&mut self, data: T) {
        self.code.push_str(&data.to_string());
    }

    pub fn generate(&mut self, sym: &mut Symbols, ret: Option<CarlaType>) -> String {
        self.ret = ret.clone();

        while !self.nodes.is_empty() {
            let next = self.nodes.get(1).cloned();
            let node = self.nodes.remove(0);
            if let Node::Lines(lines) = node {
                self.lines = (lines, self.nodes.len());
                continue;
            }
            let (lines, count) = &self.lines;
            if let Some(at) = lines.get(count.wrapping_sub(self.nodes.len() + 1)) {
                probe::here(*at);
            }
            match (node, next.as_ref()) {
                (Nop, _) => {}

                (Node::Export, _) => self.emit("export"),
                (STMTDefer(expr), _) => self.defers.push(expr),

                (Declaration(decl), Some(Function(func))) => {
                    if decl._type.is_none() {
                        CompilerOutputs::fatal(
                            "You can't define a function without a return type",
                        );
                    }

                    self.nodes.remove(0);
                    if func.run == LambdaRunner::Denied {
                        continue;
                    }

                    // Ensina o parser de chamadas como esta função recebe os
                    // argumentos (quantos fixos + variádico), para que
                    // `pack_variadic` empacote os extras na tupla.
                    register_signature(&decl.identifier, &func.args);

                    let self_ty: Option<CarlaType> = if func.extension {
                        let Some(owner) = &self.extending else {
                            CompilerOutputs::fatal(
                                "`self` is only allowed in functions inside an extend block",
                            );
                            unreachable!();
                        };

                        Some(owner.pointer_to())
                    } else {
                        None
                    };

                    let mut params: Vec<(String, CarlaType)> = vec![];

                    if let Some(t) = &self_ty {
                        params.push(("self".to_string(), t.clone()));
                    }

                    for arg in &func.args {
                        for id in &arg.ids {
                            if params.iter().any(|(name, _)| name == id) {
                                CompilerOutputs::fatal(
                                    format!("Duplicated parameter '{id}'"),
                                );
                            }

                            params.push((
                                id.clone(),
                                arg.ty.as_ref().clone(),
                            ));
                        }
                    }

                    let mut args: Vec<_> = params
                        .iter()
                        .map(|(name, ty)| {
                            (name.clone(), ty.to_morgana())
                        })
                        .collect();

                    let ret_ty = decl._type.clone().unwrap().as_ref().clone();

                    let compile = |sym: &mut Symbols| {
                        sym.push_scope();

                        for (name, ty) in &params {
                            sym.push(
                                name,
                                Variable(Some(Box::new(ty.clone())), true, false),
                            );
                        }

                        let outside = sym.set_unsafe(func.modifiers.unsafe_names);
                        let runner = match &func.run {
                            LambdaRunner::Scope(ctx) => visitor::work(&ctx, sym),
                            LambdaRunner::Expr(expr) => {
                                vec![Expression(expr.clone(), true)]
                            }
                            _ => todo!(),
                        };

                        let falls = match &func.run {
                            LambdaRunner::Scope(ctx) => falls(&ret_ty, &runner, ctx, &decl.identifier),
                            _ => false,
                        };
                        let mut cgen = Codegen::new(runner);
                        cgen.falls = falls;
                        let body = cgen.function_body(sym, ret_ty, func.modifiers);
                        sym.set_unsafe(outside);

                        if matches!(&func.run, LambdaRunner::Scope(_)) {
                            sym.pop_scope();
                        }

                        sym.pop_scope();
                        body
                    };

                    let body = if probe::in_user_code() {
                        // an error in this function doesn't hide the ones of the next functions
                        let before = sym.clone();
                        match probe::attempt(|| compile(sym)) {
                            Some(body) => body,
                            None => {
                                *sym = before;
                                continue;
                            }
                        }
                    } else {
                        compile(sym)
                    };

                    let body = own_arguments(&mut args, body);

                    let ctype = decl._type.unwrap();

                    // Norn declares the functions of the top level before the first call. A method,
                    // or a function of a module, can also be called above where it is, and so can any
                    // one of two files that import each other
                    if decl.identifier.starts_with(abi::PREFIX) || sym.modules.circular() || sym.is_overload(&decl.identifier) {
                        let types = args.iter().map(|(_, ty)| ty.clone()).collect();
                        sym.forwards.push(morgana::forward(
                            ctype.to_morgana(),
                            &decl.identifier,
                            types,
                        ));
                    }

                    morgana::function(
                        self,
                        ctype.to_morgana(),
                        decl.identifier,
                        args,
                        body,
                    );
                }

                (Declaration(decl), Some(Expression(expr, _))) => {
                    let mut morg =
                        MorganaExpr::new(MorganaContext::Declaration, sym);

                    morg.registers = self.registers.clone();

                    // Aqui o resultado é o alvo de um `let x := ...`: se for
                    // `reg[...]`, é só um alias e não conta como leitura.
                    morg.allow_bind = true;

                    let expr = match &decl._type {
                        Some(want) => expressions::adapt_float(expr, want),
                        None => expr.clone(),
                    };
                    let expr = concept_fn::owned_value(&expr, morg.syms);
                    morg.flow = self.flow(&expr);
                    let (result, ty) = morg.to_morgana(&expr);

                    // Solta o empréstimo de `sym` antes de mexer nele abaixo.
                    let mut out = std::mem::take(&mut morg.out);
                    let result_register = morg.result_register.take();

                    self.nodes.remove(0);

                    let irty = ty.to_morgana();

                    if let Some(tty) = &decl._type {
                        let (x, y) = (
                            tty.as_ref().to_string(),
                            ty.to_string(),
                        );

                        if !tty.is_same(&ty) {
                            CompilerOutputs::fatal(format!(
                                "You defined {} as a {x} but was found {y}",
                                crate::compiler::symbols::written_name(&decl.identifier)
                            ));
                        }

                        ensure_symbol(sym, &decl.identifier, tty);
                    } else {
                        sym.erase(&decl.identifier);
                        sym.push(
                            &decl.identifier,
                            Variable(Some(Box::new(ty.clone())), true, false),
                        );
                    }

                    let is_register = if let Some((reg, slice, start)) =
                        result_register
                    {
                        // the read is the last step: an alias doesn't read anything
                        out.truncate(start);

                        self.registers.insert(
                            decl.identifier.clone(),
                            (reg, slice),
                        );

                        true
                    } else {
                        self.registers.remove(&decl.identifier);
                        false
                    };

                    morgana::write(self, &out);

                    if !is_register {
                        let result = self.copied(&expr, &irty, result);
                        self.emit(ir_declare(
                            &decl.identifier,
                            &irty,
                            &result,
                        ));
                    }
                }

                (Expression(expr, is_eof), _) => {
                    // the type this value is expected to have, if it is the last of a block
                    let want = match &self.value_to {
                        Some(dest) => self.dests.get(dest).cloned(),
                        None => ret.clone(),
                    };
                    let want = want.filter(|_| is_eof);
                    let expr = match &want {
                        Some(want) => expressions::adapt_float(&expr, want),
                        None => expr,
                    };
                    let expr = match is_eof && self.value_to.is_some() {
                        true => concept_fn::owned_value(&expr, sym),
                        false => expr,
                    };
                    let direct = ret
                        .as_ref()
                        .filter(|_| is_eof && self.value_to.is_none())
                        .and_then(|ret| Self::directly(ret, &expr));
                    let is_direct = direct.is_some();
                    let expr = direct.unwrap_or(expr);

                    let mut morg =
                        MorganaExpr::new(MorganaContext::Declaration, sym);

                    morg.registers = self.registers.clone();

                    morg.flow = self.flow(&expr);
                    let (result, ty) = morg.to_morgana(&expr.clone());

                    morgana::write(self, &morg.out);

                    if is_eof && ret.is_some() && self.value_to.is_none() {
                        let ret_t = ret.clone().unwrap();
                        let (x, y) = (ret_t.to_string(), ty.to_string());

                        if !ret_t.is_same(&ty) {
                            CompilerOutputs::fatal(format!(
                                "You can't return a {y}, because the expected type is {x}",
                            ));
                        }

                        // a `void` one goes on to the end of the block, which runs the defers
                        if ret_t.to_morgana() != Void {
                            let result = self.returned(&ret_t, result, is_direct);
                            self.leave(sym);
                            morgana::ret(self, &result);
                        }
                    } else if is_eof {
                        if let Some(dest) = self.value_to.clone() {
                            if let Some(want) = &want {
                                require(expressions::same_float(&ty, want));
                            }
                            match ty.to_morgana() {
                                // `store` is only for numbers: a tuple goes through its address
                                ty @ MorganaType::Tuple(_) => {
                                    let at = fresh_name("a");
                                    self.emit(morgana::ir_addr_of(&at, &dest));
                                    self.emit(morgana::ir_store_deref(&ty, &at, &result));
                                }
                                _ => self.emit(morgana::ir_store(&dest, &result)),
                            }
                        }
                    }
                }

                (Declaration(decl), _) => {
                    if let Some(tty) = &decl._type {
                        ensure_symbol(sym, &decl.identifier, tty);
                        self.emit(morgana::ir_alloc(
                            &decl.identifier,
                            &tty.to_morgana(),
                        ));
                        if tty.is_opaque() {
                            let room = Compiled::from_expr(concept_fn::room(tty, sym));
                            let (at, _) = self.eval(sym, &room);
                            self.emit(morgana::ir_store(&decl.identifier, &at));
                        }
                    }
                }

                (Node::Conditional(c), _) => {
                    let is_last = self.nodes.is_empty();

                    if is_last && self.value_to.is_some() {
                        // value of a `let x := { T -> ... }` block (or of one
                        // of its branches): store it in the destination instead
                        // of returning it from the function. `c.ty` is NOT
                        // required here: an `if` without `else` still has to
                        // forward the destination to its branch, otherwise the
                        // last expression of the branch is treated as the
                        // function's return.
                        let dest = self.value_to.clone();
                        self.conditional(sym, &c, dest);
                    } else if c.ty.as_ref().is_some_and(|t| t.to_morgana() != Void)
                        && is_last
                        && ret.is_some()
                    {
                        let ret_t = ret.clone().unwrap();
                        let ty = c.ty.clone().unwrap();

                        if !ret_t.is_same(&ty) {
                            CompilerOutputs::fatal(format!(
                                "You can't return a {}, cuz was expected {}",
                                ty.to_string(),
                                ret_t.to_string()
                            ));
                        }

                        let result = fresh_name("t");
                        self.alloc_dest(&result, &ty);
                        self.conditional(sym, &c, Some(result.clone()));

                        // a `void` one goes on to the end of the block, which runs the defers
                        if ret_t.to_morgana() != Void {
                            let result = self.returned(&ret_t, result, false);
                            self.leave(sym);
                            morgana::ret(self, &result);
                        }
                    } else {
                        self.conditional(sym, &c, None);
                    }
                }

                (Node::While(w), _) => self.while_loop(sym, &w),

                (Node::Repeat(r), _) => self.repeat_loop(sym, &r),

                (Node::Switch(s), _) => {
                    let dest = if self.nodes.is_empty() {
                        self.value_to.clone()
                    } else {
                        None
                    };

                    self.switch_stmt(sym, &s, ret.clone(), dest)
                }

                (Node::BlockDecl(decl, body), _) => {
                    if let Some(t) = &decl._type {
                        sym.push(
                            &decl.identifier,
                            Variable(Some(t.clone()), true, false),
                        );
                        self.alloc_dest(&decl.identifier, t);
                    }
                    let code = self.sub(
                        sym,
                        &body,
                        true,
                        Some(decl.identifier.clone()),
                    );
                    morgana::write(self, &code);
                }

                (Node::For(f), _) => self.for_loop(sym, &f),

                (Node::Volatile(nodes), _) => {
                    let dest = self.value_to.clone().filter(|_| self.nodes.is_empty());
                    let code = self.sub(sym, &nodes, true, dest);
                    self.append(volatile(&code));
                }

                (Node::IncDec(step), _) => self.incdec(&step),

                (Node::Assign(a), _) => self.assign(sym, &a),

                (STMTReturn(expr), _) => {
                    let expr = match &ret {
                        Some(want) => expressions::adapt_float(&expr, want),
                        None => expr,
                    };
                    let direct = ret.as_ref().and_then(|ret| Self::directly(ret, &expr));
                    let is_direct = direct.is_some();
                    let expr = direct.unwrap_or(expr);
                    let mut morg =
                        MorganaExpr::new(MorganaContext::Declaration, sym);

                    morg.registers = self.registers.clone();

                    morg.flow = self.flow(&expr);
                    let (result, ty) = morg.to_morgana(&expr.clone());

                    morgana::write(self, &morg.out);

                    let ret_t = ret.clone().unwrap();
                    let (x, y) = (ret_t.to_string(), ty.to_string());

                    if !ret_t.is_same(&ty) {
                        CompilerOutputs::fatal(format!(
                            "You can't return a {y}, because the expected type is {x}",
                        ));
                    }

                    if ret_t.to_morgana() != Void {
                        let result = self.returned(&ret_t, result, is_direct);
                        self.leave(sym);
                        morgana::ret(self, &result);
                    } else {
                        self.leave_void(sym);
                    }
                }

                (STMTReturnVoid(implicit), _) => {
                    if implicit && self.value_to.is_some() {
                        CompilerOutputs::fatal(
                            "`_` has no value, and this block needs one",
                        );
                    }

                    match &ret {
                        None => CompilerOutputs::fatal(
                            "`return` outside of a function",
                        ),
                        Some(ty) if ty.to_morgana() != Void => {
                            CompilerOutputs::fatal(format!(
                                "`{}` returns nothing, because the expected type is {}",
                                if implicit { "_" } else { "return;" },
                                ty.to_string()
                            ));
                        }
                        Some(_) => self.leave_void(sym),
                    }
                }

                (STMTReturnTuple(exprs), _) => {
                    let Some(ret_t) = ret.clone() else {
                        CompilerOutputs::fatal(
                            "`return` outside of a function",
                        );
                        unreachable!();
                    };

                    let irty = ret_t.to_morgana();

                    let MorganaType::Tuple(expected) = &irty else {
                        CompilerOutputs::fatal(format!(
                            "You can't return a tuple, because the expected type is {}",
                            ret_t.to_string()
                        ));
                        unreachable!();
                    };

                    if expected.len() != exprs.len() {
                        CompilerOutputs::fatal(format!(
                            "You returned {} values, but the expected type {} has {}",
                            exprs.len(),
                            ret_t.to_string(),
                            expected.len()
                        ));
                    }

                    let mut names = Vec::with_capacity(exprs.len());
                    let items = ret_t.tuple_items().unwrap_or_default();

                    for (i, (expr, want)) in
                        exprs.iter().zip(expected).enumerate()
                    {
                        let expr = match items.get(i) {
                            Some(item) => expressions::adapt_float(expr, item),
                            None => expr.clone(),
                        };
                        let (value, ty) = self.eval(sym, &expr);

                        let differs = items.get(i).is_some_and(|item| !item.is_same(&ty) && expressions::arg_cost(expr.expr(), item).is_none() && !(ty.to_string() == "c_strz" && item.to_string() == "byte*") && !expressions::same_shape(&ty, item));
                        if ty.to_morgana() != *want || differs {
                            CompilerOutputs::fatal(format!(
                                "Tuple element {i}: you can't return a {}, because the expected type is {}",
                                ty.to_string(),
                                want.to_string()
                            ));
                        }

                        names.push(self.as_item(&value, &ty));
                    }

                    let result = fresh_name("t");

                    self.emit(morgana::ir_pack(
                        &result,
                        &irty,
                        &names,
                    ));

                    self.leave(sym);
                    morgana::ret(self, &result);
                }

                (Node::Break, _) => {
                    let Some((_, end, around)) = self.loops.last().cloned() else {
                        CompilerOutputs::fatal("`break` outside of a loop");
                        unreachable!();
                    };

                    self.leave_to(sym, around);
                    self.emit(morgana::ir_jmp(&end));
                }

                (Node::Continue, _) => {
                    let Some((cont, _, around)) = self.loops.last().cloned() else {
                        CompilerOutputs::fatal("`continue` outside of a loop");
                        unreachable!();
                    };

                    self.leave_to(sym, around);
                    self.emit(morgana::ir_jmp(&cont));
                }

                (Declare(decl), _) => match decl {
                    Extern::Variable(_, _) => todo!(),

                    Extern::Func(ret, params, identifier) => {
                        register_signature(&identifier, &params);

                        let mut args = vec![];

                        for arg in &params {
                            for _ in 0..arg.ids.len() {
                                args.push(arg.ty.to_morgana());
                            }
                        }

                        morgana::_extern(
                            self,
                            ret.to_morgana(),
                            identifier.clone(),
                            args,
                        );
                    }
                },

                (Unfoldable(decl), _) => match decl {
                    Unfold::Func(ret, params, identifier) => {
                        register_signature(&identifier, &params);

                        let mut args = vec![];

                        for arg in &params {
                            for _ in 0..arg.ids.len() {
                                args.push(arg.ty.to_morgana());
                            }
                        }

                        morgana::unfold(
                            self,
                            ret.to_morgana(),
                            identifier.clone(),
                            args,
                        );
                    }
                },

                (Extension(ty, block), _) => {
                    sym.enter_extension(ty.clone());
                    let mut cgen = Codegen::new(block);
                    cgen.extending = Some(ty.clone());

                    let code = cgen.generate(sym, None);
                    morgana::write(self, &code);
                    sym.leave_extension();
                }

                (Namespace(path, block), _) => {
                    // Reenters the namespace so the bodies compiled here (`Lambda::Scope`)
                    // resolve their siblings, exactly as they did when they were parsed.
                    let code = sym.with_namespace(&path, |sym| {
                        let mut cgen = Codegen::new(block);
                        cgen.generate(sym, None)
                    });
                    morgana::write(self, &code);
                }

                _ => {}
            }
            self.after_panics(sym);
        }

        let defers = self.defers.clone();
        self.run_defers(sym, &defers, 0);

        self.code.clone()
    }
}

impl Codegen {
    fn emit<T: ToString>(&mut self, line: T) {
        self.append(line);
        self.append("\n");
    }

    /// The body of a function. The label of its end is only there if a `return;` goes to it.
    pub fn function_body(&mut self, sym: &mut Symbols, ret: CarlaType, how: Modifiers) -> String {
        self.end = fresh_name("L");
        let mut body = self.generate(sym, Some(ret));
        if self.falls {
            body += &self.nothing();
        }
        let end = std::mem::take(&mut self.end);
        if body.contains(&end) {
            body.push_str(&morgana::ir_label(&end));
            body.push('\n');
        }
        if how.volatile {
            body = volatile(&body);
        }
        if body.contains(VOLATILE) {
            body = volatile_locals(&body);
        }
        if how.nopanic {
            body.insert_str(0, panic::ROOT);
        }
        body
    }

    /// After each call and each `panic!` that was just generated: how to leave the function if it
    /// panicked, which is only for the ones that a `nopanic!` calls. `panic::finish` chooses.
    fn after_panics(&mut self, sym: &mut Symbols) {
        let new = self.checked;
        self.checked = self.code.len();
        if !self.code[new..].contains(panic::PENDING) {
            return;
        }
        let defers = [&self.outer_defers[..], &self.defers[..]].concat();

        for line in self.code.split_off(new).lines() {
            let Some(what) = line.strip_prefix(panic::PENDING) else {
                self.emit(line);
                continue;
            };
            let mut out = Codegen { registers: self.registers.clone(), ..Default::default() };
            for defer in defers.iter().rev() {
                out.deferred(sym, defer);
            }
            // one that panics again changes nothing: it's already leaving
            let mut leave: String = out
                .code
                .lines()
                .filter(|l| !l.starts_with(panic::PENDING))
                .flat_map(|l| [l, "\n"])
                .collect();
            leave += &self.nothing();
            self.emit(panic::region(what, &leave));
        }
        self.checked = self.code.len();
    }

    /// Returns zero, whatever the type of the function is.
    fn nothing(&self) -> String {
        let Some(ret) = &self.ret else { return String::new() };
        if ret.is_opaque() {
            return concept_fn::ir_nothing(&fresh_name("z"), ret);
        }
        let ty = ret.to_morgana();
        match ty {
            Void => format!("{}\n", morgana::ir_jmp(&self.end)),
            MorganaType::Tuple(_) => {
                let [v, at, i, top, p, c, q, n] = std::array::from_fn(|_| fresh_name("z"));
                let size = expressions::layout(ret).map_or(0, |(size, _)| size);
                let ty = ty.to_string();
                format!(
                    "{v} = alloc {ty}\n{at} = ptr_to {v}\n{i} = alloc ptr\nstore {i} {at}\n\
                     {n} = alloc uint\nstore {n} {size}\n::L{top}::\n{p} = load {i}\n\
                     storep u8 {p}, 0\n{q} = add {p}, 1\nstore {i} {q}\n{c} = load {n}\n\
                     {c}b = sub {c}, 1\nstore {n} {c}b\nbrnz {c}b, L{top}\nret {v}\n"
                )
            }
            _ => "ret 0\n".into(),
        }
    }

    fn deferred(&mut self, sym: &mut Symbols, defer: &Deferred) {
        match defer {
            Deferred::Value(value) => _ = self.eval(sym, value),
            Deferred::Block(nodes) => {
                let code = self.sub(sym, nodes, true, None);
                self.append(code);
            }
        }
    }

    /// Runs the `defers` from `first` on, the last one first.
    fn run_defers(&mut self, sym: &mut Symbols, defers: &[Deferred], first: usize) {
        self.after_panics(sym);
        for (i, defer) in defers.iter().enumerate().skip(first).rev() {
            self.deferred(sym, defer);
            // the ones that are left still run if this one panics
            let mine = std::mem::replace(&mut self.defers, defers[..i].to_vec());
            let outer = std::mem::take(&mut self.outer_defers);
            self.after_panics(sym);
            (self.defers, self.outer_defers) = (mine, outer);
        }
    }

    /// Other variables took the names of these: what this block had for the end with them is done now, and
    /// only once. The new ones already have their values, which can come from the old ones.
    fn end_replaced(&mut self, sym: &mut Symbols, names: &[String]) {
        if names.is_empty() || !self.defers.iter().any(|d| d.mentions(names)) {
            return;
        }
        self.after_panics(sym);
        while let Some(at) = self.defers.iter().rposition(|d| d.mentions(names)) {
            // the ones that are left still run if this one panics
            let defer = self.defers.remove(at);
            self.deferred(sym, &defer);
            self.after_panics(sym);
        }
    }

    /// What goes before leaving the function: the defers of this block and of the ones around it.
    fn leave(&mut self, sym: &mut Symbols) {
        let defers = [&self.outer_defers[..], &self.defers[..]].concat();
        self.run_defers(sym, &defers, 0);
    }

    /// What goes before a `break` or a `continue`: the defers of the turn that ends, and not the `around` of outside.
    fn leave_to(&mut self, sym: &mut Symbols, around: usize) {
        let defers = [&self.outer_defers[..], &self.defers[..]].concat();
        self.run_defers(sym, &defers, around);
    }

    /// `return;`
    fn leave_void(&mut self, sym: &mut Symbols) {
        self.leave(sym);
        let end = self.end.clone();
        self.emit(morgana::ir_jmp(&end));
    }

    /// The value that a function returns, when it's a `T` of a concept and a call: it writes the `T` where who
    /// called this function said.
    fn directly(ty: &CarlaType, value: &Compiled) -> Option<Compiled> {
        let to = Expr::Var(concept_fn::OUT.into(), CarlaType::from_basic("generic_ptr"));
        concept_fn::into_place(value, to, true).filter(|_| ty.is_opaque())
    }

    /// What the function returns: a `T` of a concept goes where who called it said, if it isn't there yet.
    fn returned(&mut self, ty: &CarlaType, value: String, direct: bool) -> String {
        if !ty.is_opaque() || direct {
            return value;
        }
        let (to, from) = (fresh_name("o"), fresh_name("t"));
        self.emit(format!("{to} = load {}\n{from} = alloc ptr\nstore {from} {value}", concept_fn::OUT));
        let at = fresh_name("t");
        self.emit(format!("{at} = load {from}"));
        self.copy_opaque(ty, &to, &at);
        to
    }

    fn copy_opaque(&mut self, ty: &CarlaType, to: &str, value: &str) {
        let (id, size) = (fresh_name("k"), fresh_name("t"));
        self.emit(format!("{size} = load {}", concept_fn::size_variable(ty)));
        self.append(concept_fn::ir_copy(&id, to, value, &size));
    }

    fn alloc_dest(&mut self, name: &str, ty: &CarlaType) {
        self.emit(morgana::ir_alloc(name, &ty.to_morgana()));
        self.dests.insert(name.to_string(), ty.clone());
    }

    /// A value that goes in a tuple. `pack` looks at the sign, and the result of a comparison
    /// doesn't have the one of `bool`.
    fn as_item(&mut self, v: &str, ty: &CarlaType) -> String {
        if is_literal(v) || ty.to_string() != "bool" {
            return self.as_name(v, ty);
        }
        let t = fresh_name("c");
        self.emit(format!("{t} = cast {} {v}", ty.to_morgana().to_string()));
        t
    }

    fn as_name(&mut self, v: &str, ty: &CarlaType) -> String {
        if !is_literal(v) {
            return v.to_string();
        }

        let t = fresh_name("c");
        self.emit(ir_declare(&t, &ty.to_morgana(), v));
        t
    }

    fn eval(&mut self, sym: &mut Symbols, expr: &Compiled) -> (String, CarlaType) {
        let mut morg =
            MorganaExpr::new(MorganaContext::Declaration, sym);

        morg.registers = self.registers.clone();

        morg.flow = self.flow(expr);
        let (value, ty) = morg.to_morgana(expr);

        morgana::write(self, &morg.out);

        (value, ty)
    }

    fn eval_cond(&mut self, sym: &mut Symbols, expr: &Compiled) -> String {
        let (value, ty) = self.eval(sym, expr);
        self.as_name(&value, &ty)
    }

    /// The generator of a block that is in this one.
    fn inner(&self, nodes: &[Node]) -> Codegen {
        Codegen {
            extending: self.extending.clone(),
            loops: self.loops.clone(),
            ret: self.ret.clone(),
            end: self.end.clone(),
            outer_defers: [&self.outer_defers[..], &self.defers[..]].concat(),
            dests: self.dests.clone(),
            registers: self.registers.clone(),
            ..Codegen::new(nodes.to_vec())
        }
    }

    /// What the `if`s of an expression need to know of the function, when it has any.
    fn flow(&self, expr: &Compiled) -> Option<Box<Codegen>> {
        expr.expr().has_if().then(|| Box::new(self.inner(&[])))
    }

    fn sub(
        &self,
        sym: &mut Symbols,
        nodes: &[Node],
        scoped: bool,
        value_to: Option<String>,
    ) -> String {
        let mut cg = self.inner(nodes);
        cg.value_to = value_to;

        if scoped {
            sym.push_scope();
        }

        let code = cg.generate(sym, self.ret.clone());

        if scoped {
            sym.pop_scope();
        }

        code
    }

    fn loop_body(
        &self,
        sym: &mut Symbols,
        nodes: &[Node],
        cont: String,
        brk: String,
    ) -> String {
        let mut cg = self.inner(nodes);
        cg.loops.push((cont, brk, cg.outer_defers.len()));

        sym.push_scope();

        let code = cg.generate(sym, self.ret.clone());

        sym.pop_scope();

        code
    }

    fn declare_binding(sym: &mut Symbols, b: &Binding) {
        for (name, ty) in b.names.iter().zip(&b.types) {
            if let Some(name) = name {
                if b.scoped {
                    // its own scope is open: a variable declared after it in the outer one, that is
                    // already in the table, can have the same name and another type
                    sym.push(name, Variable(Some(Box::new(ty.clone())), true, false));
                } else {
                    ensure_symbol(sym, name, ty);
                }
            }
        }
    }

    /// The value of a new variable. Reading a tuple gives its place, so one that comes from another
    /// variable is copied: changing one of them can't change the other.
    fn copied(&mut self, from: &Compiled, ty: &MorganaType, value: String) -> String {
        let (MorganaType::Tuple(_), Some(from)) = (ty, from.variable()) else {
            return value;
        };
        if self.registers.contains_key(from) {
            return value;
        }
        let (addr, copy) = (fresh_name("a"), fresh_name("t"));
        self.emit(morgana::ir_addr_of(&addr, from));
        self.emit(morgana::ir_deref(&copy, ty, &addr));
        copy
    }

    fn bind(&mut self, sym: &mut Symbols, b: &Binding) {
        let value = concept_fn::owned_value(&b.value, sym);
        let (value, _) = self.eval(sym, &value);

        if b.names.len() == 1 {
            if let Some(name) = &b.names[0] {
                let ty = b.types[0].to_morgana();
                let value = self.copied(&b.value, &ty, value);
                self.emit(ir_declare(name, &ty, &value));
            }

            return;
        }

        let types: Vec<MorganaType> =
            b.types.iter().map(|t| t.to_morgana()).collect();

        for line in morgana::ir_destructure(
            &value,
            &b.names,
            &types,
            &b.offsets,
        ) {
            self.emit(line);
        }
    }

    fn conditional(
        &mut self,
        sym: &mut Symbols,
        c: &Conditional,
        dest: Option<String>,
    ) {
        if let Some(b) = c.init.as_ref().filter(|b| !b.scoped) {
            Self::declare_binding(sym, b);
        }

        sym.push_scope();

        if let Some(b) = c.init.as_ref().filter(|b| b.scoped) {
            Self::declare_binding(sym, b);
        }

        if let Some(b) = &c.init {
            self.bind(sym, b);
            self.end_replaced(sym, &b.replaced);
        }

        if c.init.is_none() {
            if let Compiled::Const(Expr::Boolean(taken, _)) = &c.cond {
                let branch = if *taken {
                    Some(&c.then)
                } else {
                    c.otherwise.as_ref()
                };

                if let Some(nodes) = branch {
                    let code = self.sub(sym, nodes, true, dest);
                    self.append(code);
                }

                sym.pop_scope();
                return;
            }
        }

        let cond = self.eval_cond(sym, &c.cond);
        let end = fresh_name("L");

        match &c.otherwise {
            None => {
                self.emit(morgana::ir_jz(&cond, &end));

                let code = self.sub(sym, &c.then, true, dest);
                self.append(code);
            }

            Some(other) => {
                let otherwise = fresh_name("L");

                self.emit(morgana::ir_jz(&cond, &otherwise));

                let code =
                    self.sub(sym, &c.then, true, dest.clone());

                self.append(code);
                self.emit(morgana::ir_jmp(&end));
                self.emit(morgana::ir_label(&otherwise));

                let code = self.sub(sym, other, true, dest);
                self.append(code);
            }
        }

        self.emit(morgana::ir_label(&end));
        sym.pop_scope();
    }

    fn while_loop(&mut self, sym: &mut Symbols, w: &WhileLoop) {
        if let Some(b) = w.init.as_ref().filter(|b| !b.scoped) {
            Self::declare_binding(sym, b);
        }

        sym.push_scope();

        if let Some(b) = w.init.as_ref().filter(|b| b.scoped) {
            Self::declare_binding(sym, b);
        }

        let (top, end) = (fresh_name("L"), fresh_name("L"));

        self.emit(morgana::ir_label(&top));

        if let Some(b) = &w.init {
            self.bind(sym, b);
        }

        if !matches!(
            &w.cond,
            Compiled::Const(Expr::Boolean(true, _))
        ) {
            let cond = self.eval_cond(sym, &w.cond);
            self.emit(morgana::ir_jz(&cond, &end));
        }

        let code = self.loop_body(
            sym,
            &w.body,
            top.clone(),
            end.clone(),
        );

        self.append(code);

        self.emit(morgana::ir_jmp(&top));
        self.emit(morgana::ir_label(&end));

        sym.pop_scope();
    }

    fn switch_stmt(
        &mut self,
        sym: &mut Symbols,
        s: &SwitchStmt,
        _ret: Option<CarlaType>,
        dest: Option<String>,
    ) {
        let (subj, subj_ty) = self.eval(sym, &s.expr);
        if subj_ty.is_opaque() {
            CompilerOutputs::fatal(format!(
                "a `switch` can't compare a `{}`: only the methods of its concepts are known",
                subj_ty.to_string()
            ));
        }
        let subj_name = self.as_name(&subj, &subj_ty);
        let end = fresh_name("L");
        let default_label = fresh_name("L");

        let mut case_labels = Vec::with_capacity(s.cases.len());
        for _ in &s.cases {
            case_labels.push(fresh_name("L"));
        }

        // names already allocated by a `case let x` (two cases can bind the same name)
        let mut allocated: Vec<String> = vec![];

        for (case, label) in s.cases.iter().zip(case_labels.iter()) {
            let next_case = fresh_name("L");
            if let Some(name) = &case.binding {
                // `case let x`: `x` holds the value of the `switch` and is visible in the guard
                // and in the body of the arm.
                if !allocated.contains(name) {
                    self.emit(morgana::ir_alloc(name, &subj_ty.to_morgana()));
                    allocated.push(name.clone());
                }
                self.emit(morgana::ir_store(name, &subj_name));

                sym.push_scope();
                sym.push(
                    name,
                    Variable(Some(Box::new(subj_ty.clone())), true, false),
                );

                if let Some(guard) = &case.guard {
                    let g = self.eval_cond(sym, guard);
                    self.emit(morgana::ir_jnz(&g, label));
                } else {
                    self.emit(morgana::ir_jmp(label));
                }

                sym.pop_scope();
            } else {
                let pat_match = fresh_name("L");
                for pat in &case.patterns {
                    let pat = expressions::adapt_case(pat, &subj_ty);
                    require(pat.as_ref().map(|_| ()).map_err(String::clone));
                    let Ok(pat) = pat else { return };
                    let (pval, pty) = self.eval(sym, &pat);
                    require(expressions::same_float(&pty, &subj_ty));
                    let pname = self.as_name(&pval, &pty);
                    let cmp = fresh_name("t");
                    if expressions::is_wide_float(&subj_ty) {
                        let order = fresh_name("t");
                        let function = expressions::wide_symbol(&subj_ty, "order");
                        self.emit(format!("{order} = call {function}({subj_name}, {pname})"));
                        self.emit(format!("{cmp} = eq {order}, 2"));
                    } else {
                        self.emit(morgana::ir_operation(
                            &cmp,
                            "eq",
                            &subj_ty.to_morgana(),
                            &subj_name,
                            &pname,
                        ));
                    }
                    self.emit(morgana::ir_jnz(&cmp, &pat_match));
                }
                self.emit(morgana::ir_jmp(&next_case));
                self.emit(morgana::ir_label(&pat_match));
                if let Some(guard) = &case.guard {
                    let g = self.eval_cond(sym, guard);
                    self.emit(morgana::ir_jnz(&g, label));
                } else {
                    self.emit(morgana::ir_jmp(label));
                }
            }
            self.emit(morgana::ir_label(&next_case));
        }

        if s.default.is_some() {
            self.emit(morgana::ir_jmp(&default_label));
        } else {
            self.emit(morgana::ir_jmp(&end));
        }

        for (case, label) in s.cases.iter().zip(case_labels.iter()) {
            self.emit(morgana::ir_label(label));

            if let Some(name) = &case.binding {
                sym.push_scope();
                sym.push(
                    name,
                    Variable(Some(Box::new(subj_ty.clone())), true, false),
                );
            }

            let code = self.sub(sym, &case.body, true, dest.clone());

            if case.binding.is_some() {
                sym.pop_scope();
            }

            self.append(code);
            self.emit(morgana::ir_jmp(&end));
        }

        if let Some(def_body) = &s.default {
            self.emit(morgana::ir_label(&default_label));
            let code = self.sub(sym, def_body, true, dest);
            self.append(code);
        }

        self.emit(morgana::ir_label(&end));
    }

    fn repeat_loop(&mut self, sym: &mut Symbols, r: &RepeatLoop) {
        sym.push_scope();

        let (top, cond_label, end) = (
            fresh_name("L"),
            fresh_name("L"),
            fresh_name("L"),
        );

        self.emit(morgana::ir_label(&top));

        let code = self.loop_body(
            sym,
            &r.body,
            cond_label.clone(),
            end.clone(),
        );

        self.append(code);

        self.emit(morgana::ir_label(&cond_label));

        if matches!(
            &r.cond,
            Compiled::Const(Expr::Boolean(true, _))
        ) {
            self.emit(morgana::ir_jmp(&top));
        } else {
            let cond = self.eval_cond(sym, &r.cond);
            self.emit(morgana::ir_jz(&cond, &end));
            self.emit(morgana::ir_jmp(&top));
        }

        self.emit(morgana::ir_label(&end));

        sym.pop_scope();
    }


    fn for_loop(&mut self, sym: &mut Symbols, f: &ForLoop) {
        if let ForLoop::C { bind: Some(b), .. } = f {
            if !b.scoped {
                Self::declare_binding(sym, b);
            }
        }
        sym.push_scope();
        match f {
            ForLoop::C {
                init,
                bind,
                cond,
                step,
                body,
            } => {
                if let Some(b) = bind {
                    if b.scoped {
                        Self::declare_binding(sym, b);
                    }

                    self.bind(sym, b);
                }

                let code = self.sub(sym, init, false, None);
                self.append(code);

                let (top, cont, end) = (
                    fresh_name("L"),
                    fresh_name("L"),
                    fresh_name("L"),
                );

                self.emit(morgana::ir_label(&top));

                if let Some(cond) = cond {
                    if !matches!(
                        cond,
                        Compiled::Const(Expr::Boolean(true, _))
                    ) {
                        let v = self.eval_cond(sym, cond);
                        self.emit(morgana::ir_jz(&v, &end));
                    }
                }

                let code = self.loop_body(
                    sym,
                    body,
                    cont.clone(),
                    end.clone(),
                );

                self.append(code);

                self.emit(morgana::ir_label(&cont));

                if let Some(step) = step {
                    match step.as_ref() {
                        Node::IncDec(s) => self.incdec(s),
                        Node::Assign(a) => self.assign(sym, a),
                        _ => {}
                    }
                }

                self.emit(morgana::ir_jmp(&top));
                self.emit(morgana::ir_label(&end));
            }

            ForLoop::Range {
                var,
                ty,
                start,
                end,
                inclusive,
                body,
            } => {
                let (first, _) = self.eval(sym, start);
                let (last, _) = self.eval(sym, end);

                let irty = ty.to_morgana();
                let signed = is_signed(&irty);

                let last = if is_literal(&last) {
                    last
                } else {
                    let lim = fresh_name("lim");
                    self.emit(ir_declare(&lim, &irty, &last));
                    lim
                };

                let counter = match var {
                    Some(name) => {
                        sym.push(name, Variable(Some(Box::new(ty.clone())), true, false));
                        name.clone()
                    }

                    None => fresh_name("i"),
                };

                self.emit(ir_declare(&counter, &irty, &first));

                let (top, cont, done) = (
                    fresh_name("L"),
                    fresh_name("L"),
                    fresh_name("L"),
                );

                self.emit(morgana::ir_label(&top));

                let (cur, flag) =
                    (fresh_name("t"), fresh_name("t"));

                self.emit(format!("{cur} = load {counter}"));

                self.emit(morgana::ir_binary(
                    &flag,
                    if *inclusive { "le" } else { "lt" },
                    signed,
                    &cur,
                    &last,
                ));

                self.emit(morgana::ir_jz(&flag, &done));

                let code = self.loop_body(
                    sym,
                    body,
                    cont.clone(),
                    done.clone(),
                );

                self.append(code);

                self.emit(morgana::ir_label(&cont));

                let cur = fresh_name("t");
                self.emit(format!("{cur} = load {counter}"));

                if *inclusive {
                    let reached = fresh_name("t");

                    self.emit(morgana::ir_binary(
                        &reached,
                        "eq",
                        signed,
                        &cur,
                        &last,
                    ));

                    self.emit(morgana::ir_jnz(&reached, &done));
                }

                let next = fresh_name("t");

                self.emit(morgana::ir_binary(
                    &next,
                    "add",
                    signed,
                    &cur,
                    "1",
                ));

                self.emit(morgana::ir_store(&counter, &next));
                self.emit(morgana::ir_jmp(&top));
                self.emit(morgana::ir_label(&done));
            }
        }

        sym.pop_scope();
    }

    fn assign(&mut self, sym: &mut Symbols, a: &Assign) {
        // the method of a concept writes the `T` in its place
        let place = match &a.target {
            _ if !a.ty.is_opaque() => None,
            Target::Var(name) => {
                let place = Expr::Var(name.clone(), a.ty.clone());
                Some(Expr::Cast(Box::new(place), a.ty.pointer_to()))
            }
            Target::Deref(ptr) => Some(ptr.expr().clone()),
            _ => None,
        };
        if let Some(call) = place.and_then(|to| concept_fn::into_place(&a.value, to, false)) {
            self.eval(sym, &call);
            return;
        }

        match &a.target {
            Target::Var(name) => {
                let (value, _) = self.eval(sym, &a.value);

                if a.ty.is_opaque() {
                    let to = fresh_name("a");
                    self.emit(format!("{to} = load {name}"));
                    self.copy_opaque(&a.ty, &to, &value);
                } else if let Some((reg, slice)) = self.registers.get(name).cloned() {
                    match slice {
                        Some(slice) => {
                            require(reg.check_modify());
                            self.emit(reg.ir_set(&slice, &value));
                        }
                        None => {
                            require(reg.check_store());
                            self.emit(reg.ir_store(&value));
                        }
                    }
                } else if let ty @ MorganaType::Tuple(_) = a.ty.to_morgana() {
                    // `store` is only for numbers: a tuple goes through its address
                    let addr = fresh_name("a");
                    self.emit(morgana::ir_addr_of(&addr, name));
                    self.emit(morgana::ir_store_deref(&ty, &addr, &value));
                } else {
                    self.emit(morgana::ir_store(name, &value));
                }
            }

            Target::Deref(ptr) => {
                let (addr, _) = self.eval(sym, ptr);
                let (value, _) = self.eval(sym, &a.value);
                if a.ty.is_opaque() {
                    self.copy_opaque(&a.ty, &addr, &value);
                    return;
                }

                self.emit(morgana::ir_store_deref(
                    &a.ty.to_morgana(),
                    &addr,
                    &value,
                ));
            }

            Target::Reg(r) => {
                require(r.check_store());
                let (value, _) = self.eval(sym, &a.value);
                self.emit(r.ir_store(&value));
            }

            Target::Live(ptr, access) => {
                if *access == Access::Ro {
                    require(Err("this register is read-only (`ro`): it can't be written".into()));
                }
                let (addr, _) = self.eval(sym, ptr);
                let (value, _) = self.eval(sym, &a.value);
                self.emit(format!("{VOLATILE}{}", morgana::ir_store_deref(&a.ty.to_morgana(), &addr, &value)));
            }

            Target::RegSlice(r, slice) => {
                require(r.check_modify());
                let (value, _) = self.eval(sym, &a.value);
                self.emit(r.ir_set(slice, &value));
            }
        }
    }

    fn incdec(&mut self, s: &IncDec) {
        let (cur, next) = (fresh_name("t"), fresh_name("t"));

        let location = self.registers.get(&s.name).cloned();

        if let Some((reg, _)) = &location {
            require(reg.check_modify());
        }

        match &location {
            Some((reg, Some(slice))) => {
                self.emit(reg.ir_get(&cur, slice));
            }

            Some((reg, None)) => {
                self.emit(reg.ir_load(&cur));
            }

            None => {
                self.emit(format!("{cur} = load {}", s.name));
            }
        }

        self.emit(ir_step(&next, s.increment, &s.ty, &cur));

        match location {
            Some((reg, Some(slice))) => {
                self.emit(reg.ir_set(&slice, &next));
            }

            Some((reg, None)) => {
                self.emit(reg.ir_store(&next));
            }

            None => {
                self.emit(morgana::ir_store(&s.name, &next));
            }
        }
    }
}
