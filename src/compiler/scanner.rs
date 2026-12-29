use std::sync::Mutex;

use crate::{
    compiler::scanner::{
        BinOP::{
            Different, Equals, Greater, GreaterEqual, IterConcat, IterConcatEq, Less, LessEqual,
        }, BitOp::{AND, LSH, NOT, OR, RSH, XOR}, Keywords::{Asm, Atomic, NoPanic, Panic, Thread, Unsafe, Volatile,
            As, Break, Case, Concept, Const, Constexpr, Continue, Default, Defer, Else, Export, Extend, Extern, Fn, For, If, Let, Mut, Namespace, Reg, RegOk, Repeat, Return, SetSymbol, Switch, Syscall, Unfold, Using, Var, While,
        }, MathOp::{IntDiv, Minus, Mod, Plus, Slash, Star}, PBB::{Brace, Bracket, Paren}, TokenKind::{
            And, Arrow, Bang, BinaryLiteral, BinaryOperator, BitOperator, Bool, Close, Colon,
            Comma, CompoundAssign, Dec, Dot, DoubleColon, Float, Hexa, Identifier, Inc, Integer,
            Keyword, MathOperator, Nil, Octal, Open, Or, RunaString, Semi, Sign, Walrus, Wild,
        },
    }, compiler::wide::Big, utils::compiler_outputs::CompilerOutputs,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Keywords {
    As,
    Break,
    Continue,
    If,
    Else,
    Constexpr,
    Case,
    Concept,
    Default,
    Switch,
    Const,
    Let,
    Mut,
    Var,
    Return,
    Syscall,
    Asm,
    Atomic,
    Thread,
    Volatile,
    Panic,
    NoPanic,
    Unsafe,
    Defer,
    Extern,
    Export,
    Namespace,
    SetSymbol,
    For,
    Fn,
    Repeat,
    While,
    Using,
    Unfold,
    Extend,
    Reg,
    RegOk,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MathOp {
    IntDiv,
    Slash,
    Minus,
    Star,
    Plus,
    Mod,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOP {
    GreaterEqual,
    IterConcat,
    IterConcatEq,
    LessEqual,
    Different,
    Greater,
    Equals,
    Less,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AssignOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BitOp {
    LSH,
    RSH,
    NOT,
    XOR,
    AND,
    OR,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PBB {
    Bracket,
    Paren,
    Brace,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    BinaryOperator(BinOP),
    CompoundAssign(AssignOp),
    MathOperator(MathOp),
    RunaString(String),
    Identifier(String),
    BitOperator(BitOp),
    Keyword(Keywords),
    String(String),
    /// Go-like raw note: `id:"name" json:"x"` (no escapes, single line).
    Note(String),
    Integer(i128),
    Octal(i128),
    /// An integer that doesn't fit in the others.
    Big(Big),
    /// The value, and how it was written: a wide float has more digits than a `f64`.
    Float(f64, String),
    Close(PBB),
    Hexa(i128),
    BinaryLiteral(i128, u32),
    Bool(bool),
    Open(PBB),
    DoubleColon,
    Walrus,
    Inc,
    Dec,
    Arrow,
    Colon,
    Comma,
    Sign,
    Semi,
    Bang,
    Wild,
    Dot,
    And,
    Nil,
    Or,
}

pub type FileId = u32;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: isize,
    pub column: isize,
    pub file: FileId,
}

static FILES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// The forward references that Norn adds to a file are in a file of their own, with this after the
/// name of the real one.
pub const FORWARDS: &str = " (forward references)";

pub fn intern_file(path: &str) -> FileId {
    let mut files = FILES.lock().unwrap();
    if let Some(pos) = files.iter().position(|p| *p == path) {
        return pos as FileId;
    }
    files.push(Box::leak(path.to_owned().into_boxed_str()));
    (files.len() - 1) as FileId
}

pub fn file_path(id: FileId) -> &'static str {
    FILES.lock().unwrap()[id as usize]
}

#[derive(Debug, Clone)]
struct FileFrame {
    file: FileId,
    line: isize,
    line_start: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Scanner {
    pub tokens: Vec<Token>,
    file_stack: Vec<FileFrame>,
    cur_file: FileId,
    bytes: Vec<u8>,
    line: isize,
    line_start: usize,
    tok_start: usize,
    tok_line: isize,
    /// The start of the line, where the last token is, and its column.
    last_column: (usize, usize, isize),
    tok_line_start: usize,
}

const SEMI_TOKEN: &Token = &Token {
    kind: Semi,
    line: 0,
    column: 0,
    file: 0,
};

fn is_keyword(identifier: &str) -> Option<Keywords> {
    match identifier {
        "as" => Some(As),
        "break" => Some(Break),
        "continue" => Some(Continue),
        "if" => Some(If),
        "else" => Some(Else),
        "constexpr" => Some(Constexpr),
        "case" => Some(Case),
        "concept" => Some(Concept),
        "default" => Some(Default),
        "switch" => Some(Switch),
        "const" => Some(Const),
        "mut" => Some(Mut),
        "let" => Some(Let),
        "var" => Some(Var),
        "return" => Some(Return),
        "extern" => Some(Extern),
        "syscall!" => Some(Syscall),
        "asm!" => Some(Asm),
        "atomic!" => Some(Atomic),
        "thread!" => Some(Thread),
        "volatile!" => Some(Volatile),
        "panic!" => Some(Panic),
        "nopanic!" => Some(NoPanic),
        "unsafe!" => Some(Unsafe),
        "set_symbol!" => Some(SetSymbol),
        "extend" => Some(Extend),
        "export" => Some(Export),
        "namespace" => Some(Namespace),
        "unfold" => Some(Unfold),
        "repeat" => Some(Repeat),
        "while" => Some(While),
        "using" | "ns_using" => Some(Using),
        "defer" => Some(Defer),
        "for" => Some(For),
        "fn" => Some(Fn),
        "reg" => Some(Reg),
        "reg_ok" => Some(RegOk),
        _ => None,
    }
}

impl Scanner {
    pub fn new(scan: String) -> Self {
        Self::new_with_path(scan, "<root>".to_string())
    }

    pub fn new_with_path(scan: String, path: String) -> Self {
        let mut s = Self {
            bytes: scan.into_bytes(),
            line: 1,
            last_column: (usize::MAX, 0, 0),
            ..std::default::Default::default()
        };
        s.cur_file = intern_file(&path);
        s
    }

    fn push_file(&mut self, path: String, content_start: usize) {
        self.line -= 1;
        self.file_stack.push(FileFrame {
            file: self.cur_file,
            line: self.line,
            line_start: self.line_start,
        });
        self.cur_file = match path.as_str() {
            "unfolds" => intern_file(&format!("{}{FORWARDS}", file_path(self.cur_file))),
            _ => intern_file(&path),
        };
        self.line = 1;
        self.line_start = content_start;
    }

    fn pop_file(&mut self, idx: usize) {
        match self.file_stack.pop() {
            Some(frame) => {
                self.cur_file = frame.file;
                self.line = frame.line;
                self.line_start = frame.line_start;
            }
            None => self.fatal_at(idx, "@popfile without a matching @pushfile"),
        }
    }

    fn column_of(&self, line_start: usize, idx: usize) -> isize {
        let end = idx.min(self.bytes.len());
        let start = line_start.min(end);
        self.bytes[start..end]
            .iter()
            .filter(|b| (**b & 0xC0) != 0x80)
            .count() as isize
            + 1
    }

    fn newline(&mut self, idx: usize) {
        self.line += 1;
        self.line_start = idx + 1;
    }

    fn push(&mut self, tk: TokenKind) {
        // what Norn expands is a single line, which can be very long: count from the last token
        let column = match self.last_column {
            (line, at, column) if line == self.tok_line_start && at <= self.tok_start => {
                column + self.column_of(at, self.tok_start) - 1
            }
            _ => self.column_of(self.tok_line_start, self.tok_start),
        };
        self.last_column = (self.tok_line_start, self.tok_start, column);
        self.tokens.push(Token {
            line: self.tok_line,
            column,
            file: self.cur_file,
            kind: tk,
        });
    }

    fn fatal_at(&self, idx: usize, msg: impl std::fmt::Display) {
        let col = self.column_of(self.line_start, idx);
        CompilerOutputs::fatal(format!(
            "[{}:{}:{}] {}",
            file_path(self.cur_file),
            self.line,
            col,
            msg
        ));
    }

    fn push_integer(&mut self, digits: &str, radix: u32, kind: fn(i128) -> TokenKind) {
        let token = match i128::from_str_radix(digits, radix) {
            Ok(v) => kind(v),
            Err(_) => TokenKind::Big(Big::parse(digits, radix).unwrap_or_default()),
        };
        self.push(token);
    }

    /// The `e-3` of `1.5e-3`, if there is one at `i`. Returns how many bytes it has.
    fn exponent(&self, i: usize, number: &mut String) -> usize {
        let rest = &self.bytes[i..];
        let sign = matches!(rest.get(1), Some(b'+' | b'-')) as usize;
        let digits = rest.iter().skip(1 + sign).take_while(|b| b.is_ascii_digit()).count();

        if !matches!(rest.first(), Some(b'e' | b'E')) || digits == 0 {
            return 0;
        }
        // `1e5x` is a name glued to a number, not an exponent
        let len = 1 + sign + digits;
        if matches!(rest.get(len), Some(b) if b.is_ascii_alphabetic() || *b == b'_') {
            return 0;
        }

        number.push('e');
        number.extend(rest[1..len].iter().map(|b| char::from(*b)));
        len
    }

    pub fn read(&mut self) {
        let mut i = 0;
        while i < self.bytes.len() {
            let ch = self.bytes[i];
            let second = *self.bytes.get(i + 1).unwrap_or(&0u8);

            self.tok_start = i;
            self.tok_line = self.line;
            self.tok_line_start = self.line_start;

            let binary_prefix = ch == b'0'
                && second == b'b'
                && matches!(self.bytes.get(i + 2), Some(b'0' | b'1'));

            // `-0b11`, `-0x3`, `-0o7`: the minus is its own token, only `-3` is a single one
            let negative_number = ch == b'-'
                && second.is_ascii_digit()
                && !(second == b'0'
                    && match self.bytes.get(i + 2) {
                        Some(b'x' | b'o') => true,
                        Some(b'b') => matches!(self.bytes.get(i + 3), Some(b'0' | b'1')),
                        _ => false,
                    });

            if (ch.is_ascii_digit() && !(second == b'x' || second == b'o' || binary_prefix))
                || negative_number
            {
                i += 1;
                let mut number = String::from(char::from(ch));
                while i < self.bytes.len()
                    && (self.bytes[i].is_ascii_digit()
                        || (!number.contains('.')
                            && self.bytes[i] == b'.'
                            && self.bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit())))
                {
                    number.push(char::from(self.bytes[i]));
                    i += 1;
                }
                i += self.exponent(i, &mut number);

                if number.contains(['.', 'e']) {
                    self.push(Float(number.parse::<f64>().unwrap(), number));
                } else {
                    self.push_integer(&number, 10, Integer);
                }

                continue;
            }

            match ch {
                b'-' if second == b'-'
                    && [Semi, Open(Brace), Close(Brace), Comma]
                        .contains(&self.tokens.last().unwrap_or(SEMI_TOKEN).kind) =>
                {
                    while i < self.bytes.len() && self.bytes[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }

                b'\n' | b'\r' | b' ' | b'\t' => {
                    if ch == b'\n' {
                        self.newline(i);
                    }

                    i += 1;
                    continue;
                }

                b'.' if second.is_ascii_digit() => {
                    i += 1;
                    let mut number = String::from("0.");
                    while i < self.bytes.len() && self.bytes[i].is_ascii_digit() {
                        number.push(char::from(self.bytes[i]));
                        i += 1;
                    }
                    i += self.exponent(i, &mut number);

                    self.push(Float(number.parse::<f64>().unwrap(), number));
                    continue;
                }

                b'-' if negative_number => {
                    i += 1;
                    let mut number = String::from("-");
                    while self.bytes[i].is_ascii_digit() {
                        number.push(char::from(self.bytes[i]));
                        i += 1;
                    }

                    self.push_integer(&number, 10, Integer);
                    continue;
                }

                b'.' if second == b'.' && self.bytes.get(i + 2) == Some(&b'=') => {
                    i += 2;
                    self.push(BinaryOperator(IterConcatEq))
                }

                b'.' if second == b'.' => {
                    i += 1;
                    self.push(BinaryOperator(IterConcat))
                }

                b'-' if second == b'>' => {
                    i += 1;
                    self.push(Arrow)
                }

                b'+' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Add))
                }
                b'-' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Sub))
                }
                b'*' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Mul))
                }
                b'/' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Div))
                }
                b'%' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Rem))
                }
                b'&' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::And))
                }
                b'|' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Or))
                }
                b'^' if second == b'=' => {
                    i += 1;
                    self.push(CompoundAssign(AssignOp::Xor))
                }
                b'<' if second == b'<' && self.bytes.get(i + 2) == Some(&b'=') => {
                    i += 2;
                    self.push(CompoundAssign(AssignOp::Shl))
                }
                b'>' if second == b'>' && self.bytes.get(i + 2) == Some(&b'=') => {
                    i += 2;
                    self.push(CompoundAssign(AssignOp::Shr))
                }

                b'-' if second == b'-' => {
                    i += 1;
                    self.push(Dec)
                }
                b'+' if second == b'+' => {
                    i += 1;
                    self.push(Inc)
                }

                b'>' if second == b'>' => {
                    i += 1;
                    self.push(BitOperator(RSH))
                }
                b'<' if second == b'<' => {
                    i += 1;
                    self.push(BitOperator(LSH))
                }

                b'>' if second == b'=' => {
                    i += 1;
                    self.push(BinaryOperator(GreaterEqual))
                }
                b'<' if second == b'=' => {
                    i += 1;
                    self.push(BinaryOperator(LessEqual))
                }
                b'!' if second == b'=' => {
                    i += 1;
                    self.push(BinaryOperator(Different))
                }
                b'=' if second == b'=' => {
                    i += 1;
                    self.push(BinaryOperator(Equals))
                }

                b':' if second == b'=' => {
                    i += 1;
                    self.push(Walrus)
                }

                b'/' if second == b'/' => {
                    i += 1;
                    self.push(MathOperator(IntDiv))
                }

                b'|' if second == b'|' => {
                    i += 1;
                    self.push(Or)
                }
                b'&' if second == b'&' => {
                    i += 1;
                    self.push(And)
                }

                b':' if second == b':' => {
                    i += 1;
                    self.push(DoubleColon)
                }

                b'0' if second == b'x' => {
                    i += 2;
                    let mut number = String::new();
                    while self.bytes[i].is_ascii_hexdigit() {
                        number.push(char::from(self.bytes[i]));
                        i += 1;
                    }

                    i -= 1;
                    self.push_integer(&number, 16, Hexa);
                }

                b'0' if binary_prefix => {
                    i += 2;
                    let mut value: i128 = 0;
                    let mut digits: u32 = 0;
                    while i < self.bytes.len() && matches!(self.bytes[i], b'0' | b'1' | b'_') {
                        if self.bytes[i] != b'_' {
                            digits += 1;
                            if digits > 127 {
                                self.fatal_at(
                                    self.tok_start,
                                    "Binary literal is too large (127 digits at most)",
                                );
                                unreachable!();
                            }
                            value = (value << 1) | i128::from(self.bytes[i] - b'0');
                        }
                        i += 1;
                    }
                    i -= 1;
                    self.push(BinaryLiteral(value, digits));
                }

                b'0' if second == b'o' => {
                    i += 2;
                    let mut number = String::new();
                    while matches!(self.bytes[i], b'0'..=b'7') {
                        number.push(char::from(self.bytes[i]));
                        i += 1;
                    }
                    i -= 1;
                    self.push_integer(&number, 8, Octal);
                }

                b'"' => {
                    i += 1;
                    let mut string = String::new();
                    let unterminated = "Unterminated string literal";

                    loop {
                        let Some(&c) = self.bytes.get(i) else {
                            self.fatal_at(self.tok_start, unterminated);
                            unreachable!();
                        };

                        match c {
                            b'"' => break,
                            b'\n' => {
                                self.fatal_at(
                                    self.tok_start,
                                    "You can't have a string with more than one literal line",
                                );
                                unreachable!();
                            }
                            b'\\' => {
                                i += 1;
                                let Some(&e) = self.bytes.get(i) else {
                                    self.fatal_at(self.tok_start, unterminated);
                                    unreachable!();
                                };

                                let byte = match e {
                                    b'n' => b'\n',
                                    b'r' => b'\r',
                                    b't' => b'\t',
                                    b'0' => 0,
                                    b'\\' => b'\\',
                                    b'"' => b'"',
                                    b'x' => {
                                        let hi = self
                                            .bytes
                                            .get(i + 1)
                                            .and_then(|b| (*b as char).to_digit(16));
                                        let lo = self
                                            .bytes
                                            .get(i + 2)
                                            .and_then(|b| (*b as char).to_digit(16));
                                        let (Some(hi), Some(lo)) = (hi, lo) else {
                                            self.fatal_at(i, "Expected two hex digits after \\x");
                                            unreachable!();
                                        };
                                        i += 2;
                                        (hi * 16 + lo) as u8
                                    }
                                    other => {
                                        self.fatal_at(
                                            i,
                                            format!(
                                                "Unknown escape sequence '\\{}'",
                                                char::from(other)
                                            ),
                                        );
                                        unreachable!();
                                    }
                                };
                                string.push(char::from(byte));
                            }
                            _ => string.push(char::from(c)),
                        }

                        i += 1;
                    }

                    self.push(TokenKind::String(string));
                }

                b'`' => {
                    i += 1;
                    let start = i;

                    loop {
                        match self.bytes.get(i) {
                            Some(b'`') => break,
                            Some(b'\n') => {
                                self.fatal_at(
                                    self.tok_start,
                                    "A note (`...`) can't span more than one line",
                                );
                                unreachable!();
                            }
                            Some(_) => i += 1,
                            None => {
                                self.fatal_at(self.tok_start, "Unterminated note (missing closing `)");
                                unreachable!();
                            }
                        }
                    }

                    let raw = String::from_utf8_lossy(&self.bytes[start..i]).into_owned();
                    self.push(TokenKind::Note(raw));
                }

                b',' => self.push(Comma),
                b':' => self.push(Colon),
                b';' => self.push(Semi),
                b'=' => self.push(Sign),
                b'!' => self.push(Bang),
                b'.' => self.push(Dot),
                b'_' if !(second.is_ascii_alphanumeric() || second == b'_') => {
                    self.push(Wild);
                    i += 1;
                    continue;
                }

                b'<' => self.push(BinaryOperator(Less)),
                b'>' => self.push(BinaryOperator(Greater)),

                b'*' => self.push(MathOperator(Star)),
                b'+' => self.push(MathOperator(Plus)),
                b'-' => self.push(MathOperator(Minus)),
                b'/' => self.push(MathOperator(Slash)),
                b'%' => self.push(MathOperator(Mod)),

                b'&' => self.push(BitOperator(AND)),
                b'~' => self.push(BitOperator(NOT)),
                b'^' => self.push(BitOperator(XOR)),
                b'|' => self.push(BitOperator(OR)),

                b'[' => self.push(Open(Bracket)),
                b'{' => self.push(Open(Brace)),
                b'(' => self.push(Open(Paren)),

                b']' => self.push(Close(Bracket)),
                b'}' => self.push(Close(Brace)),
                b')' => self.push(Close(Paren)),

                _ => {}
            };

            if ch.is_ascii_alphabetic() || ch == b'@' || ch == b'_' {
                i += 1;
                let mut identifier = String::from(char::from(ch));

                while i < self.bytes.len()
                    && (self.bytes[i].is_ascii_alphanumeric() || self.bytes[i] == b'_')
                {
                    identifier.push(char::from(self.bytes[i]));
                    i += 1;
                }

                if i < self.bytes.len() && self.bytes[i] == b'!' {
                    identifier.push('!');
                    i += 1;
                }

                if let Some(keyword) = is_keyword(&identifier) {
                    self.push(Keyword(keyword));
                    continue;
                }

                match identifier.as_str() {
                    "false" => self.push(Bool(false)),
                    "true" => self.push(Bool(true)),
                    "nil" => self.push(Nil),
                    "@pushfile" => {
                        while i < self.bytes.len() && matches!(self.bytes[i], b' ' | b'\t') {
                            i += 1;
                        }

                        if self.bytes.get(i) != Some(&b'"') {
                            self.fatal_at(
                                self.tok_start,
                                "Expected a string with the file path after @pushfile",
                            );
                            unreachable!();
                        }
                        i += 1;

                        let start = i;
                        while i < self.bytes.len() && self.bytes[i] != b'"' && self.bytes[i] != b'\n' {
                            i += 1;
                        }

                        if self.bytes.get(i) != Some(&b'"') {
                            self.fatal_at(
                                self.tok_start,
                                "Unterminated string literal after @pushfile",
                            );
                            unreachable!();
                        }

                        let path = String::from_utf8_lossy(&self.bytes[start..i]).into_owned();
                        i += 1;

                        if self.bytes.get(i) == Some(&b'\r') && self.bytes.get(i + 1) == Some(&b'\n') {
                            i += 1;
                        }

                        if self.bytes.get(i) == Some(&b'\n') {
                            i += 1;
                        }

                        self.push_file(path, i);
                        continue;
                    }
                    "@popfile" => {
                        self.pop_file(self.tok_start);
                        continue;
                    }
                    // Norn: the code before this has more (or less) lines than the source
                    "@addlines" => {
                        while matches!(self.bytes.get(i), Some(b' ' | b'\t')) {
                            i += 1;
                        }
                        let start = i;
                        while matches!(self.bytes.get(i), Some(b'-' | b'0'..=b'9')) {
                            i += 1;
                        }
                        let count = String::from_utf8_lossy(&self.bytes[start..i]).into_owned();
                        let Ok(count) = count.parse::<isize>() else {
                            self.fatal_at(self.tok_start, "Expected a number after @addlines");
                            unreachable!();
                        };
                        self.line += count;
                        continue;
                    }
                    "runa" if self.bytes.get(i) == Some(&b':') => {
                        i += 1;
                        while i < self.bytes.len() && matches!(self.bytes[i], b' ' | b'\t') {
                            i += 1;
                        }

                        if i < self.bytes.len() && self.bytes[i] == b'(' {
                            i += 1;
                        }

                        let mut depth = 1usize;
                        let mut in_string = false;
                        let mut content: Vec<u8> = Vec::new();

                        loop {
                            if i >= self.bytes.len() {
                                self.fatal_at(
                                    self.tok_start,
                                    "Unterminated runa block: expected ')'",
                                );
                                break;
                            }

                            let b = self.bytes[i];

                            if b == b'\n' {
                                self.newline(i);
                            }

                            if b == b'"' && (i == 0 || self.bytes[i - 1] != b'\\') {
                                in_string = !in_string;
                            } else if !in_string {
                                if b == b'(' {
                                    depth += 1;
                                } else if b == b')' {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                            }

                            content.push(b);
                            i += 1;
                        }

                        let code = String::from_utf8_lossy(&content).trim().to_string();
                        self.push(RunaString(code));
                        continue;
                    }
                    _ => self.push(Identifier(identifier)),
                }

                continue;
            }

            i += 1;
        }

        if !self.file_stack.is_empty() {
            self.fatal_at(self.bytes.len(), "@pushfile without a matching @popfile");
        }
    }
}
