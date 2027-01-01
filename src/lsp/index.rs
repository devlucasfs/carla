//! What the last checks saw, and what a name in a text means.

use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
};

use serde_json::Value;

use crate::compiler::modules::{Kind, Tok, scan};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Decl {
    pub what: String,
    pub name: String,
    pub file: String,
    /// They start at 1, and the column counts characters.
    pub line: usize,
    pub column: usize,
    pub ty: Option<String>,
    pub params: String,
    pub owner: Option<String>,
    pub method: bool,
    pub space: Vec<String>,
    /// The other namespaces where it also has its name.
    pub also: Vec<Vec<String>>,
    pub local: bool,
    pub our: bool,
}

impl Decl {
    fn read(v: &Value) -> Self {
        let text = |key: &str| v[key].as_str().unwrap_or_default().to_string();
        let number = |key: &str| v[key].as_u64().unwrap_or(1).max(1) as usize;
        Self {
            what: text("what"),
            name: text("name"),
            file: text("file"),
            line: number("line"),
            column: number("column"),
            ty: v["ty"].as_str().map(Into::into),
            params: text("params"),
            owner: v["owner"].as_str().map(Into::into),
            method: v["method"] == true,
            space: strings(&v["space"]),
            also: v["also"].as_array().into_iter().flatten().map(strings).collect(),
            local: v["local"] == true,
            our: v["our"] == true,
        }
    }

    pub fn is(&self, what: &str) -> bool {
        self.what == what
    }

    pub fn is_in(&self, space: &[String]) -> bool {
        self.space == space || self.also.iter().any(|s| s == space)
    }

    /// As it would be declared.
    pub fn shown(&self) -> String {
        let ty = self.ty.as_deref().unwrap_or("?");
        let name = &self.name;
        match self.what.as_str() {
            "Function" => {
                let owner = self.owner.as_ref().map(|o| format!("{o}.")).unwrap_or_default();
                format!("{ty} {owner}{name}({})", self.params)
            }
            "Type" => format!("using {name} = {ty}"),
            "Module" => format!("const {name} := @import(...)"),
            "Constant" => format!("const {name}: {ty}"),
            _ => format!("{ty} {name}"),
        }
    }
}

pub fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(Into::into)).collect()
}

/// What a check saw of a program.
#[derive(Default)]
pub struct Index {
    pub files: Vec<String>,
    pub decls: Vec<Decl>,
    pub types: Vec<String>,
    by_name: HashMap<String, Vec<usize>>,
    spaces: HashSet<String>,
}

impl Index {
    pub fn read(v: &Value) -> Self {
        let decls: Vec<Decl> = v["decls"].as_array().into_iter().flatten().map(Decl::read).collect();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, d) in decls.iter().enumerate() {
            by_name.entry(d.name.clone()).or_default().push(i);
        }
        let spaces = decls.iter().filter_map(|d| d.space.last().cloned()).collect();
        Self { files: strings(&v["files"]), decls, types: strings(&v["types"]), by_name, spaces }
    }

    /// Everything that has this name, in the order that it was declared.
    pub fn named(&self, name: &str) -> impl Iterator<Item = &Decl> {
        self.by_name.get(name).into_iter().flatten().map(|i| &self.decls[*i])
    }
}

/// What a piece of code is.
#[derive(Debug, Clone, PartialEq)]
pub enum Meaning {
    /// A value of this type.
    Value(String),
    /// A type that comes with the language.
    Type(String),
    Space(Vec<String>),
    /// The overloads of a function, or only one of anything else.
    Decls(Vec<Decl>),
}

/// A text with its tokens, and the program that it's part of.
pub struct View<'a> {
    pub index: &'a Index,
    pub path: &'a str,
    pub text: &'a str,
    pub toks: Vec<Tok<'a>>,
    line_starts: Vec<usize>,
    /// Where each name is, and the locals of this file with where each one is seen: made when they are needed.
    places: OnceCell<HashMap<&'a str, Vec<usize>>>,
    spans: OnceCell<Vec<(usize, usize, &'a Decl)>>,
}

pub fn start(t: &Tok) -> usize {
    t.end - t.text.len()
}

pub fn is_name(t: &Tok) -> bool {
    t.kind == Kind::Word && !t.text.starts_with(|c: char| c.is_ascii_digit())
}

impl<'a> View<'a> {
    pub fn new(index: &'a Index, path: &'a str, text: &'a str) -> Self {
        let line_starts = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1));
        Self { index, path, text, toks: scan(text), line_starts: line_starts.collect(),
            places: OnceCell::new(), spans: OnceCell::new() }
    }

    fn lex(&self, i: usize) -> &str {
        self.toks.get(i).map_or("", |t| t.text)
    }

    /// The token that has the byte `at`, or that ends in it.
    pub fn token_at(&self, at: usize) -> Option<usize> {
        let inside = |t: &Tok| start(t) <= at && at <= t.end;
        let first = self.toks.iter().position(inside)?;
        let next = self.toks.get(first + 1).is_some_and(|t| inside(t) && is_name(t));
        Some(if next && !is_name(&self.toks[first]) { first + 1 } else { first })
    }

    /// Where the name of a declaration is. The text can have changed after the check, and Norn can
    /// move what comes from a macro: then it is the closest one.
    pub fn locate(&self, d: &Decl) -> Option<(usize, usize)> {
        let line = *self.line_starts.get(d.line - 1).unwrap_or(&self.text.len());
        let rest = &self.text[line..];
        let exact = line + rest.char_indices().nth(d.column - 1).map_or(rest.len(), |(i, _)| i);
        self.places_of(&d.name)
            .iter()
            .map(|i| &self.toks[*i])
            .min_by_key(|t| start(t).abs_diff(exact))
            .filter(|t| start(t).abs_diff(exact) < 2000)
            .map(|t| (start(t), t.end))
    }

    /// The tokens that are this name.
    pub fn places_of(&self, name: &str) -> &[usize] {
        let places = self.places.get_or_init(|| {
            let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
            for (i, t) in self.toks.iter().enumerate() {
                places.entry(t.text).or_default().push(i);
            }
            places
        });
        places.get(name).map_or(&[], Vec::as_slice)
    }

    /// The end of the block where a declaration is seen.
    fn scope_end(&self, from: usize) -> usize {
        let Some(at) = self.toks.iter().position(|t| start(t) >= from) else {
            return self.text.len();
        };
        let mut depth = 0;
        let mut parens = 0;
        let mut parameter = false;
        for t in &self.toks[at..] {
            match t.text {
                "(" => parens += 1,
                ")" => {
                    parens -= 1;
                    parameter |= parens < 0; // the parameters: seen in the body that comes next
                }
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth < 0 || depth == 0 && parameter {
                        return t.end;
                    }
                }
                ";" if parameter && depth == 0 => return t.end,
                _ => {}
            }
        }
        self.text.len()
    }

    /// The locals of this file: where the name is, where it stops being seen, and what it is.
    pub fn spans(&self) -> &[(usize, usize, &'a Decl)] {
        self.spans.get_or_init(|| {
            let locals = self.index.decls.iter().filter(|d| d.local && d.file == self.path);
            locals
                .filter_map(|d| {
                    let (from, _) = self.locate(d)?;
                    Some((from, self.scope_end(from), d))
                })
                .collect()
        })
    }

    /// The variables and parameters that can be used at the byte `at`, the closest one first.
    pub fn locals(&self, at: usize) -> Vec<&'a Decl> {
        let here = self.spans().iter().filter(|(from, to, _)| *from <= at && at <= *to);
        let mut found: Vec<(usize, &Decl)> = here.map(|(from, _, d)| (*from, *d)).collect();
        found.sort_by_key(|(from, _)| std::cmp::Reverse(*from));
        found.into_iter().map(|(_, d)| d).collect()
    }

    /// The type that the `extend` around the byte `at` extends.
    pub fn extended(&self, at: usize) -> Option<String> {
        let mut open: Vec<usize> = vec![];
        for (i, t) in self.toks.iter().enumerate().take_while(|(_, t)| start(t) < at) {
            match t.text {
                "{" => open.push(i),
                "}" => {
                    open.pop();
                }
                _ => {}
            }
        }
        open.iter().find_map(|brace| {
            let from = (0..*brace).rev().take(24).find(|i| self.lex(*i) == "extend")?;
            let ty = &self.text[self.toks[from].end..start(&self.toks[*brace])];
            Some(ty.trim().to_string())
        })
    }

    /// Can this file see the declaration without a namespace before it?
    pub fn sees(&self, d: &Decl) -> bool {
        if d.local || d.owner.is_some() {
            return false;
        }
        match d.what.as_str() {
            "Constant" | "Module" => d.file == self.path || d.our,
            // a file sees the names of the namespace that it's in
            _ => d.is_in(&[]) || d.file == self.path,
        }
    }

    fn name(&self, name: &str, at: usize) -> Option<Meaning> {
        match name {
            "true" | "false" => return Some(Meaning::Value("bool".into())),
            "self" => return Some(Meaning::Value(format!("{}*", self.extended(at)?))),
            _ => {}
        }
        let seen = self.spans().iter().filter(|(from, to, d)| d.name == name && *from <= at && at <= *to);
        // the closest one, and of two in the same place the first
        if let Some((_, _, d)) = seen.min_by_key(|(from, _, _)| std::cmp::Reverse(*from)) {
            return Some(Meaning::Decls(vec![(*d).clone()]));
        }

        let named = self.index.named(name).filter(|d| self.sees(d));
        // the ones of this file go first: another one can have a private name that is the same
        let mut all: Vec<&Decl> = named.collect();
        all.sort_by_key(|d| d.file != self.path);
        if let Some(first) = all.first() {
            return Some(Meaning::Decls(Self::overloads(first, &all)));
        }
        if self.index.spaces.contains(name) {
            return Some(Meaning::Space(vec![name.into()]));
        }
        self.index.types.iter().any(|t| t == name).then(|| Meaning::Type(name.into()))
    }

    fn overloads(first: &Decl, all: &[&Decl]) -> Vec<Decl> {
        if !first.is("Function") {
            return vec![first.clone()];
        }
        let mut out: Vec<Decl> = vec![];
        for d in all.iter().filter(|d| d.is("Function")) {
            if !out.iter().any(|o| o.params == d.params && o.owner == d.owner) {
                out.push((*d).clone());
            }
        }
        out
    }

    /// The names that can come after `base.`
    pub fn members(&self, base: &Meaning) -> Vec<&'a Decl> {
        self.members_in(base, self.index.decls.iter().collect())
    }

    /// The ones of these that can come after `base.`
    fn members_in(&self, base: &Meaning, all: Vec<&'a Decl>) -> Vec<&'a Decl> {
        let all_decls = all.clone();
        let decls = all.iter().copied();
        match base {
            Meaning::Space(space) => {
                let shown = |d: &&Decl| {
                    !d.local && d.owner.is_none() && if d.is("Module") { d.our } else { d.is_in(space) }
                };
                decls.filter(shown).collect()
            }
            Meaning::Value(ty) => {
                let ty = generic(ty);
                decls.filter(|d| d.method && d.owner.as_deref().map(generic) == Some(ty.clone())).collect()
            }
            Meaning::Type(ty) => {
                decls.filter(|d| d.owner.as_deref() == Some(ty)).collect()
            }
            Meaning::Decls(all) => match all.first() {
                Some(d) if d.is("Module") => self.members_in(&Meaning::Space(d.space.clone()), all_decls),
                Some(d) if d.is("Type") => self.members_in(&Meaning::Type(self.type_name(d)), all_decls),
                Some(d) if d.is("Function") => vec![],
                Some(d) => match &d.ty {
                    Some(ty) => self.members_in(&Meaning::Value(ty.clone()), all_decls),
                    None => vec![],
                },
                None => vec![],
            },
        }
    }

    /// How the compiler shows a type that was declared in a namespace: `io.out_buff`.
    fn type_name(&self, d: &Decl) -> String {
        let module = self.index.decls.iter().find(|m| m.is("Module") && m.space == d.space);
        match module {
            Some(m) => format!("{}.{}", m.name, d.name),
            None => d.space.iter().chain([&d.name]).cloned().collect::<Vec<_>>().join("."),
        }
    }

    /// What the name in the token `i` is.
    pub fn meaning(&self, i: usize) -> Option<Meaning> {
        let t = self.toks.get(i).filter(|t| is_name(t))?;
        // these three are also values
        if self.is_keyword(i) && !matches!(t.text, "self" | "true" | "false") {
            return None;
        }

        // the name of a declaration is itself
        let near = self.index.named(t.text).filter(|d| d.file == self.path);
        let mut own = near.filter(|d| !d.local && self.locate(d) == Some((start(t), t.end)));
        if let Some(d) = own.next() {
            return Some(Meaning::Decls(vec![d.clone()]));
        }

        if let Some(before) = self.before_member(i) {
            let base = self.value_ending(before)?;
            let all: Vec<&Decl> =
                self.members_in(&base, self.index.named(t.text).collect());
            if let Some(first) = all.first() {
                return Some(Meaning::Decls(Self::overloads(first, &all)));
            }
            // a namespace inside another
            let Meaning::Space(mut space) = self.as_space(base)? else { return None };
            space.push(t.text.into());
            let known = self.index.decls.iter().any(|d| d.space.starts_with(&space));
            return known.then_some(Meaning::Space(space));
        }
        self.name(t.text, start(t))
    }

    /// Is the token `i` a keyword there? `where`, `our`, `dyn`, `sizeof` and `enum` are common names in
    /// any other place, as they are for the compiler.
    pub fn is_keyword(&self, i: usize) -> bool {
        let next = self.lex(i + 1);
        match self.lex(i) {
            "where" => self.takes_where(i),
            // `our const X`, `our ..@import("lib")`, `our @define`
            "our" => next == "const" || next == ".." || next.starts_with('@'),
            "dyn" => i >= 2 && self.lex(i - 1) == "]" && self.lex(i - 2) == "[",
            "sizeof" => next == "(" && self.before_member(i).is_none(),
            "enum" => matches!(next, "{" | "[") && self.before_member(i).is_none(),
            word => RESERVED.contains(&word) || WITH_MARK.contains(&word) && next == "!",
        }
    }

    /// Can the token `i` be the `where` of a `concept` or of a `case`?
    pub fn takes_where(&self, i: usize) -> bool {
        // `concept Name = T where`, `concept Name = T :: x where`
        let concept = |name: usize| i >= name + 3 && self.lex(i - name) == "=" && self.lex(i - name - 2) == "concept";
        if concept(2) || concept(5) && self.lex(i - 2) == ":" && self.lex(i - 3) == ":" {
            return true;
        }
        // a pattern has to be complete before it: `case 1, where:` and `case let where:` are names
        let ended = |l: usize| {
            let t = &self.toks[l];
            t.kind != Kind::Other || matches!(t.text, ")" | "]") || t.text == "*" && l > 0 && self.lex(l - 1) == "."
        };
        let Some(last) = i.checked_sub(1).filter(|l| ended(*l)) else { return false };
        if matches!(self.lex(last), "case" | "let" | "as") {
            return false;
        }
        let mut k = last;
        loop {
            match self.lex(k) {
                "case" => return true,
                "where" if k != last || !matches!(k.checked_sub(1).map(|b| self.lex(b)), Some("case" | "let" | ",")) => return false,
                ")" | "]" => match self.opening(k) {
                    Some(open) => k = open,
                    None => return false,
                },
                "{" | "}" | ";" | "(" | "[" => return false,
                // `::` is part of a name, and `:` is the end of the pattern
                ":" if self.lex(k - (k > 0) as usize) == ":" => k -= 1,
                ":" => return false,
                _ => {}
            }
            let Some(before) = k.checked_sub(1) else { return false };
            k = before;
        }
    }

    fn as_space(&self, m: Meaning) -> Option<Meaning> {
        match m {
            Meaning::Space(_) => Some(m),
            Meaning::Decls(d) if d.first()?.is("Module") => Some(Meaning::Space(d[0].space.clone())),
            _ => None,
        }
    }

    /// If `.` or `::` is before the token `i`, the last token of what is before it.
    pub fn before_member(&self, i: usize) -> Option<usize> {
        if i >= 2 && self.lex(i - 1) == "." {
            Some(i - 2)
        } else if i >= 3 && self.lex(i - 1) == ":" && self.lex(i - 2) == ":" {
            Some(i - 3)
        } else {
            None
        }
    }

    fn opening(&self, close: usize) -> Option<usize> {
        let mut depth = 0;
        (0..=close).rev().find(|i| {
            match self.lex(*i) {
                ")" | "]" | "}" => depth += 1,
                "(" | "[" | "{" => depth -= 1,
                _ => {}
            }
            depth == 0
        })
    }

    /// What the expression that ends in the token `i` gives.
    pub fn value_ending(&self, i: usize) -> Option<Meaning> {
        let t = self.toks.get(i)?;
        if t.kind == Kind::Str {
            return Some(Meaning::Value("c_strz".into()));
        }
        if t.text.starts_with(|c: char| c.is_ascii_digit()) {
            let float = i >= 2 && self.lex(i - 1) == "." && t.text.len() == t.end - start(t)
                && self.lex(i - 2).starts_with(|c: char| c.is_ascii_digit());
            return Some(Meaning::Value(if float { "float64" } else { "int" }.into()));
        }
        match t.text {
            ")" => {
                let open = self.opening(i)?;
                let callee = open.checked_sub(1).filter(|c| is_name(&self.toks[*c]));
                if let Some(callee) = callee {
                    return match self.meaning(callee)? {
                        Meaning::Decls(d) if d[0].is("Function") => Some(Meaning::Value(d[0].ty.clone()?)),
                        _ => None,
                    };
                }
                // `.(value as T)`
                let cast = (open..i).rev().find(|k| self.lex(*k) == "as");
                if let Some(cast) = cast {
                    let ty = self.text[self.toks[cast].end..start(t)].trim();
                    return Some(Meaning::Value(ty.into()));
                }
                self.value_ending(i.checked_sub(1)?)
            }
            "*" if i >= 2 && self.lex(i - 1) == "." => {
                let ty = self.type_of(self.value_ending(i - 2)?)?;
                Some(Meaning::Value(ty.strip_suffix('*')?.into()))
            }
            "]" => {
                let ty = self.type_of(self.value_ending(self.opening(i)?.checked_sub(1)?)?)?;
                let inner = match ty.as_str() {
                    "c_strz" => "byte",
                    ty if ty.ends_with(']') => ty.rsplit_once('[')?.0,
                    ty => ty.strip_suffix('*')?,
                };
                Some(Meaning::Value(inner.into()))
            }
            _ => self.meaning(i),
        }
    }

    pub fn type_of(&self, m: Meaning) -> Option<String> {
        match m {
            Meaning::Value(ty) => Some(ty),
            Meaning::Decls(d) if matches!(d[0].what.as_str(), "Variable" | "Parameter" | "Constant") => {
                d[0].ty.clone()
            }
            _ => None,
        }
    }

    /// `meaning`, but of the overloads of a function only the ones that take the arguments that are
    /// in the text, if their types are known.
    pub fn chosen(&self, i: usize) -> Option<Meaning> {
        let Meaning::Decls(all) = self.meaning(i)? else { return self.meaning(i) };
        if all.len() < 2 || self.lex(i + 1) != "(" {
            return Some(Meaning::Decls(all));
        }

        let mut types: Vec<Option<String>> = vec![];
        let mut depth = 0;
        for k in i + 1..self.toks.len() {
            let ends = match self.lex(k) {
                "(" | "[" | "{" => {
                    depth += 1;
                    false
                }
                ")" | "]" | "}" => {
                    depth -= 1;
                    depth == 0 && self.lex(k - 1) != "("
                }
                "," => depth == 1,
                _ => false,
            };
            if ends {
                types.push(self.value_ending(k - 1).and_then(|m| self.type_of(m)));
            }
            if depth == 0 {
                break;
            }
        }

        let method = self.before_member(i).is_some();
        let fits = |d: &&Decl| {
            let params = split_params(&d.params);
            let params = &params[(method && d.method) as usize..];
            let any = params.last().is_some_and(|p| p.starts_with("[]"));
            (any && types.len() + 1 >= params.len() || types.len() == params.len())
                && types.iter().zip(params).all(|(ty, param)| {
                    let wanted = param.rsplit_once(' ').map_or(*param, |(ty, _)| ty);
                    ty.as_ref().is_none_or(|ty| ty == wanted) || wanted.starts_with("[]")
                })
        };
        let some: Vec<Decl> = all.iter().filter(fits).cloned().collect();
        Some(Meaning::Decls(if some.is_empty() { all } else { some }))
    }

    /// The function that is being called at the byte `at`, and the argument that `at` is in.
    pub fn call(&self, at: usize) -> Option<(usize, usize)> {
        let mut depth = 0;
        let mut commas = 0;
        for i in (0..self.toks.iter().take_while(|t| t.end <= at).count()).rev() {
            match self.lex(i) {
                ")" | "]" | "}" => depth += 1,
                "(" if depth == 0 => {
                    let callee = i.checked_sub(1).filter(|c| is_name(&self.toks[*c]))?;
                    return Some((callee, commas));
                }
                "{" | ";" if depth == 0 => return None,
                "(" | "[" | "{" => depth -= 1,
                "," if depth == 0 => commas += 1,
                _ => {}
            }
        }
        None
    }
}

/// The words that no name can have, as in the scanner of the compiler.
pub const RESERVED: &[&str] = &[
    "as", "break", "case", "concept", "const", "constexpr", "continue", "default", "defer", "else", "export", "extend",
    "extern", "false", "fn", "for", "if", "let", "mut", "namespace", "nil", "ns_using", "reg", "reg_ok", "repeat",
    "return", "self", "switch", "true", "unfold", "using", "var", "while",
];
/// The ones that are a keyword with a `!` after them.
const WITH_MARK: &[&str] = &[
    "asm", "atomic", "nopanic", "panic", "set_symbol", "syscall", "thread", "unsafe", "volatile",
];

/// `|int, bool| a, int b` -> `|int, bool| a` and `int b`
pub fn split_params(params: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut from = 0;
    let (mut tuple, mut note) = (false, false);
    for (i, c) in params.char_indices() {
        match c {
            '`' => note = !note,
            '|' if !note => tuple = !tuple,
            ',' if !tuple && !note => {
                out.push(params[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(params[from..].trim());
    out.retain(|p| !p.is_empty());
    out
}

/// `int[4]` -> `int[N]`: an array of any size has the functions of `[int; N]`.
fn generic(ty: &str) -> String {
    match ty.rsplit_once('[') {
        Some((elem, _)) if ty.ends_with(']') => format!("{elem}[N]"),
        _ => ty.to_string(),
    }
}

/// The comment right above a line (which starts at 1).
pub fn comment_above(text: &str, line: usize) -> String {
    let lines: Vec<&str> = text.lines().take(line - 1).collect();
    let above = lines.iter().rev().map(|l| l.trim_start()).take_while(|l| l.starts_with("--"));
    let mut above: Vec<&str> = above.map(|l| l.trim_start_matches('-').trim()).collect();
    above.reverse();
    above.join("\n")
}

/// The programs that were checked, by the file where each one starts.
#[derive(Default)]
pub struct Programs {
    pub all: HashMap<String, Index>,
}

impl Programs {
    /// The program that has the file. One that starts in it wins.
    pub fn of(&self, path: &str) -> Option<&Index> {
        self.all
            .get(path)
            .or_else(|| self.all.values().find(|i| i.files.iter().any(|f| f == path)))
    }
}
