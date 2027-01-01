//! Files as modules: what `@import` finds, and what one file can see of another.
//!
//! Each file goes through Norn and the scanner by itself, only once (`Files`). Then the `import`
//! pattern compiles it where it is imported:
//!
//! ```text
//! ..@import("strings");            its names go in the scope of who imports it
//! const io := @import("stdio");    its names go in a namespace, and `io` is the name of it here
//! ```
//!
//! Constants and the names of the imports belong to the file that has them. With `our` they are
//! also visible to the files that import it, and `our ..@import(...)` passes on the `our` ones of
//! another file. The macros of Norn follow the same rule, and they also go the other way: a file
//! starts with all the macros that the one that imports it has at that point.
//!
//! However many times and ways a file is imported, there is one copy of it: the first import compiles
//! it, and the others only give more names to the same symbols (`Symbols::show`). When two files
//! that end in the same place declare the same thing, the second one gets a symbol of its own
//! (`Symbols::claim`), and what the name is depends on who says it (`Symbols::seen_from`): what the
//! file declares, and then what it imports, the nearest first. Only a use that could be both is an error.

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Component, Path, PathBuf},
    rc::Rc,
};

use crate::compiler::{
    abi,
    iterator::ContextIterator,
    nesting::{
        self,
        Context::{self, Block, Common},
    },
    node::Node,
    norn,
    patterns::{self, expressions::Expr},
    probe,
    scanner::{
        BinOP::IterConcat,
        FORWARDS, FileId,
        Keywords::{
            self,
            Concept, Const, Constexpr, Export, Extend, Extern, Namespace, NoPanic, Panic, SetSymbol, Unfold, Using,
        },
        PBB::{Brace, Paren},
        Scanner,
        TokenKind::{self, BinaryOperator, Comma, Dot, Identifier, Keyword, Semi, Sign, Walrus},
        file_path, intern_file,
    },
    symbols::{DENIED_HERE, Symbols},
    visitor, wide,
};
use crate::utils::compiler_outputs::CompilerOutputs;

/// The libraries that know how to print a float. They mention floats even in a program without them.
const FLOAT_PRINTERS: [&str; 5] = ["floats", "wide", "wide_text", "stdio", "json"];

const FLOAT_TYPES: [&str; 6] = ["float16", "half", "float32", "float", "float64", "double"];

/// The operations of the wide floats. It's imported by itself into a program that needs it.
const WIDE: &str = "wide";

/// The libraries that mention the types of more than 64 bits even in a program without them: to print
/// them, to move bytes with them, or for a constant that only fits in a `uint64`.
const WIDE_LIBS: [&str; 9] =
    [WIDE, "wide_text", "stdio", "json", "mem", "numbers", "text", "regex", "random"];

/// What a `panic!` does. Like `wide`, only in a program that needs it.
const PANIC: &str = "panic";

/// The library that `@_start` imports.
pub const ENTRY: &str = "entry";

// ------------------------------------------------------------------------------------ the text

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Word,
    Str,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct Tok<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub end: usize,
}

/// Is there a comment in the byte `i`? The same rule as Norn (`startsComment`): a `--` glued to a
/// value, or before the end of an expression, is a decrement. `last` is the token before it.
pub fn starts_comment(text: &str, i: usize, line_start: bool, last: &str) -> bool {
    let bytes = text.as_bytes();
    bytes[i..].starts_with(b"--") && {
        let glued = i > 0 && !bytes[i - 1].is_ascii_whitespace();
        let rest = text.get(i + 2..).unwrap_or_default().lines().next().unwrap_or_default();
        line_start
            || matches!(last, "" | ";" | "{" | "}" | ",")
            || !glued && rest.trim().starts_with(|c| !";,)]{}".contains(c))
    }
}

/// Only what is needed to find the imports: strings, notes and comments are never confused with
/// code. `..`, `:=` and `--` are one token, any other sign is a token per character.
pub fn scan(text: &str) -> Vec<Tok<'_>> {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'@' || b >= 0x80;
    let mut toks: Vec<Tok> = vec![];
    let mut line_start = true;
    let mut i = 0;

    while i < bytes.len() {
        let start = i;
        let c = bytes[i];

        if c.is_ascii_whitespace() {
            line_start |= c == b'\n';
            i += 1;
            continue;
        }

        let last = toks.last().map_or("", |t| t.text);
        let comment = starts_comment(text, i, line_start, last);
        line_start = false;

        if comment {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        let kind = match c {
            b'"' | b'`' => {
                i += 1;
                while i < bytes.len() && bytes[i] != c && bytes[i] != b'\n' {
                    i += if c == b'"' && bytes[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(bytes.len());
                if c == b'"' { Kind::Str } else { Kind::Other }
            }
            _ if word(c) => {
                while i < bytes.len() && word(bytes[i]) {
                    i += 1;
                }
                Kind::Word
            }
            _ => {
                let pair = [b"..", b":=", b"--"].iter().any(|p| bytes[i..].starts_with(*p));
                i += if pair { 2 } else { 1 };
                Kind::Other
            }
        };

        // an escape can jump into the middle of a character
        while !text.is_char_boundary(i) {
            i += 1;
        }
        toks.push(Tok { kind, text: &text[start..i], end: i });
    }

    toks
}


/// An import of a text: `@import("name")`, with the `our` before it and where its `;` ends.
struct Found<'a> {
    name: &'a str,
    our: bool,
    end: usize,
    /// Inside the body of a macro or of an `@if`: only Norn knows if it stays.
    maybe: bool,
}

fn find_imports(text: &str) -> Vec<Found<'_>> {
    let toks = scan(text);
    let lex = |i: usize| toks.get(i).map_or("", |t| t.text);
    let mut found = vec![];

    let mut blocks: Vec<bool> = vec![]; // is it a body of Norn?
    let mut bodies = 0; // the next blocks that are one
    let mut parens = 0;

    for (i, tok) in toks.iter().enumerate() {
        match tok.text {
            "@match" => (bodies, parens) = (2, 0),
            "@if" | "@elseif" | "@else" | "@define" | "@redef" | "@for" | "@zip" => {
                (bodies, parens) = (1, 0)
            }
            "(" | "[" => parens += 1,
            ")" | "]" => parens -= 1,
            ";" if parens == 0 => bodies = 0,
            "{" => {
                let body = bodies > 0 && parens == 0;
                bodies -= body as usize;
                blocks.push(body);
            }
            "}" => {
                blocks.pop();
            }
            "@import" if lex(i + 1) == "(" && lex(i + 3) == ")" && lex(i + 4) == ";" => {
                let path = toks[i + 2];
                if path.kind != Kind::Str || path.text.len() < 3 {
                    continue;
                }
                // `our ..@import` or `our const name := @import`
                let before = if i > 0 && lex(i - 1) == ".." { 2 } else { 4 };
                found.push(Found {
                    name: &path.text[1..path.text.len() - 1],
                    our: i >= before && lex(i - before) == "our",
                    end: toks[i + 4].end,
                    maybe: blocks.contains(&true),
                });
            }
            _ => {}
        }
    }

    found
}

/// `@pragma always` in the first line: the file can go inline more than once.
fn is_always(text: &str) -> bool {
    let first = text.lines().next().unwrap_or("");
    first.split_whitespace().eq(["@pragma", "always"])
}

/// Full path of the file that `name` imports, from the file `from`. `./` starts from the folder of
/// `from`; any other name is a library of `~/.carla/libs`.
pub fn resolve(from: &str, name: &str) -> Result<String, String> {
    let path = if name.starts_with("./") {
        Path::new(from).parent().unwrap_or(Path::new("")).join(name)
    } else {
        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .ok_or("can't find the home folder, where the libraries are")?;
        Path::new(&home).join(".carla").join("libs").join(format!("{name}.crl"))
    };
    full_path(&path)
}

fn full_path(path: &Path) -> Result<String, String> {
    let full = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(clean(&full).display().to_string())
}

/// `/a/./b/../c` -> `/a/c`
fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            _ => out.push(part),
        }
    }
    out
}

// ----------------------------------------------------------------------------------- the files

/// The main file and everything it imports, ready to be parsed. The key is the full path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Files {
    main: String,
    ready: HashMap<String, Vec<Context>>,
    /// How each file is called in the messages.
    shown: HashMap<String, String>,
    always: HashSet<String>,
    /// The first path that each file was found by: a link to a file is the same file.
    same: HashMap<PathBuf, String>,
    /// What each file declares in its top level, outside of any namespace.
    tops: HashMap<String, Vec<(String, Shape)>>,
    /// Is there a file that ends up importing itself?
    circular: bool,
    wide: bool,
    pretty: bool,
    panics: bool,
    nopanic: bool,
}

impl Files {
    pub fn load(main: &str) -> Result<Self, String> {
        let mut files = Self { main: full_path(Path::new(main))?, ..Default::default() };
        let key = files.main.clone();
        norn::open();
        files.read(&key, main)?;

        files.pretty = files.mentions(&[], &|t| matches!(t, TokenKind::String(s) if s.contains("%:#")));
        files.wide = files.mentions_wide();
        let path = resolve("", WIDE)?;
        if files.wide && Path::new(&path).is_file() {
            files.read(&path, &path)?;
        }
        files.panics = files.mentions(&[], &|t| *t == Keyword(Panic));
        files.nopanic = files.panics && files.mentions(&[], &|t| *t == Keyword(NoPanic));
        let path = resolve("", PANIC)?;
        if files.panics && Path::new(&path).is_file() {
            files.read(&path, &path)?;
        }
        Ok(files)
    }

    /// Does the program have numbers of more than 64 bits? Without them it doesn't carry anything
    /// of theirs: `constexpr(runa: wide == 1)`.
    pub fn has_wide(&self) -> bool {
        self.wide
    }

    /// Is there a format with `%:#`? Without one, the program doesn't carry what each type looks like
    /// nor the code that prints it: `constexpr(runa: pretty == 1)`.
    pub fn has_pretty(&self) -> bool {
        self.pretty
    }

    fn mentions_wide(&self) -> bool {
        let names: Vec<String> = wide::INT_SIZES
            .iter()
            .flat_map(|n| [format!("int{n}"), format!("uint{n}"), format!("float{n}")])
            .collect();
        self.mentions(&WIDE_LIBS, &|t| match t {
            TokenKind::Big(_) => true,
            TokenKind::Integer(v)
            | TokenKind::Hexa(v)
            | TokenKind::Octal(v)
            | TokenKind::BinaryLiteral(v, _) => {
                i64::try_from(*v).is_err()
            }
            Identifier(id) => names.contains(id),
            _ => false,
        })
    }

    /// Is there a token like this in a file that isn't one of `except`?
    fn mentions(&self, except: &[&str], found: &dyn Fn(&TokenKind) -> bool) -> bool {
        fn any(code: &[Context], found: &dyn Fn(&TokenKind) -> bool) -> bool {
            code.iter().any(|c| match c {
                Block(_, body) => any(body, found),
                Common(t) => found(&t.kind),
            })
        }

        let except: Vec<_> = except.iter().filter_map(|name| resolve("", name).ok()).collect();
        self.ready.iter().any(|(key, code)| !except.contains(key) && any(code, found))
    }

    /// Does the program have floats? Without a literal or the name of a type, there is no way to get
    /// one. `stdio` chooses how to print a value at run time, so it can only leave out the code for
    /// floats if it knows this: `constexpr(runa: floats == 1)`.
    pub fn has_floats(&self) -> bool {
        self.mentions(&FLOAT_PRINTERS, &|t| match t {
            TokenKind::Float(..) => true,
            Identifier(id) => FLOAT_TYPES.contains(&id.as_str()),
            _ => false,
        })
    }

    /// The files of the program, by their full path.
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        self.shown.keys()
    }

    /// Norn needs the macros of an import to go on with the rest of the file. So the file goes to
    /// it in pieces that end at each import, with the imported file between them.
    fn read(&mut self, key: &str, shown: &str) -> Result<(), String> {
        if self.shown.contains_key(key) {
            self.circular |= !self.ready.contains_key(key);
            return Ok(());
        }
        self.same.entry(real_path(key)).or_insert_with(|| key.to_string());

        let text = match probe::text(key) {
            Some(text) => text,
            None => fs::read_to_string(key).map_err(|e| format!("can't read `{shown}`: {e}"))?,
        };
        probe::reading(shown);
        self.shown.insert(key.to_string(), shown.to_string());

        let mut start = 0;
        if is_always(&text) {
            self.always.insert(key.to_string());
            start = text.find('\n').unwrap_or(text.len());
        }

        norn::push(shown)?;
        let mut out = String::with_capacity(text.len());
        let cuts = find_imports(&text).into_iter().filter(|f| !f.maybe).map(|f| f.end);

        for end in cuts.chain([text.len()]) {
            let line = text[..start].matches('\n').count() + 1;
            let piece = norn::process(&text[start..end], line)?;
            start = end;

            for import in find_imports(&piece) {
                // a file that doesn't exist is an error only if the import is compiled: it can be
                // in a `constexpr` of another target
                let path = self.key_of(resolve(key, import.name)?);
                if Path::new(&path).is_file() {
                    self.read(&path, &path)?;
                    probe::reading(shown);
                    norn::bring(&self.shown[&path], import.our)?;
                }
            }
            if scan(&piece).iter().any(|t| t.text == "@_start") {
                let path = resolve(key, ENTRY)?;
                if Path::new(&path).is_file() {
                    self.read(&path, &path)?;
                    probe::reading(shown);
                }
            }
            out += &piece;
        }
        norn::pop()?;

        let mut scanner = Scanner::new_with_path(norn::forwards(&out)?, shown.to_string());
        scanner.read();
        let code = nesting::work(scanner.tokens);
        let mut top = vec![];
        declared_names(&code, &mut top);
        self.tops.insert(key.to_string(), top);
        self.ready.insert(key.to_string(), code);
        Ok(())
    }

    /// The path that the file `path` is known by.
    fn key_of(&self, path: String) -> String {
        self.same.get(&real_path(&path)).cloned().unwrap_or(path)
    }
}

fn real_path(path: &str) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.into())
}

/// What a name of the top level of a file is, enough to know if two of them can be together.
#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// With the types of its parameters, as they are written.
    Function(String),
    /// Its definition.
    Type(String),
}

impl Shape {
    fn clashes(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Function(a), Self::Function(b)) => a == b, // the others are overloads
            _ => self != other,
        }
    }
}

fn written(code: &[Context]) -> String {
    let each = code.iter().map(|c| match c {
        Common(t) => format!("{:?} ", t.kind),
        Block(kind, body) => format!("{kind:?}({}) ", written(body)),
    });
    each.collect()
}

/// `int a, b, string* c` -> the types of `a`, `b` and `c`.
fn written_types(params: &[Context]) -> String {
    let word = |c: Option<&Context>| matches!(c, Some(Common(t)) if matches!(t.kind, Identifier(_)));
    let mut last = String::new();
    let mut out = String::new();
    for param in params.split(|c| matches!(c, Common(t) if t.kind == Comma)) {
        let named = word(param.last());
        match param {
            [_] if named && !last.is_empty() => {}
            [ty @ .., _] if named && !ty.is_empty() && !matches!(ty.last(), Some(Common(t)) if t.kind == Dot) => {
                last = written(ty)
            }
            _ => last = written(param),
        }
        out += &format!("{last}, ");
    }
    out
}

/// The functions and types of the top level of a file. The ones that keep the name they
/// have (`extern` and `export`) aren't here, nor the ones of an `@outside`, that go somewhere else.
fn declared_names(code: &[Context], out: &mut Vec<(String, Shape)>) {
    let mut i = 0;
    while i < code.len() {
        let Common(first) = &code[i] else {
            i += 1;
            continue;
        };
        if let (Keyword(Constexpr), Some(Block(Brace, body))) = (&first.kind, code.get(i + 2)) {
            declared_names(body, out);
            i += 3;
            continue;
        }

        let whole = matches!(first.kind, Keyword(Using | Concept | Const | Unfold | Extern));
        let ends = |c: &Context| match c {
            Common(t) => t.kind == Semi,
            Block(kind, _) => *kind == Brace && !whole,
        };
        let end = code[i..].iter().position(ends).map_or(code.len(), |n| i + n + 1);
        let statement = &code[i..end];
        i = end;

        match (&first.kind, statement.get(1)) {
            (Keyword(Using), Some(Common(t))) => {
                if let Identifier(name) = &t.kind {
                    out.push((name.clone(), Shape::Type(written(statement))));
                }
            }
            (Keyword(Const | Concept | Unfold | Extern | Export | Extend | Namespace | SetSymbol), _) => {}
            (Identifier(id), _) if id == "@outside" => {}
            _ => {
                let function = statement.windows(3).enumerate().find_map(|(n, w)| match w {
                    [Common(name), Common(sign), Common(f)] if sign.kind == Sign && f.kind == Keyword(Keywords::Fn) => {
                        let Identifier(name) = &name.kind else { return None };
                        Some((name, &statement[n + 3..]))
                    }
                    _ => None,
                });
                let Some((name, rest)) = function else { continue };
                let params = rest.iter().position(|c| matches!(c, Block(Paren, _)));
                let Some((at, Block(_, params))) = params.map(|at| (at, &rest[at])) else { continue };
                // what is before the parameters is the `<T: Concept>`
                let types = written(&rest[..at]) + &written_types(params);
                out.push((name.clone(), Shape::Function(types)));
            }
        }
    }
}

// --------------------------------------------------------------------------------- the modules

/// What belongs to a file. The `bool` is the `our`.
#[derive(Debug, Clone, PartialEq, Default)]
struct Module {
    /// Namespace where its declarations go.
    base: Vec<String>,
    consts: HashMap<String, (Expr, bool)>,
    /// `const io := @import(...)`: the real namespace of `io`.
    spaces: HashMap<String, (Vec<String>, bool)>,
    /// Files imported with `..@import`.
    inline: Vec<(FileId, bool)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Declared {
    /// Each name, and its symbol.
    names: Vec<(String, String)>,
    namespaces: Vec<(String, Vec<String>)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Modules {
    files: Rc<Files>,
    by_file: HashMap<FileId, Module>,
    /// The file of the code that is being parsed.
    file: FileId,
    /// Where an `@outside` of this file goes.
    outer: Vec<String>,
    /// How many scopes are open at the top level of a file.
    top: usize,
    /// Files compiled inline, and the namespace where they are.
    inline: Vec<(String, Vec<String>)>,
    /// The files that were compiled, or are being.
    started: HashSet<String>,
    /// What each file declares, when it ends. A file is compiled only once: if it's imported in
    /// another place, its names become aliases there.
    declared: HashMap<String, Declared>,
    /// Who imports a file that is still being compiled: the namespaces that wait for its names.
    waiting: Vec<(String, Vec<String>)>,
    /// Who declares each name of a namespace.
    claims: HashMap<(Vec<String>, String), Vec<(FileId, Shape)>>,
    /// The names that more than one file declared in the same place.
    contested: HashSet<String>,
    /// The symbol of each name that a file declares, and all of them.
    homes: HashMap<(FileId, String), String>,
    symbols: HashSet<String>,
    /// The concepts that each file declares, and the name that each one has in the whole program.
    concepts: HashMap<(FileId, String), String>,
    /// The file of each namespace of `spaces`.
    space_files: HashMap<String, FileId>,
    /// Files compiled in a namespace of their own.
    spaces: HashMap<String, String>,
}

/// The file that a token belongs to: the forward references of Norn are part of their file.
fn owner(file: FileId) -> FileId {
    match file_path(file).strip_suffix(FORWARDS) {
        Some(path) => intern_file(path),
        None => file,
    }
}

impl Modules {
    pub fn has_pretty(&self) -> bool {
        self.files.has_pretty()
    }

    /// Is there something that a `nopanic!` has to stop?
    pub fn has_nopanic(&self) -> bool {
        self.files.nopanic
    }

    /// Is there a file that ends up importing itself? Then a function can be called before the file
    /// that has it says that it exists.
    pub fn circular(&self) -> bool {
        self.files.circular
    }

    pub fn file(&self) -> FileId {
        self.file
    }

    /// From now on, the code is of the file of `token`. Returns the one it was before.
    pub fn enter(&mut self, file: FileId) -> FileId {
        std::mem::replace(&mut self.file, owner(file))
    }

    pub fn leave(&mut self, previous: FileId) {
        self.file = previous;
    }

    /// Something of the current file, or else what the files that it imports inline show, from
    /// the nearest ones. `None` when nobody has it.
    fn visible<T>(&self, pick: impl Fn(&Module) -> Option<&(T, bool)>) -> Option<Vec<(FileId, &T)>> {
        let here = self.by_file.get(&self.file)?;
        if let Some((found, _)) = pick(here) {
            return Some(vec![(self.file, found)]);
        }
        self.nearest(self.file, true, |file| match pick(self.by_file.get(&file)?) {
            Some((found, true)) => Some(found),
            _ => None,
        })
    }

    /// Goes by the inline imports of `from`, level by level, until one where `pick` finds something.
    /// With `shown`, it only goes on by the ones with `our`.
    fn nearest<T>(
        &self,
        from: FileId,
        shown: bool,
        pick: impl Fn(FileId) -> Option<T>,
    ) -> Option<Vec<(FileId, T)>> {
        let mut seen = HashSet::from([from]);
        let mut level = vec![from];
        let mut first = true;
        while !level.is_empty() {
            let mut next = vec![];
            for module in level.iter().filter_map(|f| self.by_file.get(f)) {
                let goes = module.inline.iter().filter(|(_, our)| first || !shown || *our);
                next.extend(goes.map(|(f, _)| *f).filter(|f| seen.insert(*f)));
            }
            let found: Vec<_> = next.iter().filter_map(|f| Some((*f, pick(*f)?))).collect();
            if !found.is_empty() {
                return Some(found);
            }
            (level, first) = (next, false);
        }
        None
    }

    /// The symbol that the current file gives to `name`, declared in the namespace `path`, if it
    /// isn't the one that the name would have there.
    pub fn moved(&self, path: &[String], name: &str) -> Option<&String> {
        if !self.contested.contains(name) || self.by_file.get(&self.file)?.base != path {
            return None;
        }
        self.homes.get(&(self.file, name.to_string()))
    }

    /// The symbol of `name` when it's only of the current file.
    pub fn own_symbol(&self, name: &str) -> String {
        let shown = file_path(self.file);
        let key = self.files.shown.iter().find(|(_, s)| *s == shown).map_or(shown, |(key, _)| key);
        abi::namespace_symbol(&[namespace_of(key)], name)
    }

    pub fn has_concept(&self, file: FileId, name: &str) -> bool {
        self.concepts.contains_key(&(file, name.to_string()))
    }

    pub fn add_concept(&mut self, name: &str, real: &str) {
        self.concepts.insert((self.file, name.to_string()), real.to_string());
    }

    /// What the concept `name` of the current file is called in the whole program. The concepts have no
    /// namespace: one that this file doesn't import has its own name.
    pub fn concept(&self, name: &str) -> Result<String, String> {
        let of = |file: FileId| self.concepts.get(&(file, name.to_string()));
        if let Some(own) = of(self.file) {
            return Ok(own.clone());
        }
        match self.nearest(self.file, false, of) {
            None => Ok(name.to_string()),
            Some(found) => match found.iter().find(|(_, real)| *real != found[0].1) {
                None => Ok(found[0].1.clone()),
                Some((other, _)) => Err(format!(
                    "`{name}` {DENIED_HERE} it is a concept in `{}` and another one in `{}`",
                    short_path(file_path(found[0].0)),
                    short_path(file_path(*other))
                )),
            },
        }
    }

    pub fn constant(&self, name: &str) -> Option<&Expr> {
        let found = self.visible(|m| m.consts.get(name))?;
        let (_, value) = found[0];
        found.iter().all(|(_, other)| *other == value).then_some(value)
    }

    /// The namespace that `name` is in this file.
    pub fn space(&self, name: &str) -> Option<&Vec<String>> {
        self.visible(|m| m.spaces.get(name)).map(|found| found[0].1)
    }

    /// The file imported inline that has `name`, but without `our`.
    pub fn hidden(&self, name: &str) -> Option<&'static str> {
        let here = self.by_file.get(&self.file)?;
        let has = |f: &FileId| self.by_file.get(f).is_some_and(|m| m.consts.contains_key(name));
        here.inline.iter().map(|(f, _)| f).find(|f| has(f)).map(|f| file_path(*f))
    }
}

impl Symbols {
    pub fn depth_of_top(&self) -> usize {
        self.modules.top
    }

    /// `true` in the body of a function: what is declared there ends with it.
    pub fn is_local(&self) -> bool {
        self.depth() > self.modules.top
    }

    /// `const name := value;` at the top level of a file, or of a namespace.
    pub fn add_constant(&mut self, name: &str, value: Expr, our: bool) -> Result<(), String> {
        let file = self.modules.file;
        let path = self.namespace_path().to_vec();
        let module = self.modules.by_file.entry(file).or_default();

        if module.base == path {
            if module.consts.contains_key(name) || module.spaces.contains_key(name) {
                return Err(format!("`{name}` is already defined in this file"));
            }
            module.consts.insert(name.to_string(), (value.clone(), our));
        }
        self.push_constant(&path, name, value, our)
    }

    /// The module `name` of this file is the namespace `space`.
    fn add_space(&mut self, name: &str, space: &str, our: bool) -> Result<(), String> {
        let file = self.modules.file;
        let real = vec![space.to_string()];
        let module = self.modules.by_file.entry(file).or_default();

        let same = module.spaces.get(name).is_some_and(|(old, _)| *old == real);
        if !same && (module.consts.contains_key(name) || module.spaces.contains_key(name)) {
            return Err(format!("`{name}` is already defined in this file"));
        }
        module.spaces.insert(name.to_string(), (real.clone(), our));
        probe::last(|d| (d.what, d.space, d.our) = (probe::What::Module, real.clone(), our));

        // `io.name`, for who imports this file as `io`
        if our && !module.base.is_empty() {
            self.alias_namespace(name, real)?;
        }
        Ok(())
    }

    /// `..@import("name");`
    pub fn import_inline(&mut self, name: &str, our: bool) -> Result<Node, String> {
        let (key, file) = self.find_file(name)?;
        let here = self.modules.file;
        self.modules.by_file.entry(here).or_default().inline.push((file, our));

        // it can be in this namespace or in one around it
        let path = self.namespace_path().to_vec();
        let seen = self.modules.inline.iter().any(|(k, at)| *k == key && path.starts_with(at));
        let always = self.modules.files.always.contains(&key);
        if seen && !always {
            return Ok(Node::Nop);
        }
        self.modules.inline.push((key.clone(), path.clone()));

        if self.modules.started.contains(&key) && !always {
            self.show(&key, file, path)?;
            return Ok(Node::Nop);
        }
        let nodes = self.compile(&key, file, path.clone())?;
        Ok(Node::Namespace(path, nodes))
    }

    /// `const alias := @import("name");`
    pub fn import_space(&mut self, alias: &str, name: &str, our: bool) -> Result<Node, String> {
        let (key, file) = self.find_file(name)?;
        if let Some(space) = self.modules.spaces.get(&key).cloned() {
            self.add_space(alias, &space, our)?;
            return Ok(Node::Nop);
        }

        let space = namespace_of(&key);
        self.modules.spaces.insert(key.clone(), space.clone());
        self.modules.space_files.insert(space.clone(), file);
        self.add_space(alias, &space, our)?;

        let started = self.modules.started.contains(&key) && !self.modules.files.always.contains(&key);
        let nodes = self.with_namespace(&[], |syms| {
            syms.enter_namespace(space.clone());
            let nodes = match started {
                true => syms.show(&key, file, vec![space.clone()]).map(|_| vec![]),
                false => syms.compile(&key, file, vec![]),
            };
            syms.leave_namespace();
            nodes
        })?;
        Ok(Node::Namespace(vec![space], nodes))
    }

    /// Makes what the file `key` declares, that was compiled in another place, also have a name in
    /// the namespace `path`. If the file didn't end yet (they import each other), it's when it ends.
    fn show(&mut self, key: &str, file: FileId, path: Vec<String>) -> Result<(), String> {
        let Some(there) = self.modules.declared.get(key).cloned() else {
            self.modules.waiting.push((key.to_string(), path));
            return Ok(());
        };

        let base = |f: &FileId| self.modules.by_file.get(f).map(|m| &m.base);
        let mut files = vec![file];
        let mut at = 0;
        while let Some(file) = files.get(at).filter(|_| probe::on()).copied() {
            let inner = self.modules.by_file.get(&file).map_or(&[][..], |m| m.inline.as_slice());
            let new: Vec<_> = inner.iter().map(|(f, _)| *f).filter(|f| base(f) == base(&file) && !files.contains(f)).collect();
            files.extend(new);
            probe::also(file, base(&file).map_or(&[][..], |b| b.as_slice()), &path);
            at += 1;
        }

        let own = matches!(path.as_slice(), [space] if self.modules.space_files.get(space) == Some(&file));
        self.with_namespace(&path, |syms| {
            let taken = if own { HashSet::new() } else { syms.claim(key, file) };
            for (name, real) in &there.names {
                let base = name.split(abi::OVERLOAD_MARK).next().unwrap_or(name);
                if !taken.contains(base) {
                    syms.bring(name, real)?;
                }
            }
            for (name, real) in there.namespaces {
                syms.alias_namespace(&name, real)?;
            }
            if own { syms.show_constants(file, &path) } else { Ok(()) }
        })
    }

    /// `io.name`, for the constants and the modules of a file that wasn't compiled as `io`.
    fn show_constants(&mut self, file: FileId, path: &[String]) -> Result<(), String> {
        let mut files = vec![(file, true)];
        let mut seen = HashSet::new();
        while let Some((file, first)) = files.pop() {
            let Some(module) = self.modules.by_file.get(&file).filter(|_| seen.insert(file)).cloned() else {
                continue;
            };
            let caller = self.modules.enter(file);
            for (name, (value, our)) in module.consts {
                let known = self.lookup(abi::namespace_symbol(path, &name)).is_some();
                if (our || first) && !known {
                    self.push_constant(path, &name, value, our)?;
                }
            }
            for (name, (real, our)) in module.spaces {
                if our && self.child_namespace(path, &name).is_none() {
                    self.alias_namespace(&name, real)?;
                }
            }
            self.modules.leave(caller);
            files.extend(module.inline.iter().filter(|(_, our)| *our).map(|(f, _)| (*f, false)));
        }
        Ok(())
    }

    /// The file `key` puts its names in the namespace where we are. Returns the ones that another
    /// file already has there: a file that is compiled here gives them a symbol of its own.
    fn claim(&mut self, key: &str, file: FileId) -> HashSet<String> {
        let path = self.namespace_path().to_vec();
        let files = self.modules.files.clone();
        let mut taken = HashSet::new();
        // the entry point is what it is, and an `@pragma always` is there more than once
        let fixed = files.always.contains(key) || resolve("", ENTRY).is_ok_and(|entry| entry == key);
        let Some(tops) = files.tops.get(key).filter(|_| !fixed) else {
            return taken;
        };
        for (name, shape) in tops {
            let claims = self.modules.claims.entry((path.clone(), name.clone())).or_default();
            if claims.iter().any(|(other, theirs)| *other != file && shape.clashes(theirs)) {
                taken.insert(name.clone());
                self.modules.contested.insert(name.clone());
            }
            claims.push((file, shape.clone()));
        }
        for (name, _) in tops {
            let home = (file, name.clone());
            if !self.modules.homes.contains_key(&home) {
                let symbol = match taken.contains(name) {
                    true => abi::namespace_symbol(&[namespace_of(key)], name),
                    false => self.declared_name(name),
                };
                self.modules.symbols.insert(symbol.clone());
                self.modules.homes.insert(home, symbol);
            }
        }
        taken
    }

    /// What `name` is for `file`, when more than one file declares it. `None` if it isn't one of those,
    /// or if the file doesn't import any of them.
    fn seen_from(&self, file: FileId, name: &str) -> Option<Vec<(FileId, &String)>> {
        if !self.modules.contested.contains(name) {
            return None;
        }
        // it can be in a `constexpr` of another target
        let of = |file: FileId| {
            self.modules.homes.get(&(file, name.to_string())).filter(|symbol| self.exists(symbol))
        };
        if let Some(own) = of(file) {
            return Some(vec![(file, own)]);
        }
        let mut found = self.modules.nearest(file, false, of)?;
        let mut different = HashSet::new();
        found.retain(|(_, symbol)| different.insert(*symbol));
        // Norn declares the functions of a `constexpr` that wasn't chosen too, as the ones of another board: one that
        // is only declared isn't what somebody means when another one is there
        let is_made = |symbol: &str| !self.overloads_of(symbol).is_empty();
        if found.len() > 1 && found.iter().any(|(_, symbol)| is_made(symbol)) {
            found.retain(|(_, symbol)| is_made(symbol));
        }
        Some(found)
    }

    /// The symbol of `name` for `file`, in the place of `default`, the one that it has without looking
    /// at who says it. One that could be more than one thing isn't the name of anything: see `ambiguity`.
    pub fn choose(&self, file: FileId, name: &str, default: Option<String>) -> Option<String> {
        if default.as_ref().is_some_and(|d| !self.modules.symbols.contains(d)) {
            return default; // a variable, or something that isn't of the top of a file
        }
        match self.seen_from(file, name) {
            None => default,
            Some(found) if found.len() == 1 => Some(found[0].1.clone()),
            Some(_) => Some(format!("{name} (of more than one file)")),
        }
    }

    /// `name`, of the file that is the namespace `path`.
    pub fn choose_member(&self, path: &[String], name: &str) -> String {
        let default = abi::namespace_symbol(path, name);
        let file = match path {
            [space] => self.modules.space_files.get(space),
            _ => None,
        };
        match file {
            Some(file) => self.choose(*file, name, Some(default.clone())).unwrap_or(default),
            None => default,
        }
    }

    /// Why `name` has no value here, if it's because two of the imported files have it.
    pub fn ambiguity(&self, name: &str) -> Option<String> {
        let consts = || {
            let all = self.modules.visible(|m| m.consts.get(name))?;
            Some(all.into_iter().map(|(file, _)| file).collect::<Vec<_>>())
        };
        let functions = || Some(self.seen_from(self.modules.file, name)?.into_iter().map(|(file, _)| file).collect());
        let files = consts().filter(|f| f.len() > 1).or_else(functions).filter(|f: &Vec<_>| f.len() > 1)?;
        let shown: Vec<_> = files.iter().map(|f| format!("`{}`", short_path(file_path(*f)))).collect();
        Some(format!(
            "`{name}` {DENIED_HERE} it is in {}. Import one of them with a name, as in \
             `const other := @import(...);`, to say `other.{name}`",
            shown.join(" and in ")
        ))
    }

    /// The library of the wide floats, if the program needs it and the target has them.
    fn wide_library(&self) -> Option<String> {
        self.lookup("float1024")?;
        let path = resolve("", WIDE).ok()?;
        (self.modules.files.wide && self.modules.files.ready.contains_key(&path)).then_some(path)
    }

    fn find_file(&self, name: &str) -> Result<(String, FileId), String> {
        let key = self.modules.files.key_of(resolve(file_path(self.modules.file), name)?);
        match self.modules.files.shown.get(&key) {
            Some(shown) => Ok((key, intern_file(shown))),
            None => Err(format!("can't import `{name}`: there is no `{key}`")),
        }
    }

    /// Parses a file in the current namespace.
    fn compile(&mut self, key: &str, file: FileId, outer: Vec<String>) -> Result<Vec<Node>, String> {
        let files = self.modules.files.clone();
        let Some(code) = files.ready.get(key) else {
            return Ok(vec![]); // Norn hasn't finished it: never at this point
        };
        self.modules.started.insert(key.to_string());
        self.claim(key, file);
        let since = self.declared();
        let (namespaces, aliases) = (self.inner_namespaces(), self.inner_aliases());

        let base = self.namespace_path().to_vec();
        self.modules.by_file.insert(file, Module { base, ..Default::default() });
        let caller = self.modules.enter(file);
        let caller_outer = std::mem::replace(&mut self.modules.outer, outer);

        let mut after = vec![];
        let mut nodes = vec![];
        top_level(code, self, &mut nodes, &mut after);
        for code in after {
            outside(code, self, &mut nodes);
        }

        self.modules.outer = caller_outer;
        self.modules.leave(caller);

        let mut names = self.declared_since(since, &namespace_of(key));
        names.extend(self.inner_aliases().into_iter().filter(|a| !aliases.contains(a)));
        let mut inner = self.inner_namespaces();
        inner.retain(|n| !namespaces.contains(n));
        self.modules.declared.insert(key.to_string(), Declared { names, namespaces: inner });

        let (now, later) = std::mem::take(&mut self.modules.waiting).into_iter().partition(|(k, _)| k == key);
        self.modules.waiting = later;
        for (_, path) in now {
            self.show(key, file, path)?;
        }
        Ok(nodes)
    }
}

fn compiled(nodes: Result<Vec<Node>, String>) -> Vec<Node> {
    nodes.unwrap_or_else(|why| {
        CompilerOutputs::fatal(why);
        unreachable!()
    })
}

/// The path from the folder where we are, if it's in it.
pub fn short_path(path: &str) -> &str {
    let here = env::current_dir().ok();
    here.and_then(|d| Path::new(path).strip_prefix(d).ok()).and_then(Path::to_str).unwrap_or(path)
}

/// The nodes of the whole program.
pub fn parse(files: Rc<Files>, syms: &mut Symbols) -> Vec<Node> {
    syms.push_scope();
    let key = files.main.clone();
    let file = intern_file(&files.shown[&key]);
    syms.modules = Modules { top: syms.depth(), files: files.clone(), ..Default::default() };
    let mut nodes = vec![];
    if let Some(wide) = syms.wide_library() {
        syms.modules.inline.push((wide.clone(), vec![]));
        let file = intern_file(&wide);
        nodes = compiled(syms.compile(&wide, file, vec![]));
    }

    syms.modules.inline.push((key.clone(), vec![]));
    nodes.extend(compiled(syms.compile(&key, file, vec![])));

    let panic = resolve("", PANIC).ok().filter(|p| files.panics && files.ready.contains_key(p));
    if let Some(key) = panic {
        let space = namespace_of(&key);
        syms.enter_namespace(space.clone());
        let nodes_of_it = compiled(syms.compile(&key, intern_file(&key), vec![]));
        syms.leave_namespace();
        nodes.push(Node::Namespace(vec![space], nodes_of_it));
        syms.forwards.push(crate::compiler::panic::handler());
    }
    nodes
}

/// How many contexts the statement that starts at `code` has, if it has to go before the rest of
/// the file: the functions are declared at the top, and their types can come from an import.
fn goes_first(code: &[Context]) -> Option<usize> {
    let is = |i: usize, kind: &TokenKind| matches!(code.get(i), Some(Common(t)) if t.kind == *kind);
    let word = |i: usize, name: &str| {
        matches!(code.get(i), Some(Common(t)) if matches!(&t.kind, Identifier(id) if id == name))
    };
    let start = word(0, "our") as usize;

    // `..@import(...);` and `const name := @import(...);`
    for (before, at) in [
        (is(start, &BinaryOperator(IterConcat)), start + 1),
        (is(start, &Keyword(Const)) && is(start + 2, &Walrus), start + 3),
    ] {
        if before && word(at, "@import") {
            return Some(at + 3);
        }
    }

    if word(0, "@outside") {
        let at = 1 + word(1, "down") as usize;
        return match code.get(at) {
            Some(Block(Brace, _)) => Some(at + 1),
            _ => code.iter().position(|c| matches!(c, Common(t) if t.kind == Semi)).map(|i| i + 1),
        };
    }

    match code {
        [Common(t), Block(Paren, _), Block(Brace, body), ..]
            if t.kind == Keyword(Constexpr) && goes_first(body).is_some() =>
        {
            Some(3)
        }
        _ => None,
    }
}

fn top_level(
    code: &[Context],
    syms: &mut Symbols,
    nodes: &mut Vec<Node>,
    after: &mut Vec<Vec<Context>>,
) {
    let mut rest = Vec::with_capacity(code.len());
    let mut i = 0;
    while i < code.len() {
        match goes_first(&code[i..]) {
            Some(n) => {
                let end = (i + n).min(code.len());
                statements(&code[i..end], syms, nodes, after);
                i = end;
            }
            None => {
                rest.push(code[i].clone());
                i += 1;
            }
        }
    }
    statements(&rest, syms, nodes, after);
}

fn statements(
    code: &[Context],
    syms: &mut Symbols,
    nodes: &mut Vec<Node>,
    after: &mut Vec<Vec<Context>>,
) {
    let mut it = ContextIterator::new(code, 0);

    while let Some(next) = it.next() {
        let token = match next {
            Common(token) => token,
            // the block of a `constexpr` that is true
            Block(_, body) => {
                top_level(body, syms, nodes, after);
                continue;
            }
        };

        if matches!(&token.kind, Identifier(id) if id == "@outside") {
            let down = matches!(
                it.peek(), Some(Common(t)) if matches!(&t.kind, Identifier(id) if id == "down")
            );
            if down {
                it.next();
            }
            let body = match it.peek() {
                Some(Block(Brace, body)) => {
                    it.next();
                    body.clone()
                }
                _ => {
                    let mut body = vec![];
                    while let Some(c) = it.next() {
                        body.push(c.clone());
                        if matches!(c, Common(t) if t.kind == Semi) {
                            break;
                        }
                    }
                    body
                }
            };
            if down {
                after.push(body);
            } else {
                outside(body, syms, nodes);
            }
            continue;
        }

        syms.modules.top = syms.depth();
        if let Some(node) = patterns::handler(&mut it, syms, token) {
            visitor::infer_declaration(syms, nodes.last(), &node);
            // never between a declaration and its value: they are read together
            if !matches!(nodes.last(), Some(Node::Declaration(_))) {
                nodes.extend(probe::lines(vec![token.into()]));
            }
            nodes.push(node);
        }
    }
}

/// Code that goes out of the namespace that this file was imported into.
fn outside(code: Vec<Context>, syms: &mut Symbols, nodes: &mut Vec<Node>) {
    let path = syms.modules.outer.clone();
    let mut inner = vec![];
    let mut after = vec![];
    syms.with_namespace(&path, |syms| {
        top_level(&code, syms, &mut inner, &mut after);
    });
    nodes.push(Node::Namespace(path, inner));
    for code in after {
        outside(code, syms, nodes);
    }
}

/// Name of the namespace of a file: the FNV-1a hash (128 bits) of its path.
fn namespace_of(path: &str) -> String {
    let hash = path.bytes().fold(0x6c62272e07bb014262b821756295c58du128, |h, b| {
        (h ^ b as u128).wrapping_mul(0x0000000001000000000000000000013b)
    });
    format!("n{hash:032x}")
}
