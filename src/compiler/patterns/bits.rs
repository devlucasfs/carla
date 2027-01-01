//! Types for the bits of a register, and `enum`.
//!
//! ```text
//! using Parity = enum { none, even = 2, odd };
//!
//! using Control = reg[8] {
//!     0:     clock_edge,                         one bit: a bool
//!     1..=2: size { five, six, seven, eight } = .eight,      `=`: what it has after a reset
//!     4..=5: parity Parity,
//!     6:     w1c sent,                           writing a 1 cleans it
//!     7:     ro received,                        also `wo` and `rw`
//! };
//!
//! const UCSR0C := reg[mem, 0xC2, Control];
//! UCSR0C = { size: .eight };                     one write, the others go to their reset
//! UCSR0C = { .., parity: .odd };                 reads first: the others stay as they are
//! UCSR0C.parity = .none;
//! using Usart = reg {                            the offset of each one, in bytes
//!     0x0: status Status,
//!     0x4: baud uint16,
//!     0x8: ro channels .[Channel; 4] step 0x10,  another block, or many of them
//! };
//! const USART0 := reg[mem, 0xC0, Usart];         a `Usart*`
//! USART0.status.sent = true;
//! ```
//!
//! An address of run time is as good: `reg[mem, p + 4, Status].sent = true;`. What is behind a pointer to a
//! block or to a register with fields is always hardware, so `extend Status { ... }` works on the register.
//!
//! For Morgana both are unsigned integers. All of this ends as plain expressions, so the code
//! generator only knows the shifts, or the bit slices that it already had.

use std::rc::Rc;

use crate::compiler::{
    iterator::ContextIterator,
    nesting::Context::{self, Block, Common},
    node::Node,
    patterns::{
        assign::Target,
        expressions::{self, BinOp, Compiled, Expr},
        reg::{self, Access, Loc, Slice, Space},
        types::{self, Base, CarlaType},
    },
    scanner::{
        BinOP::{IterConcat, IterConcatEq},
        Keywords,
        PBB::{Brace, Bracket},
        Token,
        TokenKind::{BinaryOperator, Colon, Comma, Dot, Identifier, Keyword, Sign},
    },
    symbols::{Symbol, Symbols},
};

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDef {
    pub names: Vec<(String, i128)>,
    /// Of the integer that has it: 8, 16, 32 or 64.
    pub bits: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Rw,
    Ro,
    Wo,
    /// Writing a 1 cleans it: a write that isn't about it has a 0 there.
    W1c,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub lo: u32,
    pub width: u32,
    pub ty: CarlaType,
    pub mode: Mode,
    pub reset: i128,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub bits: u32,
    pub fields: Vec<Field>,
}

/// One register, or many, of a peripheral.
#[derive(Debug, Clone, PartialEq)]
pub struct Register {
    pub name: String,
    pub offset: i128,
    pub ty: CarlaType,
    pub access: Access,
    /// How many there are, and the bytes from one to the next.
    pub many: Option<(i128, i128)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockDef {
    pub registers: Vec<Register>,
}

/// `place.field`: `read` is the expression that gives its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Bits {
    pub place: Expr,
    pub field: Field,
    pub layout: Rc<Layout>,
    pub read: Expr,
}

fn ones(width: u32) -> i128 {
    (1i128 << width) - 1
}

impl Field {
    fn mask(&self) -> i128 {
        ones(self.width) << self.lo
    }
}

impl Layout {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    fn wanted(&self, name: &str, ty: &CarlaType) -> Result<&Field, String> {
        self.field(name).ok_or_else(|| {
            let all: Vec<&str> = self.fields.iter().map(|f| f.name.as_str()).collect();
            format!("`{}` has no field `{name}`: it has {}", ty.to_string(), all.join(", "))
        })
    }
}

impl EnumDef {
    pub fn value(&self, name: &str) -> Option<i128> {
        self.names.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    pub fn list(&self) -> String {
        self.names.iter().map(|(n, _)| format!(".{n}")).collect::<Vec<_>>().join(", ")
    }

    /// Written in full, so two that are the same are the same type.
    fn label(&self) -> String {
        let mut next = 0;
        let mut out = vec![];
        for (name, v) in &self.names {
            out.push(if *v == next { name.clone() } else { format!("{name} = {v}") });
            next = v + 1;
        }
        let size = if self.bits == room(next_most(&self.names)) { String::new() } else { format!("[{}]", self.bits) };
        format!("enum{size} {{ {} }}", out.join(", "))
    }
}

fn next_most(names: &[(String, i128)]) -> i128 {
    names.iter().map(|(_, v)| *v).max().unwrap_or(0)
}

/// The smallest integer that has `most`.
fn room(most: i128) -> u32 {
    [8, 16, 32].into_iter().find(|b| most <= ones(*b)).unwrap_or(64)
}

/// A place of the hardware, and not of the memory.
fn is_live(place: &Expr) -> bool {
    matches!(place, Expr::Reg(..) | Expr::Live(..))
}

fn typed(id: String, symbol: Symbol) -> CarlaType {
    CarlaType { base: Some(Base { id, symbol }), ..Default::default() }
}

/// `enum { ... }` or `enum[16] { ... }`, after the word, if it is one.
pub fn enum_after(it: &mut ContextIterator<'_>) -> Option<Result<CarlaType, String>> {
    let size = match (it.peek(), it.peek_nth(1)) {
        (Some(Block(Brace, _)), _) => 0,
        (Some(Block(Bracket, size)), Some(Block(Brace, _))) => match size.as_slice() {
            [Common(n)] => reg::number(&n.kind).filter(|n| matches!(n, 8 | 16 | 32 | 64)).unwrap_or(-1),
            _ => -1,
        },
        _ => return None,
    };
    if size != 0 {
        it.next();
    }
    let Some(Block(Brace, names)) = it.next() else {
        return None;
    };
    Some(match size {
        -1 => Err("an `enum` has 8, 16, 32 or 64 bits: `enum[16] { ... }`".into()),
        size => enum_type(names.as_slice(), size as u32),
    })
}

/// The first one is 0, and one without a value has the one before + 1. `size`: at least these bits, or 0.
fn enum_type(body: &[Context], size: u32) -> Result<CarlaType, String> {
    let mut names: Vec<(String, i128)> = vec![];
    let mut next = 0;
    for part in expressions::split_args(body)? {
        let (name, value) = match part {
            [Common(n)] => (n, next),
            [Common(n), Common(sign), Common(v)] if sign.kind == Sign => {
                (n, reg::number(&v.kind).ok_or("the value of a name of an `enum` is a number")?)
            }
            _ => return Err("an `enum` is a list of names: `enum { none, even = 2, odd }`".into()),
        };
        let Identifier(name) = &name.kind else {
            return Err("an `enum` is a list of names: `enum { none, even = 2, odd }`".into());
        };
        if let Some((other, _)) = names.iter().find(|(n, v)| n == name || *v == value) {
            return Err(format!("`{name}` and `{other}` of this `enum` have the same {}", if other == name { "name" } else { "value" }));
        }
        if value > u64::MAX as i128 {
            return Err(format!("the value of `{name}` doesn't fit in 64 bits"));
        }
        names.push((name.clone(), value));
        next = value + 1;
    }
    if names.is_empty() {
        return Err("an `enum` needs at least one name".into());
    }
    let bits = room(next_most(&names)).max(size);
    if size >= 8 && bits > size {
        return Err(format!("a name of this `enum` doesn't fit in its {size} bits"));
    }
    let def = EnumDef { names, bits };
    Ok(typed(def.label(), Symbol::Enum(Rc::new(def))))
}

/// `reg[8] { ... }`, after the word.
pub fn layout_type(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<CarlaType, String> {
    const HOW: &str = "the bits of a register are a type like `reg[8] { 0: ready, 1..=3: mode uint8 }`";
    let bits = match it.next() {
        Some(Block(Bracket, size)) => match size.as_slice() {
            [Common(n)] => reg::number(&n.kind),
            _ => None,
        },
        _ => None,
    };
    let bits = match bits {
        Some(n @ (8 | 16 | 32 | 64)) => n as u32,
        Some(n) => return Err(format!("a register with fields has 8, 16, 32 or 64 bits, not {n}")),
        None => return Err(HOW.into()),
    };
    let Some(Block(Brace, body)) = it.next() else {
        return Err(HOW.into());
    };

    let mut fields: Vec<Field> = vec![];
    for part in expressions::split_args(body)? {
        let field = read_field(syms, part, bits)?;
        if let Some(other) = fields.iter().find(|f| f.name == field.name) {
            return Err(format!("the register has two fields `{}`", other.name));
        }
        if let Some(other) = fields.iter().find(|f| f.mask() & field.mask() != 0) {
            return Err(format!("the fields `{}` and `{}` have a bit in common", other.name, field.name));
        }
        fields.push(field);
    }
    if fields.is_empty() {
        return Err(HOW.into());
    }
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    let id = format!("reg[{bits}] {{ {} }}", names.join(", "));
    Ok(typed(id, Symbol::Layout(Rc::new(Layout { bits, fields }))))
}

/// `4..=5: ro parity Parity = .none`
fn read_field(syms: &mut Symbols, part: &[Context], bits: u32) -> Result<Field, String> {
    const HOW: &str = "a field is its bits and its name (that isn't a word of the language): `0: ready`, `1..=2: ro mode { off, on }` or `4..8: level uint8 = 3`";
    let colon = part
        .iter()
        .position(|c| matches!(c, Common(t) if t.kind == Colon))
        .ok_or(HOW)?;
    let number = |c: &Context| match c {
        Common(t) => reg::number(&t.kind),
        _ => None,
    };
    let (lo, end) = match &part[..colon] {
        [n] => (number(n), number(n).map(|n| n + 1)),
        [a, Common(op), b] if op.kind == BinaryOperator(IterConcat) => (number(a), number(b)),
        [a, Common(op), b] if op.kind == BinaryOperator(IterConcatEq) => (number(a), number(b).map(|n| n + 1)),
        _ => (None, None),
    };
    let (Some(lo), Some(end)) = (lo, end) else {
        return Err(HOW.into());
    };

    let mut it = ContextIterator::new(&part[colon + 1..], 0);
    let word = |c: Option<&Context>| match c {
        Some(Common(Token { kind: Identifier(id), .. })) => Some(id.clone()),
        _ => None,
    };
    let mut name = word(it.next()).ok_or(HOW)?;
    let mut mode = Mode::Rw;
    let special = match name.as_str() {
        "rw" => Some(Mode::Rw),
        "ro" => Some(Mode::Ro),
        "wo" => Some(Mode::Wo),
        "w1c" => Some(Mode::W1c),
        _ => None,
    };
    if let (Some(special), Some(real)) = (special, word(it.peek())) {
        it.next();
        (mode, name) = (special, real);
    }
    if end <= lo {
        return Err(format!("the field `{name}` has no bits"));
    }
    if end > bits as i128 {
        return Err(format!("the field `{name}` goes up to bit {}, but the register has {bits} bits (0..{bits})", end - 1));
    }
    let (lo, width) = (lo as u32, (end - lo) as u32);

    let ty = match it.peek() {
        None => None,
        Some(Common(t)) if t.kind == Sign => None,
        Some(Block(Brace, names)) => {
            it.next();
            // what is read can be a value without a name: all of its bits are there
            Some(enum_type(names, width.next_power_of_two().max(8))?)
        }
        Some(Common(token)) => {
            it.next();
            let Node::InternalType(ty) = types::work(token, syms, &mut it)? else {
                return Err(HOW.into());
            };
            Some(ty)
        }
        _ => return Err(HOW.into()),
    };
    let ty = match ty {
        Some(ty) => ty,
        None if width == 1 => expressions::builtin(syms, "bool")?,
        None => reg::int_type(syms, width.next_power_of_two().max(8), false)?,
    };
    if let Some(def) = ty.enum_def() {
        if let Some((big, v)) = def.names.iter().find(|(_, v)| *v > ones(width)) {
            return Err(format!("`.{big}` is {v}, which doesn't fit in the {width} bit(s) of the field `{name}`"));
        }
        if def.bits < width {
            return Err(format!(
                "the field `{name}` has {width} bits, and a `{}` only {}: make it an `enum[{}] {{ ... }}`",
                ty.to_string(),
                def.bits,
                width.next_power_of_two()
            ));
        }
    } else if ty.to_string() == "bool" {
        if width != 1 {
            return Err(format!("the field `{name}` is a `bool`, but it has {width} bits"));
        }
    } else if !expressions::is_unsigned(&ty, width) {
        return Err(format!(
            "the field `{name}` is a `{}`: it can be a bool (one bit), an enum, or an unsigned integer with room for its {width} bit(s)",
            ty.to_string()
        ));
    }

    let mut field = Field { name, lo, width, ty, mode, reset: 0 };
    match it.next() {
        None => {}
        Some(Common(t)) if t.kind == Sign => {
            let value = expressions::parse(syms, &mut it)?;
            let value = field_value(&field, value.expr().clone())?;
            field.reset = expressions::literal_int(&value)
                .ok_or_else(|| format!("what `{}` has after a reset is a constant", field.name))?;
        }
        _ => return Err(HOW.into()),
    }
    if it.remaining() > 0 {
        return Err(format!("unexpected tokens after the field `{}`", field.name));
    }
    Ok(field)
}

/// `value`, as something that the field can have.
fn field_value(field: &Field, value: Expr) -> Result<Expr, String> {
    let value = expressions::adapt_value(value, &field.ty)?;
    let (want, got) = (field.ty.to_string(), value.ty().to_string());
    if want != got {
        return Err(format!("the field `{}` is a `{want}`, not a `{got}` (no implicit conversion; use `as`)", field.name));
    }
    match expressions::literal_int(&value) {
        Some(v) if v < 0 || v > ones(field.width) => {
            Err(format!("{v} doesn't fit in the {} bit(s) of the field `{}`", field.width, field.name))
        }
        _ => Ok(value),
    }
}

fn int(v: i128, raw: &CarlaType) -> Expr {
    Expr::Integer(v, raw.clone())
}

fn binary(op: BinOp, l: Expr, r: Expr, raw: &CarlaType) -> Expr {
    Expr::Binary(op, Box::new(l), Box::new(r), raw.clone())
}

fn cast(x: Expr, to: &CarlaType) -> Expr {
    Expr::Cast(Box::new(x), to.clone())
}

/// `place.name`, if `place` has fields and that is one of them.
pub fn access(place: &Expr, name: &str, syms: &Symbols) -> Result<Option<Bits>, String> {
    let ty = place.ty();
    let Some(layout) = ty.layout_def() else {
        return Ok(None);
    };
    let field = layout.wanted(name, &ty)?.clone();
    let raw = reg::int_type(syms, layout.bits, false)?;
    let read = match place {
        Expr::Reg(loc, _) if field.width == layout.bits => Expr::Reg(loc.clone(), raw),
        Expr::Reg(loc, _) => Expr::RegSliceGet(loc.clone(), Slice { lo: field.lo, width: field.width }, raw),
        value => {
            let mut x = cast(value.clone(), &raw);
            if field.lo > 0 {
                x = binary(BinOp::Shr, x, int(field.lo as i128, &raw), &raw);
            }
            if field.lo + field.width < layout.bits {
                x = binary(BinOp::BitAnd, x, int(ones(field.width), &raw), &raw);
            }
            x
        }
    };
    let read = cast(read, &field.ty);
    Ok(Some(Bits { place: place.clone(), field, layout, read }))
}

/// The register with these fields changed. With `keep`, the others stay as they are in it; without, they go to
/// what they have after a reset.
fn written(
    ty: &CarlaType,
    layout: &Layout,
    keep: Option<&Expr>,
    sets: Vec<(Field, Expr)>,
    syms: &Symbols,
) -> Result<Expr, String> {
    let raw = reg::int_type(syms, layout.bits, false)?;
    let mut known = 0;
    let mut parts = vec![];
    let changed = sets.iter().fold(0, |m, (f, _)| m | f.mask());

    if let Some(place) = keep {
        // only a register does something when it's written: a copy of it in a variable is just a number
        let live = is_live(place);
        let mut stays = ones(layout.bits) & !changed;
        let mut matter = stays;
        for f in layout.fields.iter().filter(|f| f.mask() & changed == 0) {
            match f.mode {
                Mode::W1c if live => {
                    stays &= !f.mask();
                    matter &= !f.mask();
                }
                Mode::Ro if live => matter &= !f.mask(),
                Mode::Wo if live => {
                    return Err(format!(
                        "`{}` is write-only, so nobody knows what it has to stay with: write the whole register, `= {{ ... }}`",
                        f.name
                    ))
                }
                _ => {}
            }
        }
        if matter != 0 {
            let old = cast(place.clone(), &raw);
            parts.push(if stays == ones(layout.bits) { old } else { binary(BinOp::BitAnd, old, int(stays, &raw), &raw) });
        }
    } else {
        for f in layout.fields.iter().filter(|f| f.mask() & changed == 0 && matches!(f.mode, Mode::Rw | Mode::Wo)) {
            known |= f.reset << f.lo;
        }
    }

    for (f, value) in sets {
        if f.mode == Mode::Ro && keep.is_none_or(is_live) {
            return Err(format!("the field `{}` is read-only (`ro`)", f.name));
        }
        if let Some(v) = expressions::literal_int(&value) {
            known |= v << f.lo;
            continue;
        }
        let mut x = cast(value, &raw);
        if f.width < layout.bits {
            x = binary(BinOp::BitAnd, x, int(ones(f.width), &raw), &raw);
        }
        if f.lo > 0 {
            x = binary(BinOp::Shl, x, int(f.lo as i128, &raw), &raw);
        }
        parts.push(x);
    }

    let mut parts = parts.into_iter();
    let Some(first) = parts.next() else {
        return Ok(Expr::Integer(known, ty.clone()));
    };
    let mut all = parts.fold(first, |all, x| binary(BinOp::BitOr, all, x, &raw));
    if known != 0 {
        all = binary(BinOp::BitOr, all, int(known, &raw), &raw);
    }
    Ok(cast(all, ty))
}

/// `{ size: .eight, .. }` for a `ty`, which has fields. `place` is who gets it: only it can have the `..`.
pub fn build(syms: &mut Symbols, ty: &CarlaType, body: &[Context], place: Option<&Expr>) -> Result<Expr, String> {
    let Some(layout) = ty.layout_def() else {
        return Err(format!("`{}` has no fields", ty.to_string()));
    };
    let mut sets: Vec<(Field, Expr)> = vec![];
    let mut keep = false;
    for part in expressions::split_args(body)? {
        match part {
            [Common(dots)] if dots.kind == BinaryOperator(IterConcat) => {
                if place.is_none() {
                    return Err("`..` is what the register already has: it only goes in `place = { .., field: value }`".into());
                }
                if keep {
                    return Err("there are two `..`".into());
                }
                keep = true;
            }
            [Common(Token { kind: Identifier(name), .. }), Common(colon), value @ ..] if colon.kind == Colon && !value.is_empty() => {
                let field = layout.wanted(name, ty)?.clone();
                if sets.iter().any(|(f, _)| f.name == *name) {
                    return Err(format!("`{name}` is there two times"));
                }
                let mut it = ContextIterator::new(value, 0);
                let value = expressions::parse(syms, &mut it)?;
                if it.remaining() > 0 {
                    return Err(format!("unexpected tokens after the value of `{name}`"));
                }
                let value = field_value(&field, value.expr().clone())?;
                sets.push((field, value));
            }
            _ => return Err(format!("`{}` is built with its fields: `{{ {}: ... }}`", ty.to_string(), layout.fields[0].name)),
        }
    }
    if let Some(place) = place.filter(|_| keep) {
        if expressions::has_side_effects(place) {
            return Err("with `..` the place is read and written: it can't have a call".into());
        }
    }
    written(ty, &layout, place.filter(|_| keep), sets, syms)
}

fn target(place: &Expr) -> Result<Target, String> {
    Ok(match place {
        Expr::Reg(loc, _) => Target::Reg(loc.clone()),
        Expr::Live(ptr, access, _) => Target::Live(Compiled::from_expr((**ptr).clone()), *access),
        Expr::Var(name, _) => Target::Var(name.clone()),
        Expr::Deref(ptr, _) => Target::Deref(Compiled::from_expr((**ptr).clone())),
        _ => return Err("a field is assigned in a register, in a variable or in `p.*`".into()),
    })
}

/// `place.field = value`
pub fn assign(bits: &Bits, value: Expr, syms: &Symbols) -> Result<(Target, CarlaType, Expr), String> {
    let Bits { place, field, layout, .. } = bits;
    if expressions::has_side_effects(place) {
        return Err("the place of a field is read and written: it can't have a call".into());
    }
    let value = field_value(field, value)?;
    if let Expr::Reg(loc, _) = place {
        if field.mode == Mode::Ro {
            return Err(format!("the field `{}` is read-only (`ro`)", field.name));
        }
        let plain = layout.fields.iter().all(|f| f.name == field.name || !matches!(f.mode, Mode::W1c | Mode::Wo));
        // nothing else in the register minds: it can be one instruction, as `sbi` in AVR
        if plain && field.width < layout.bits && has_slices(loc) {
            loc.check_modify()?;
            let raw = reg::int_type(syms, layout.bits, false)?;
            let value = match expressions::literal_int(&value) {
                Some(v) => int(v, &raw),
                None => cast(value, &raw),      // Morgana only takes the bits that fit
            };
            let slice = Slice { lo: field.lo, width: field.width };
            return Ok((Target::RegSlice(loc.clone(), slice), raw, value));
        }
    }
    let ty = place.ty();
    let whole = written(&ty, layout, Some(place), vec![(field.clone(), value)], syms)?;
    Ok((target(place)?, ty, whole))
}

fn has_slices(loc: &Loc) -> bool {
    !matches!(loc.space, Space::Vreg(_)) && loc.lane.is_none()
}

/// `reg { 0x0: status Status, ... }`, after the word.
pub fn block_type(syms: &mut Symbols, it: &mut ContextIterator<'_>) -> Result<CarlaType, String> {
    let Some(Block(Brace, body)) = it.next() else {
        return Err("a peripheral is `reg { 0x0: status Status, ... }`".into());
    };
    let mut registers: Vec<Register> = vec![];
    for part in expressions::split_args(body)? {
        let register = read_register(syms, part)?;
        if registers.iter().any(|r| r.name == register.name) {
            return Err(format!("the peripheral has two registers `{}`", register.name));
        }
        registers.push(register);
    }
    if registers.is_empty() {
        return Err("a peripheral needs at least one register: `reg { 0x0: status Status }`".into());
    }
    let names: Vec<&str> = registers.iter().map(|r| r.name.as_str()).collect();
    let id = format!("reg {{ {} }}", names.join(", "));
    Ok(typed(id, Symbol::Block(Rc::new(BlockDef { registers }))))
}

/// `0x8: ro data uint8` or `0x20: channels .[Channel; 4] step 0x10`
fn read_register(syms: &mut Symbols, part: &[Context]) -> Result<Register, String> {
    const HOW: &str = "a register of a peripheral is its offset, its name (that isn't a word of the language) and its type: `0x4: baud uint16` or `0x8: channels .[Channel; 4] step 0x10`";
    let [Common(offset), Common(colon), rest @ ..] = part else {
        return Err(HOW.into());
    };
    let offset = reg::number(&offset.kind).filter(|_| colon.kind == Colon).ok_or(HOW)?;
    let word = |c: Option<&Context>| match c {
        Some(Common(Token { kind: Identifier(id), .. })) => Some(id.clone()),
        _ => None,
    };
    let mut it = ContextIterator::new(rest, 0);
    let mut name = word(it.next()).ok_or(HOW)?;
    let mut access = Access::Rw;
    // `ro uint8` is a register called `ro`
    if let (Some(special), Some(real), Some(_)) = (Access::parse(&name), word(it.peek()), it.peek_nth(1)) {
        it.next();
        (access, name) = (special, real);
    }
    let Some(Common(token)) = it.next() else {
        return Err(HOW.into());
    };
    let Node::InternalType(mut ty) = types::work(token, syms, &mut it)? else {
        return Err(HOW.into());
    };
    let count = match ty.dim.as_slice() {
        [] => None,
        [n] if *n > 0 && ty.levels == 0 => Some(*n),
        _ => return Err(format!("`{name}` is a list with a size: `.[T; 4]`")),
    };
    ty.dim.clear();
    let ty = ty.plain();

    let step = match it.next() {
        None => None,
        Some(Common(t)) if t.kind == Identifier("step".into()) => match it.next() {
            Some(Common(n)) => Some(reg::number(&n.kind).filter(|n| *n > 0).ok_or("after `step` goes the number of bytes from one to the next")?),
            _ => return Err("after `step` goes the number of bytes from one to the next".into()),
        },
        _ => return Err(HOW.into()),
    };
    if it.remaining() > 0 {
        return Err(HOW.into());
    }

    let block = ty.block_def().is_some();
    if !block && (ty.levels > 0 || !(ty.layout_def().is_some() || expressions::is_register_int(&ty))) {
        return Err(format!(
            "`{name}` is a `{}`: a register is an integer of up to 64 bits or has fields (`reg[8] {{ ... }}`), and `reg {{ ... }}` is a block of them",
            ty.to_string()
        ));
    }
    if block && access != Access::Rw {
        return Err(format!("`ro` and `wo` are for a register, and `{name}` is a block"));
    }
    let many = match (count, step) {
        (None, None) => None,
        (None, Some(_)) => return Err("`step` is for a list: `.[T; 4] step 0x10`".into()),
        (Some(_), None) if block => return Err(format!("`{name}` needs the bytes from one block to the next: `.[T; 4] step 0x10`")),
        (Some(n), None) => Some((n, expressions::type_layout(&ty)?.0)),
        (Some(n), Some(step)) => Some((n, step)),
    };
    Ok(Register { name, offset, ty, access, many })
}

/// A pointer to a register with fields is that register: `self` in an `extend Status`, or the `p` of a function.
pub fn pointed(place: &Expr) -> Option<Expr> {
    let mut ty = expressions::as_pointer(&place.ty())?;
    if ty.levels != 1 {
        return None;
    }
    ty.levels = 0;
    ty.layout_def()?;
    Some(Expr::Live(Box::new(place.clone()), Access::Rw, ty))
}

/// The pointer to a register: what a method gets as its `self`.
pub fn address(place: &Expr, syms: &Symbols) -> Result<Option<Expr>, String> {
    match place {
        Expr::Live(ptr, ..) => Ok(Some((**ptr).clone())),
        Expr::Reg(loc, ty) if ty.layout_def().is_some() => match loc.space {
            Space::Mem(at) => Ok(Some(cast(int(at as i128, &expressions::builtin(syms, "uint")?), &ty.pointer_to()))),
            _ => Err("this register has no address in the memory, and `self` is a pointer: only a `reg[mem, ...]` has methods (copy it to a variable first, `reg[...].*`)".into()),
        },
        _ => Ok(None),
    }
}

/// The pointer to a block that `place` is, or goes through: `USART0` and `USART0.*`.
pub fn block_of(place: &Expr) -> Option<(Expr, Rc<BlockDef>)> {
    if let Expr::Deref(ptr, ty) = place {
        return ty.block_def().map(|def| ((**ptr).clone(), def));
    }
    let mut ty = expressions::as_pointer(&place.ty())?;
    if ty.levels != 1 {
        return None;
    }
    ty.levels = 0;
    ty.block_def().map(|def| (place.clone(), def))
}

impl BlockDef {
    pub fn wanted(&self, name: &str, ptr: &Expr) -> Result<&Register, String> {
        self.registers.iter().find(|r| r.name == name).ok_or_else(|| {
            let all: Vec<&str> = self.registers.iter().map(|r| r.name.as_str()).collect();
            format!("`{}` has no register `{name}`: it has {}", ptr.ty().to_string(), all.join(", "))
        })
    }
}

/// An address that is already known.
fn known_address(ptr: &Expr) -> Option<i128> {
    match ptr {
        Expr::Integer(v, _) => Some(*v),
        Expr::Cast(x, _) => known_address(x),
        _ => None,
    }
}

/// `ptr.register`, or `ptr.register[index]`: a place, or the address of another block.
pub fn register(ptr: Expr, r: &Register, index: Option<Expr>, syms: &Symbols) -> Result<Expr, String> {
    let word = expressions::builtin(syms, "uint")?;
    let mut offset = r.offset;
    let mut moving = None;
    match (r.many, index) {
        (None, None) => {}
        (None, Some(_)) => unreachable!("an index is only read for a list"),
        (Some((n, _)), None) => return Err(format!("`{}` is a list of {n}: which one? `{}[0]`", r.name, r.name)),
        (Some((n, step)), Some(index)) => match expressions::literal_int(&index) {
            Some(i) if i < 0 || i >= n => return Err(format!("there is no `{}[{i}]`: there are {n}", r.name)),
            Some(i) => offset += i * step,
            None => {
                let index = expressions::cast_value(index, &word, syms)?;
                moving = Some(if step == 1 { index } else { binary(BinOp::Mul, index, int(step, &word), &word) });
            }
        },
    }
    let known = known_address(&ptr);
    let mut at = match known {
        Some(base) => int(base + offset, &word),
        None if offset == 0 => cast(ptr, &word),
        None => binary(BinOp::Add, cast(ptr, &word), int(offset, &word), &word),
    };
    let known = known.filter(|_| moving.is_none()).map(|base| base + offset);
    if let Some(moving) = moving {
        at = binary(BinOp::Add, at, moving, &word);
    }
    if r.ty.block_def().is_some() {
        return Ok(cast(at, &r.ty.pointer_to()));
    }
    place_at(at, known, &r.ty, r.access)
}

/// The register of this type at the address `at`, which is `known` if it is a constant.
fn place_at(at: Expr, known: Option<i128>, ty: &CarlaType, access: Access) -> Result<Expr, String> {
    match known {
        Some(at) => {
            let at = u64::try_from(at).map_err(|_| format!("{at} isn't an address"))?;
            let bits = expressions::type_layout(ty)?.0 as u32 * 8;
            Ok(Expr::Reg(Loc { space: Space::Mem(at), bits, lane: None, access }, ty.clone()))
        }
        None => Ok(Expr::Live(Box::new(cast(at, &ty.pointer_to())), access, ty.clone())),
    }
}

/// `reg[mem, at, ...]`, when the address is an expression: `ty` is what is there.
pub fn at_address(at: Expr, ty: &CarlaType, access: Access, syms: &Symbols) -> Result<Expr, String> {
    let ptr = expressions::cast_value(at, &ty.pointer_to(), syms).map_err(|e| format!("the address: {e}"))?;
    if ty.block_def().is_some() {
        return Ok(ptr);
    }
    place_at(ptr, None, ty, access)
}

/// `reg[mem, 0x25, Control]`: the type goes in the place of the size. Gives it and where it was.
pub fn type_in_location(syms: &mut Symbols, args: &[Context]) -> Result<Option<(CarlaType, usize, usize)>, String> {
    let mut commas = args.iter().enumerate().filter(|(_, c)| matches!(c, Common(t) if t.kind == Comma)).map(|(i, _)| i);
    let Some(from) = commas.nth(1).map(|i| i + 1) else {
        return Ok(None);
    };
    let to = commas.next().unwrap_or(args.len());
    let Some(Common(first)) = args.get(from) else {
        return Ok(None);
    };
    // written there: `reg[mem, 0x6E, reg[8] { 0: enabled }]`
    if first.kind == Keyword(Keywords::Reg) {
        let mut it = ContextIterator::new(&args[from + 1..to], 0);
        let Node::InternalType(ty) = types::work(first, syms, &mut it)? else {
            return Ok(None);
        };
        return match it.remaining() {
            0 => Ok(Some((ty, from, to))),
            _ => Err("unexpected tokens after the type of the register".into()),
        };
    }
    let Identifier(id) = &first.kind else {
        return Ok(None);
    };
    if matches!(id.as_str(), "ro" | "wo" | "rw") {
        return Ok(None);
    }
    let path = args[from..to].iter().any(|c| matches!(c, Common(t) if t.kind == Dot));
    let mut it = ContextIterator::new(&args[from + 1..to], 0);
    let ty = match types::parse_path(first, syms, &mut it) {
        Ok(ty) if it.remaining() == 0 => ty,
        Err(e) if path => return Err(e),
        _ => return Ok(None),
    };
    match ty.layout_def().is_some() || ty.block_def().is_some() {
        true => Ok(Some((ty, from, to))),
        false => Err(format!("`{}` doesn't say its bits: a register takes a size or a type like `reg[8] {{ ... }}` or `reg {{ ... }}`", ty.to_string())),
    }
}
