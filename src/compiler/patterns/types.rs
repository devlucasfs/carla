use crate::{
    compiler::{
        abi, charsert,
        iterator::ContextIterator,
        nesting::{self, Context},
        node::Node,
        patterns::{bits::{self, BlockDef, EnumDef, Layout}, namespace},
        scanner::{
            BitOp::OR,
            Keywords,
            MathOp::Star,
            PBB::{Brace, Bracket},
            Scanner, Token,
            TokenKind::{
                self, BitOperator, Comma, Dot, Identifier, Keyword, MathOperator, Note as NoteTok, Semi,
                Wild,
            },
        },
        symbols::{
            Symbol::{self, BType, TypeAlias},
            Symbols,
        },
        visitor,
    },
    morgana::MorganaType::{self, Tuple},
    utils::compiler_outputs::CompilerOutputs,
};

use std::{ops::Deref, rc::Rc};

pub const ANY_DIM: i128 = -1;

#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub id: String,
    pub symbol: Symbol,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Variadic {
    Typed(CarlaType),
    Any,
}

/// What a type looks like when it can be built with `T { ... }`.
/// Only arrays and tuples have one.
#[derive(Debug, Clone)]
pub enum Shape {
    /// `.[T; N]`: `len` values, all of type `elem`.
    Array { len: i128, elem: CarlaType },
    /// `|A, B, C|`: one value per tuple member, in order.
    Tuple(Vec<CarlaType>),
}

impl Shape {
    /// How many values the `{ ... }` must contain.
    pub fn len(&self) -> i128 {
        match self {
            Shape::Array { len, .. } => *len,
            Shape::Tuple(items) => items.len() as i128,
        }
    }

    /// Type expected for the value at position `i`.
    pub fn elem(&self, i: usize) -> &CarlaType {
        match self {
            Shape::Array { elem, .. } => elem,
            Shape::Tuple(items) => &items[i],
        }
    }
}

/// Go-like note attached to a tuple member: |string `id:"name"`, byte `id:"age"`|
/// Written as space separated `key:"value"` pairs. The value accepts `\"` and `\\`.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub raw: String,
    pub pairs: Vec<(String, String)>,
}

impl Note {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let bytes = raw.as_bytes();
        let mut pairs: Vec<(String, String)> = vec![];
        let mut i = 0;

        loop {
            while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }

            let start = i;
            while i < bytes.len() && !matches!(bytes[i], b':' | b'"' | b' ' | b'\t') {
                i += 1;
            }
            let key = &raw[start..i];

            if key.is_empty() {
                return Err(format!("note `{raw}`: expected a key before `:`"));
            }
            if bytes.get(i) != Some(&b':') {
                return Err(format!("note `{raw}`: expected `:` after the key `{key}`"));
            }
            if bytes.get(i + 1) != Some(&b'"') {
                return Err(format!(
                    "note `{raw}`: the value of `{key}` has to be a quoted string (`{key}:\"...\"`)"
                ));
            }
            i += 2;

            let mut value = String::new();
            loop {
                match bytes.get(i) {
                    Some(b'"') => break,
                    Some(b'\\') => match bytes.get(i + 1) {
                        Some(&c @ (b'"' | b'\\')) => {
                            value.push(char::from(c));
                            i += 2;
                        }
                        _ => {
                            return Err(format!(
                                "note `{raw}`: only `\\\"` and `\\\\` are valid escapes"
                            ));
                        }
                    },
                    Some(_) => {
                        let ch = raw[i..].chars().next().unwrap();
                        value.push(ch);
                        i += ch.len_utf8();
                    }
                    None => {
                        return Err(format!("note `{raw}`: unterminated value for `{key}`"));
                    }
                }
            }
            i += 1;

            if pairs.iter().any(|(k, _)| k == key) {
                return Err(format!("note `{raw}`: the key `{key}` appears twice"));
            }
            pairs.push((key.to_string(), value));

            if i < bytes.len() && !matches!(bytes[i], b' ' | b'\t') {
                return Err(format!("note `{raw}`: expected a space between the pairs"));
            }
        }

        if pairs.is_empty() {
            return Err("an empty note (``) is useless, remove it".into());
        }

        Ok(Self {
            raw: raw.to_string(),
            pairs,
        })
    }

    /// Like Go's `StructTag.Lookup`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// A list that is shared until someone changes it: the copy of a type is a counter, and not all of the
/// types inside of it. The ones of a big program have hundreds, and are copied for every name that is read.
#[derive(Debug)]
pub struct Shared<T>(Option<Rc<Vec<T>>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Shared(None)
    }
}

impl<T> From<Vec<T>> for Shared<T> {
    fn from(items: Vec<T>) -> Self {
        Shared((!items.is_empty()).then(|| Rc::new(items)))
    }
}

impl<T> FromIterator<T> for Shared<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        items.into_iter().collect::<Vec<_>>().into()
    }
}

impl<T> Deref for Shared<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.0.as_ref().map_or(&[], |items| items.as_slice())
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a == b,
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl<'a, T> IntoIterator for &'a Shared<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CarlaType {
    pub tuple: Shared<CarlaType>,
    /// Either empty (no member has a note) or parallel to `tuple`.
    pub notes: Shared<Option<Note>>,
    pub levels: usize,
    pub base: Option<Base>,
    pub dim: Vec<i128>,
}

/// Notes are metadata: they never change a type's identity, so
/// `|string `id:"name"`|` and `|string|` are the same type.
impl PartialEq for CarlaType {
    fn eq(&self, other: &Self) -> bool {
        self.tuple == other.tuple
            && self.levels == other.levels
            && self.base == other.base
            && self.dim == other.dim
    }
}

impl CarlaType {
    pub fn from<T: ToString>(data: T, syms: &mut Symbols) -> Self {
        let mut scan = Scanner::new(data.to_string());
        scan.read();
        let contexts = nesting::work(scan.tokens);
        let nodes = visitor::run(&contexts, syms).0;

        syms.pop_scope();

        let err = format!(
            "{} isn't a valid carla type. You can't make a `from`",
            data.to_string()
        );

        if nodes.len() != 1 {
            CompilerOutputs::fatal_internal(&err);
        }

        let Node::InternalType(data) = nodes.get(0).unwrap() else {
            CompilerOutputs::fatal_internal(err);
            unreachable!();
        };

        data.clone()
    }

    pub fn from_basic<T: ToString>(data: T) -> Self {
        let mut syms = Symbols::new();
        charsert::append(&mut syms);

        let mut scan = Scanner::new(data.to_string());
        scan.read();
        let contexts = nesting::work(scan.tokens);
        let nodes = visitor::run(&contexts, &mut syms).0;

        let err = format!(
            "{} isn't a valid carla type. You can't make a `from`",
            data.to_string()
        );

        if nodes.len() != 1 {
            CompilerOutputs::fatal_internal(&err);
        }

        let Node::InternalType(data) = nodes.get(0).unwrap() else {
            CompilerOutputs::fatal_internal(err);
            unreachable!();
        };

        data.clone()
    }

    /// The type `T` of a function with concepts, which only who calls it knows.
    pub fn opaque(name: &str) -> Self {
        Self {
            base: Some(Base { id: name.to_string(), symbol: Symbol::Opaque }),
            ..Default::default()
        }
    }

    /// `T` itself, and not a pointer to it.
    pub fn is_opaque(&self) -> bool {
        self.levels == 0
            && self.tuple.is_empty()
            && self.dim.is_empty()
            && matches!(&self.base, Some(Base { symbol: Symbol::Opaque, .. }))
    }

    pub fn base_id(&self) -> Option<&str> {
        self.base.as_ref().map(|b| b.id.as_str())
    }

    pub fn tuple_items(&self) -> Option<&[CarlaType]> {
        if self.levels > 0 || !self.dim.is_empty() {
            return None;
        }

        if !self.tuple.is_empty() {
            return Some(&self.tuple);
        }

        match &self.base {
            Some(Base {
                symbol: TypeAlias(inner),
                ..
            }) => inner.tuple_items(),
            _ => None,
        }
    }

    /// Notes of the tuple members (aliases are followed). Same length as `tuple_items`.
    /// `None` when the type isn't a tuple or no member has a note.
    pub fn tuple_notes(&self) -> Option<&[Option<Note>]> {
        if self.levels > 0 || !self.dim.is_empty() {
            return None;
        }

        if !self.tuple.is_empty() {
            return (!self.notes.is_empty()).then_some(&*self.notes);
        }

        match &self.base {
            Some(Base {
                symbol: TypeAlias(inner),
                ..
            }) => inner.tuple_notes(),
            _ => None,
        }
    }

    /// Index of the first member whose note has `key:"value"`.
    pub fn member_by_note(&self, key: &str, value: &str) -> Option<usize> {
        self.tuple_notes()?
            .iter()
            .position(|n| n.as_ref().and_then(|n| n.get(key)) == Some(value))
    }

    /// Is a value of this type one of the other too? `half` is another name of `float16`, and nothing has to be changed.
    /// What you name with `using` is a type of its own.
    pub fn is_same(&self, other: &CarlaType) -> bool {
        let (a, b) = (self.to_string(), other.to_string());
        a == b || first_names(&a) == first_names(&b) || {
            // `.[int; 2] { 1, 2 }` gives the tuple, and the place for it can say that it's an array
            let value = |ty: &CarlaType| CarlaType { levels: 0, ..ty.clone() };
            let (one, two) = (value(self), value(other));
            self.levels == other.levels
                && (one.is_sized_array() || two.is_sized_array())
                && one.shape().is_some()
                && two.shape().is_some()
                && one.as_tuple().same_items(&two.as_tuple())
        }
    }

    fn is_sized_array(&self) -> bool {
        matches!(self.shape(), Some(Shape::Array { len, .. }) if len >= 0)
    }

    fn same_items(&self, other: &CarlaType) -> bool {
        let (Some(a), Some(b)) = (self.tuple_items(), other.tuple_items()) else { return false };
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| first_names(&a.to_string()) == first_names(&b.to_string()))
    }

    pub fn to_string(&self) -> String {
        let mut result = String::new();

        if !self.tuple.is_empty() {
            result.push('|');

            for (i, ty) in self.tuple.iter().enumerate() {
                if i > 0 {
                    result.push_str(", ");
                }

                result.push_str(&ty.to_string());

                if let Some(Some(note)) = self.notes.get(i) {
                    result.push_str(&format!(" `{}`", note.raw));
                }
            }

            result.push('|');
        } else if let Some(base) = &self.base {
            result.push_str(&abi::display_name(&base.id));
        } else {
            result.push_str("| |");
        }

        for dim in &self.dim {
            if *dim == ANY_DIM {
                result.push_str("[N]");
            } else {
                result.push_str(&format!("[{dim}]"));
            }
        }

        for _ in 0..self.levels {
            result.push('*');
        }

        result
    }

    /// `id` may be a plain name written from inside a namespace (a sibling of the namespace we
    /// are in); `base.id` always keeps the resolved symbol.
    pub fn named(id: &str, syms: &Symbols) -> Option<Self> {
        Self::of_symbol(syms.resolve(id).unwrap_or_else(|| id.to_string()), syms)
    }

    /// The type of a symbol that is already resolved.
    pub fn of_symbol(name: String, syms: &Symbols) -> Option<Self> {
        let symbol = syms.lookup(&name)?;
        if !matches!(symbol, BType(_) | TypeAlias(_)) {
            return None;
        }

        Some(Self {
            base: Some(Base {
                id: name,
                symbol: symbol.clone(),
            }),
            ..Default::default()
        })
    }

    /// Itself or what its aliases are, when it's a plain value.
    fn plain_symbol(&self) -> Option<&Symbol> {
        if self.levels > 0 || !self.dim.is_empty() || !self.tuple.is_empty() {
            return None;
        }
        match &self.base.as_ref()?.symbol {
            TypeAlias(inner) => inner.plain_symbol(),
            other => Some(other),
        }
    }

    pub fn enum_def(&self) -> Option<Rc<EnumDef>> {
        match self.plain_symbol()? {
            Symbol::Enum(def) => Some(def.clone()),
            _ => None,
        }
    }

    pub fn layout_def(&self) -> Option<Rc<Layout>> {
        match self.plain_symbol()? {
            Symbol::Layout(def) => Some(def.clone()),
            _ => None,
        }
    }

    pub fn block_def(&self) -> Option<Rc<BlockDef>> {
        match self.plain_symbol()? {
            Symbol::Block(def) => Some(def.clone()),
            _ => None,
        }
    }

    pub fn untyped_ptr() -> Self {
        Self {
            levels: 1,
            ..Default::default()
        }
    }

    pub fn pointer_to(&self) -> Self {
        let mut t = self.clone();
        t.levels += 1;
        t
    }

    /// `.[T; len]` of this `T`. The `*`s of a type are after its sizes (`.[int; 3]*`), so the ones of an element, in
    /// `.[int*; 3]`, go inside of a base that has no name of its own.
    pub fn in_array(self, len: i128) -> Self {
        let mut array = match self.levels {
            0 => self,
            _ => Self {
                base: Some(Base { id: self.to_string(), symbol: TypeAlias(Box::new(self)) }),
                ..Default::default()
            },
        };
        array.dim.insert(0, len);
        array
    }

    /// The pointer that the elements of this array are (see `in_array`).
    pub fn pointer_inside(&self) -> Option<&CarlaType> {
        match &self.base {
            Some(Base { id, symbol: TypeAlias(inner) }) if id.ends_with('*') => Some(inner),
            _ => None,
        }
    }

    /// The type of an element of this array.
    pub fn item(&self) -> Self {
        let mut item = self.clone();
        item.dim.remove(0);
        item.plain()
    }

    /// Without the base of `in_array`, when it isn't an array anymore.
    pub fn plain(self) -> Self {
        match self.pointer_inside().filter(|_| self.dim.is_empty()) {
            Some(inner) => Self { levels: inner.levels + self.levels, ..inner.clone() },
            None => self,
        }
    }

    pub fn variadic_of(elem: &CarlaType, syms: &Symbols) -> Result<CarlaType, String> {
        let count = Self::named("ulong", syms)
            .ok_or("variadic parameters need the `ulong` type in scope")?;

        Ok(CarlaType {
            tuple: vec![count, elem.pointer_to()].into(),
            ..Default::default()
        })
    }

    pub fn variadic_dyn(syms: &Symbols) -> Result<CarlaType, String> {
        let count = Self::named("ulong", syms)
            .ok_or("variadic parameters need the `ulong` type in scope")?;

        let names = Self::named("string", syms)
            .ok_or("`[]dyn` needs the `string` type in scope (import it)")?
            .pointer_to();

        Ok(CarlaType {
            tuple: vec![count, names, Self::from_basic("generic_ptr")].into(),
            ..Default::default()
        })
    }

    /// Shape used by `T { ... }`. `None` when the type can't be built that way
    /// (plain types, pointers, pointers to arrays, the empty tuple).
    /// Type aliases are followed, so `using v3 = .[float; 3];` works too.
    pub fn shape(&self) -> Option<Shape> {
        if self.levels > 0 {
            return None;
        }

        if let Some(&len) = self.dim.first() {
            return Some(Shape::Array { len, elem: self.item() });
        }

        if !self.tuple.is_empty() {
            return Some(Shape::Tuple(self.tuple.to_vec()));
        }

        match &self.base {
            Some(Base {
                symbol: TypeAlias(inner),
                ..
            }) => inner.shape(),
            _ => None,
        }
    }

    /// An array seen as a tuple: `.[int32; 3]` -> `|int32, int32, int32|`
    /// (the layout is the same). Any other type comes back unchanged.
    /// Only call it on a fully sized array (it makes one member per element).
    pub fn as_tuple(&self) -> CarlaType {
        match self.shape() {
            Some(Shape::Array { len, elem }) => CarlaType {
                tuple: vec![elem.as_tuple(); len as usize].into(),
                ..Default::default()
            },
            _ => self.clone(),
        }
    }

    pub fn to_morgana(&self) -> MorganaType {
        if self.levels > 0 {
            return MorganaType::Ptr;
        }

        // an array is as many values in a row
        if let Some(len) = self.dim.first().filter(|len| **len >= 0) {
            return Tuple(vec![self.item().to_morgana(); *len as usize]);
        }

        if let Some(base) = &self.base {
            match &base.symbol {
                BType(btype) => return btype.clone(),
                TypeAlias(alias) => return alias.to_morgana(),
                Symbol::Enum(def) => return MorganaType::UInteger(def.bits as _),
                Symbol::Layout(def) => return MorganaType::UInteger(def.bits as _),
                // `.name`, that still has no type
                Symbol::Const(..) | Symbol::Block(_) => return MorganaType::Void,
                Symbol::Opaque => return MorganaType::Ptr,
                _ => unreachable!(),
            }
        }

        if self.tuple.len() > 0 {
            let mut tuple = vec![];
            for ty in &self.tuple {
                tuple.push(ty.to_morgana());
            }
            return Tuple(tuple);
        }

        unreachable!()
    }
}

/// The names of the language that are only another name of the same type.
fn first_name(name: &str) -> &str {
    match name {
        "ibyte" | "int8" => "byte",
        "ubyte" => "uint8",
        "short" | "ishort" => "int16",
        "ushort" => "uint16",
        "word" | "iword" => "int32",
        "uword" => "uint32",
        "long" | "ilong" => "int64",
        "ulong" => "uint64",
        "half" => "float16",
        "float" => "float32",
        "double" => "float64",
        other => other,
    }
}

fn first_names(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut rest = ty;
    while let Some(c) = rest.chars().next() {
        let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
        let size = if is_word(c) { rest.find(|c| !is_word(c)).unwrap_or(rest.len()) } else { c.len_utf8() };
        out += first_name(&rest[..size]);
        rest = &rest[size..];
    }
    out
}

/// Token alone: can it start a type? (`.` is decided by `starts_type`, it needs lookahead.)
pub fn starts_with(kind: &TokenKind) -> bool {
    matches!(kind, BitOperator(OR) | Identifier(_))
}

/// `true` when `token` (already read) starts a type, looking at what follows.
/// A `.` only starts one when a non-empty `[...]` comes right after it (`.[T; N]`),
/// so `.(1 + 3) * 2` and friends are still expressions.
pub fn starts_type(token: &Token, iterator: &mut ContextIterator<'_>) -> bool {
    match token.kind {
        Dot => matches!(
            iterator.peek(),
            Some(Context::Block(Bracket, ctx)) if !ctx.is_empty()
        ),
        ref kind => starts_with(kind),
    }
}

pub fn work(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    if token.kind == BitOperator(OR) {
        let mut tuple = parse_tuple(syms, iterator)?;
        // `|int, byte|*`
        if let Node::InternalType(ty) = &mut tuple {
            while !iterator.half && matches!(iterator.peek(), Some(Context::Common(t)) if t.kind == MathOperator(Star)) {
                iterator.next();
                ty.levels += 1;
            }
        }
        return Ok(tuple);
    }

    if token.kind == Keyword(Keywords::Reg) {
        return match iterator.peek() {
            Some(Context::Block(Brace, _)) => bits::block_type(syms, iterator),
            _ => bits::layout_type(syms, iterator),
        }
        .map(Node::InternalType);
    }
    if matches!(&token.kind, Identifier(id) if id == "enum") {
        if let Some(ty) = bits::enum_after(iterator) {
            return ty.map(Node::InternalType);
        }
    }

    // `.[T; N]`: the leading `.` is the token we were given
    if token.kind == Dot {
        return parse_array_body(syms, iterator).map(Node::InternalType);
    }

    parse_base(token, syms, iterator, true).map(Node::InternalType)
}

/// A type that is a whole statement. In `T { ... }` it isn't: that builds a value, which is an expression.
pub fn alone(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let ty = work(token, syms, iterator)?;
    match iterator.peek() {
        Some(Context::Block(Brace, _)) => Err("a type with `{ ... }` is a value".into()),
        _ => Ok(ty),
    }
}

/// Parses a full type in any type position: `.[T; N]`, a tuple or a base type.
fn parse_type(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<CarlaType, String> {
    if let Some(arr) = parse_array(syms, iterator)? {
        return Ok(arr);
    }

    let Some(Context::Common(token)) = iterator.next() else {
        return Err("Expected a type".into());
    };

    match work(token, syms, iterator)? {
        Node::InternalType(t) => Ok(t),
        _ => unreachable!(),
    }
}

/// Parses `.[T; N]`. Every array type starts with `.`.
///
/// The size `N` is inserted as the OUTERMOST dimension of `T`, so
/// `.[.[int; 3]; 4]` is the same as `int[4][3]`. A `*` suffix makes it a
/// pointer to the array (`.[int; 3]*`).
///
/// Returns `Ok(None)` when the next token is not a `.` (so `[]T`, the
/// variadic, is left for `parse_variadic`).
pub fn parse_array(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Option<CarlaType>, String> {
    if !matches!(iterator.peek(), Some(Context::Common(t)) if t.kind == Dot) {
        return Ok(None);
    }

    iterator.next(); // consume the `.`
    parse_array_body(syms, iterator).map(Some)
}

/// The `[T; N]` part (and the optional `*`s) of an array type, after its `.`.
fn parse_array_body(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<CarlaType, String> {
    let usage = "Expected `.[type; size]` (e.g. `.[int; 4]`)";

    let ctx = match iterator.peek() {
        Some(Context::Block(Bracket, ctx)) if !ctx.is_empty() => ctx,
        _ => return Err(usage.into()),
    };

    let Some(split) = ctx
        .iter()
        .position(|c| matches!(c, Context::Common(t) if t.kind == Semi))
    else {
        return Err(usage.into());
    };

    let mut inner = ContextIterator::new(&ctx[..split], 0);
    let elem = parse_type(syms, &mut inner)?;
    if inner.peek().is_some() {
        return Err(format!("Unexpected tokens after the element type. {usage}"));
    }

    if elem.is_opaque() {
        return Err(format!(
            "an array can't have a `{}` inside: its size is only known by who calls the function",
            elem.to_string()
        ));
    }

    // Size
    let size = match &ctx[split + 1..] {
        [Context::Common(t)] => match &t.kind {
            TokenKind::Integer(i)
            | TokenKind::Octal(i)
            | TokenKind::Hexa(i)
            | TokenKind::BinaryLiteral(i, _) => *i,
            // `.[int32; size]` with a `const size`, or else `.[int32; N]`: any length
            Identifier(id) => syms.constant_size(id).unwrap_or(ANY_DIM),
            _ => return Err("Array size must be an Integer or a name (e.g. `N`)".into()),
        },
        _ => return Err("Array size requires exactly one Integer".into()),
    };

    if size < 0 && size != ANY_DIM {
        return Err("Array size can't be negative".into());
    }

    iterator.next(); // consume the `[...]` block

    let mut elem = elem.in_array(size);

    // `.[int; 3]*` -> pointer to the array
    while let Some(Context::Common(tk)) = iterator.peek() {
        if tk.kind != MathOperator(Star) {
            break;
        }
        iterator.next();
        elem.levels += 1;
    }

    Ok(elem)
}

pub fn parse_variadic(
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Option<(Variadic, CarlaType)>, String> {
    match iterator.peek() {
        Some(Context::Block(Bracket, ctx)) if ctx.is_empty() => {}
        _ => return Ok(None),
    }

    iterator.next();

    if let Some(Context::Common(token)) = iterator.peek() {
        if matches!(&token.kind, Identifier(id) if id == "dyn") {
            iterator.next();
            return Ok(Some((Variadic::Any, CarlaType::variadic_dyn(syms)?)));
        }
    }

    let elem = parse_type(syms, iterator)?;
    let ty = CarlaType::variadic_of(&elem, syms)?;

    Ok(Some((Variadic::Typed(elem), ty)))
}

pub fn parse_path(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<CarlaType, String> {
    parse_base(token, syms, iterator, false)
}

fn parse_tuple(syms: &mut Symbols, iterator: &mut ContextIterator<'_>) -> Result<Node, String> {
    let mut types = Vec::new();
    let mut notes: Vec<Option<Note>> = Vec::new();

    loop {
        // `|*|` -> the wild (empty) tuple
        if let Some(Context::Common(token)) = iterator.peek() {
            if token.kind == Wild {
                iterator.next();

                let Some(Context::Common(close)) = iterator.next() else {
                    return Err("Expected '|' after the wild operator in tuple type".into());
                };

                if close.kind != BitOperator(OR) {
                    return Err("Expected '|' after the wild operator in tuple type".into());
                }

                return Ok(Node::InternalType(CarlaType::default()));
            }
        }

        let ty = parse_type(syms, iterator)?;
        if ty.is_opaque() {
            return Err(format!(
                "a tuple can't have a `{0}` inside: its size is only known by who calls the function \
                 (a `{0}*` can be)",
                ty.to_string()
            ));
        }
        types.push(ty);

        // optional Go-like note right after the member type: |string `id:"name"`|
        let note = match iterator.peek() {
            Some(Context::Common(Token {
                kind: NoteTok(raw), ..
            })) => {
                let note = Note::parse(raw)?;
                iterator.next();
                Some(note)
            }
            _ => None,
        };
        notes.push(note);

        let Some(next) = iterator.peek() else {
            return Err("Expected ',' or '|' after tuple type".into());
        };

        let Context::Common(token) = next else {
            return Err("Expected ',' or '|' after tuple type".into());
        };

        _ = match token.kind {
            Comma => iterator.next(),
            BitOperator(OR) => {
                iterator.next();
                break;
            }
            // `|int, |byte, int||`: it closes two tuples
            TokenKind::Or => {
                if iterator.half {
                    iterator.next();
                }
                iterator.half = !iterator.half;
                break;
            }
            _ => {
                return Err(format!("Expected ',' or '|', found {:?}", token.kind));
            }
        };
    }

    if notes.iter().all(Option::is_none) {
        notes.clear();
    }

    Ok(Node::InternalType(CarlaType {
        tuple: types.into(),
        notes: notes.into(),
        ..Default::default()
    }))
}

fn parse_base(
    token: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
    strict: bool,
) -> Result<CarlaType, String> {
    let Identifier(id) = &token.kind else {
        return Err(format!("Expected type identifier, found {:?}", token.kind));
    };

    // `@typeof(value)` and the other type builtins (see `compiler::builtin`)
    if let Some(run) = crate::compiler::builtin::ty(id) {
        let Some(Context::Block(crate::compiler::scanner::PBB::Paren, body)) = iterator.next() else {
            return Err(format!("`{id}` needs its arguments between parentheses: `{id}(...)`"));
        };
        let args = crate::compiler::builtin::Args::new(id, body.as_slice())?;
        let mut ty = run(&args, syms).map_err(|e| format!("{id}: {e}"))?;

        // `@typeof(v)*`
        while let Some(Context::Common(Token {
            kind: MathOperator(Star),
            ..
        })) = iterator.peek()
        {
            iterator.next();
            ty.levels += 1;
        }

        return Ok(ty);
    }

    // the `T` of a function with concepts
    if let Some(mut ty) = syms.type_var(id).cloned() {
        if strict && matches!(iterator.peek(), Some(Context::Common(t)) if t.kind == Dot) {
            return Err(format!("there are no types inside of `{id}`"));
        }
        while matches!(iterator.peek(), Some(Context::Common(t)) if t.kind == MathOperator(Star)) {
            iterator.next();
            ty.levels += 1;
        }
        return Ok(ty);
    }

    // `ns.T` / `ns.inner.T` (consumes the path), or a plain `T`, which is looked up from the
    // namespace we are in: a sibling type doesn't need the namespace in front of it.
    let (name, label) = match namespace::read_path(id, syms, iterator)? {
        Some(found) => found,
        None => (syms.resolve(id).unwrap_or_else(|| id.clone()), id.clone()),
    };
    // `set_symbol! T2 = T;` -> `T2` is `T`
    let name = syms.real_name(&name);

    let Some(symbol) = syms.lookup(&name) else {
        if let Some(why) = syms.ambiguity(id) {
            return Err(why);
        }
        return Err(charsert::missing_wide(&label).unwrap_or(format!("Unknown type: {label}")));
    };

    if !matches!(symbol, BType(_) | TypeAlias(_)) {
        return Err(format!("Unknown type: {label}"));
    }

    let mut ty = CarlaType {
        base: Some(Base {
            id: name,
            symbol: symbol.clone(),
        }),
        ..Default::default()
    };

    while let Some(Context::Common(dot)) = iterator.peek() {
        if dot.kind != Dot {
            break;
        }

        let backup = iterator.position();
        iterator.next();

        let err = "Expected an identifier after '.'";
        let Some(Context::Common(member)) = iterator.next() else {
            return Err(err.into());
        };
        let Identifier(member_id) = &member.kind else {
            return Err(err.into());
        };

        let full = abi::extension_symbol(&ty, member_id);
        match syms.lookup(&full) {
            Some(s) if matches!(s, BType(_) | TypeAlias(_)) => {
                ty = CarlaType {
                    base: Some(Base {
                        id: full,
                        symbol: s.clone(),
                    }),
                    ..Default::default()
                };
            }
            _ if strict => {
                return Err(format!(
                    "`{member_id}` is not a type inside `{}`",
                    ty.to_string()
                ));
            }
            _ => {
                iterator.def(backup);
                return Ok(ty);
            }
        }
    }

    let mut dimensions = Vec::new();
    loop {
        let Some(op) = iterator.peek() else { break };
        let Context::Block(pbb, ctx) = op else { break };

        if *pbb != Bracket {
            break;
        }

        if ctx.len() != 1 {
            return Err("Array dimension requires exactly one Integer".into());
        }

        let Context::Common(size) = &ctx[0] else {
            return Err("Array dimension must contain an Integer".into());
        };

        match &size.kind {
            TokenKind::Octal(i) | TokenKind::Hexa(i) | TokenKind::BinaryLiteral(i, _) => {
                dimensions.push(*i)
            }
            TokenKind::Integer(i) => dimensions.push(*i),
            Identifier(id) if syms.constant_size(id).is_some() => {
                dimensions.extend(syms.constant_size(id));
            }
            _ => return Err("Array dimension must contain an Integer".into()),
        }
        iterator.next();
    }

    let mut levels = 0;
    while let Some(Context::Common(tk)) = iterator.peek() {
        if tk.kind != MathOperator(Star) {
            break;
        }
        iterator.next();
        levels += 1;
    }

    ty.dim = dimensions;
    ty.levels = levels;
    Ok(ty)
}
