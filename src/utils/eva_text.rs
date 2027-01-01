//! Eva in Rust: a text becomes a `Value`, a `Value` becomes a text, and a file is changed without losing what its
//! owner wrote in it (`Document`).
//!
//! `eva.rs` is the other half: libeva, that also does the functions (`env("HOME")`). Here they are only text, `Value::Code`,
//! as who changes a file doesn't want what they gave in this machine to be written in it. The grammar is the one of libeva.
use std::{fmt, fs, ops::Range, path::Path};

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    String(String),
    Number(f64),
    Bool(bool),
    List(Vec<Value>),
    /// In the order of the file.
    Map(Vec<(String, Value)>),
    /// A function with its arguments, or the name of another field: as it is written.
    Code(String),
    #[default]
    Nil,
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::String(text.into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::String(text)
    }
}

impl From<f64> for Value {
    fn from(number: f64) -> Self {
        Value::Number(number)
    }
}

impl From<bool> for Value {
    fn from(bool: bool) -> Self {
        Value::Bool(bool)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Self {
        Value::List(items.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value>, const N: usize> From<[(&str, T); N]> for Value {
    fn from(items: [(&str, T); N]) -> Self {
        Value::Map(items.into_iter().map(|(name, value)| (name.into(), value.into())).collect())
    }
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Value::List(items) => Some(items),
            _ => None,
        }
    }

    /// The one of a map.
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Map(items) => items.iter().find(|(n, _)| n == name).map(|(_, value)| value),
            _ => None,
        }
    }
}

// ------------------------------------------------------------------------------- to text

/// What is longer than this has a line for each value.
const WIDE: usize = 90;
const INDENT: &str = "    ";

/// Ends a word, for libeva.
fn ends_word(c: char) -> bool {
    c.is_whitespace() || matches!(c, ':' | '(' | ')' | ',' | ']' | '}')
}

fn is_word(text: &str) -> bool {
    !text.is_empty() && !text.contains(ends_word) && !text.starts_with(['"', '\'', '@', '[', '{'])
}

fn quoted(text: &str) -> Result<String, String> {
    // Eva has no `\"`: the text would end there, and the rest would be read as something else
    if text.contains('"') {
        return Err(format!("a text of Eva can't have a `\"` inside: {text}"));
    }
    Ok(format!("\"{text}\""))
}

fn key(name: &str) -> Result<String, String> {
    if is_word(name) { Ok(name.into()) } else { Ok(format!("[{}]", quoted(name)?)) }
}

fn write_value(value: &Value, deep: usize) -> Result<String, String> {
    let (open, close, parts) = match value {
        Value::String(s) => return quoted(s),
        Value::Number(n) if !n.is_finite() => return Err(format!("{n} isn't a number of Eva")),
        Value::Number(n) => return Ok(n.to_string()),
        Value::Bool(b) => return Ok(b.to_string()),
        Value::Nil => return Ok("nil".into()),
        Value::Code(code) => return Ok(code.clone()),
        Value::List(items) => ("[", "]", items.iter().map(|v| write_value(v, deep + 1)).collect::<Result<Vec<_>, _>>()?),
        Value::Map(items) => ("{", "}", items.iter().map(|(name, v)| Ok(format!("{}: {}", key(name)?, write_value(v, deep + 1)?))).collect::<Result<Vec<_>, String>>()?),
    };
    if parts.is_empty() {
        return Ok(format!("{open}{close}"));
    }
    let line = format!("{open} {} {close}", parts.join(", "));
    if line.chars().count() + deep * INDENT.len() <= WIDE && !line.contains('\n') {
        return Ok(line);
    }
    let inside = INDENT.repeat(deep + 1);
    Ok(format!("{open}\n{inside}{}\n{}{close}", parts.join(&format!(",\n{inside}")), INDENT.repeat(deep)))
}

/// As it is written after the `:`.
pub fn to_string(value: &Value) -> Result<String, String> {
    write_value(value, 0)
}

// ------------------------------------------------------------------------------- from text

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

/// A value, and where it is in the text.
#[derive(Debug, Clone)]
struct Node {
    place: Range<usize>,
    kind: Kind,
}

#[derive(Debug, Clone)]
enum Kind {
    One(Value),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    fn value(&self) -> Value {
        match &self.kind {
            Kind::One(value) => value.clone(),
            Kind::List(items) => Value::List(items.iter().map(Node::value).collect()),
            Kind::Map(items) => Value::Map(items.iter().map(|(name, node)| (name.clone(), node.value())).collect()),
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn fail<T>(&self, what: impl Into<String>) -> Result<T, Error> {
        let at = self.at.min(self.text.len());
        Err(Error { line: self.text[..at].matches('\n').count() + 1, what: what.into() })
    }

    fn spaces(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.take();
        }
    }

    /// Spaces, and the lines that start with a `'`.
    fn blank(&mut self) {
        self.spaces();
        while self.peek() == Some('\'') {
            while self.take().is_some_and(|c| c != '\n') {}
            self.spaces();
        }
    }

    fn word(&mut self) -> &'a str {
        let start = self.at;
        while self.peek().is_some_and(|c| !ends_word(c)) {
            self.take();
        }
        &self.text[start..self.at]
    }

    fn string(&mut self) -> Result<String, Error> {
        self.take();
        let start = self.at;
        match self.text[start..].find('"') {
            Some(size) => {
                self.at = start + size + 1;
                Ok(self.text[start..start + size].into())
            }
            None => self.fail("this text doesn't end: a `\"` is missing"),
        }
    }

    fn value(&mut self) -> Result<Node, Error> {
        self.spaces();
        let start = self.at;
        let kind = match self.peek() {
            None => return self.fail("a value is missing"),
            Some('"') => Kind::One(Value::String(self.string()?)),
            Some('[') => Kind::List(self.list(']')?),
            Some('{') => Kind::Map(self.map()?),
            Some(_) => Kind::One(self.plain()?),
        };
        Ok(Node { place: start..self.at, kind })
    }

    fn plain(&mut self) -> Result<Value, Error> {
        let start = self.at;
        let word = self.word();
        match word {
            "" => return self.fail(format!("expected a value, and there is `{}`", self.peek().unwrap_or(' '))),
            "true" => return Ok(Value::Bool(true)),
            "false" => return Ok(Value::Bool(false)),
            "nil" => return Ok(Value::Nil),
            _ => {}
        }
        if self.peek() == Some('(') {
            self.list(')')?;
            return Ok(Value::Code(self.text[start..self.at].into()));
        }
        match word.parse::<f64>() {
            Ok(number) if number.is_finite() => Ok(Value::Number(number)),
            _ => Ok(Value::Code(word.into())),
        }
    }

    /// `[ a, b ]`, and the arguments of a function.
    fn list(&mut self, close: char) -> Result<Vec<Node>, Error> {
        self.take();
        let mut items = Vec::new();
        loop {
            self.blank();
            if self.peek() == Some(close) {
                break;
            }
            items.push(self.value()?);
            self.blank();
            match self.peek() {
                Some(',') => _ = self.take(),
                Some(c) if c == close => break,
                Some(c) => return self.fail(format!("expected `,` or `{close}`, and there is `{c}`")),
                None => return self.fail(format!("a `{close}` is missing")),
            }
        }
        self.take();
        Ok(items)
    }

    fn map(&mut self) -> Result<Vec<(String, Node)>, Error> {
        self.take();
        let mut items = Vec::new();
        loop {
            self.blank();
            let name = match self.peek() {
                None => return self.fail("a `}` is missing"),
                Some('}') => break,
                Some('[') => {
                    self.take();
                    self.blank();
                    if self.peek() != Some('"') {
                        return self.fail("expected a text inside of the `[` `]` of a name");
                    }
                    let name = self.string()?;
                    self.blank();
                    if self.take() != Some(']') {
                        return self.fail("expected a `]` after the name");
                    }
                    name
                }
                Some(_) => self.word().into(),
            };
            if name.is_empty() || self.take() != Some(':') {
                return self.fail(format!("expected a name and a `:`, as in `{{ name: value }}`, and there is `{name}`"));
            }
            let value = self.value()?;
            items.push((name, value));
            // the comma between two of them is optional
            self.blank();
            if self.peek() == Some(',') {
                self.take();
            }
        }
        self.take();
        Ok(items)
    }
}

/// Only a value, without the name of a field.
#[cfg(test)]
pub fn from_str(text: &str) -> Result<Value, Error> {
    let mut parser = Parser { text, at: 0 };
    let node = parser.value()?;
    parser.blank();
    if parser.peek().is_some() { parser.fail("there is more after the value") } else { Ok(node.value()) }
}

// ------------------------------------------------------------------------------- a file that is changed

#[derive(Debug, Clone)]
struct Field {
    section: String,
    name: String,
    node: Node,
}

/// A step to what is inside of a field.
#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    Item(usize),
    Name(&'a str),
}

/// The text of a file, and what is in it. A change only touches the value that it's about: the comments, the spaces and the
/// order stay. What can't be changed is an error, and then the text is the same as before.
#[derive(Debug, Clone)]
pub struct Document {
    text: String,
    fields: Vec<Field>,
    /// Name, and where its line ends.
    sections: Vec<(String, usize)>,
}

impl Document {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut parser = Parser { text, at: 0 };
        let (mut fields, mut sections, mut section, mut name) = (Vec::new(), Vec::new(), String::from("root"), "");
        loop {
            parser.blank();
            match parser.peek() {
                None => break,
                Some('@') => {
                    parser.take();
                    parser.spaces();
                    section = parser.word().into();
                    sections.push((section.clone(), parser.at));
                    name = "";
                }
                Some(':') => {
                    if name.is_empty() {
                        return parser.fail("there is a `:` without a name before it");
                    }
                    parser.take();
                    fields.push(Field { section: section.clone(), name: name.into(), node: parser.value()? });
                    name = "";
                }
                Some(c) => {
                    name = parser.word();
                    if name.is_empty() {
                        return parser.fail(format!("there is a `{c}` out of place"));
                    }
                }
            }
        }
        Ok(Document { text: text.into(), fields, sections })
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::parse(&text).map_err(|e| e.to_string())
    }

    /// Whole or not at all, and where a link points to.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        replace_file(path, &self.text)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    // libeva gives the first one too, when a name is there twice
    fn field(&self, section: &str, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.section == section && f.name == name)
    }

    fn node(&self, section: &str, name: &str, steps: &[Step]) -> Option<&Node> {
        steps.iter().try_fold(&self.field(section, name)?.node, |node, step| match (&node.kind, step) {
            (Kind::List(items), Step::Item(i)) => items.get(*i),
            (Kind::Map(items), Step::Name(name)) => items.iter().find(|(n, _)| n == name).map(|(_, node)| node),
            _ => None,
        })
    }

    pub fn get(&self, section: &str, name: &str) -> Option<Value> {
        self.field(section, name).map(|f| f.node.value())
    }

    fn new_line(&self) -> &'static str {
        if self.text.contains("\r\n") { "\r\n" } else { "\n" }
    }

    /// The spaces before the first thing of the line of `at`.
    fn indent(&self, at: usize) -> &str {
        let line = &self.text[self.text[..at].rfind('\n').map_or(0, |n| n + 1)..at];
        &line[..line.len() - line.trim_start().len()]
    }

    fn end_of_line(&self, at: usize) -> usize {
        self.text[at..].find('\n').map_or(self.text.len(), |n| at + n - self.text[at..at + n].ends_with('\r') as usize)
    }

    /// Puts `new` in the place of what was there, and reads it all again.
    fn put(&mut self, place: Range<usize>, new: &str) -> Result<(), String> {
        let new = if self.new_line() == "\r\n" { new.replace("\r\n", "\n").replace('\n', "\r\n") } else { new.into() };
        let text = [&self.text[..place.start], &new, &self.text[place.end..]].concat();
        *self = Self::parse(&text).map_err(|e| format!("the change doesn't fit there ({e})"))?;
        Ok(())
    }

    /// Changes a value, or makes the field: after the last one of its section.
    pub fn set(&mut self, section: &str, name: &str, value: &Value) -> Result<(), String> {
        let written = to_string(value)?;
        if let Some(field) = self.field(section, name) {
            let place = field.node.place.clone();
            return self.put(place, &written);
        }
        if !is_word(name) || !(is_word(section)) {
            return Err(format!("`{name}` can't be the name of a field of `@{section}`"));
        }
        let last = self.fields.iter().rev().find(|f| f.section == section).map(|f| f.node.place.end)
            .or_else(|| self.sections.iter().find(|(s, _)| s == section).map(|(_, end)| *end));
        match last {
            Some(end) => {
                // what comes in the same line after the value is a comment, or another field
                let line = self.end_of_line(end);
                let rest = self.text[end..line].trim();
                let at = if rest.is_empty() || rest.starts_with('\'') { line } else { end };
                self.put(at..at, &format!("\n{name}: {written}{}", if at == end && at != line { "\n" } else { "" }))
            }
            None => {
                let gap = if self.text.is_empty() { "" } else if self.text.ends_with('\n') { "\n" } else { "\n\n" };
                let end = self.text.len();
                self.put(end..end, &format!("{gap}@{section}\n{name}: {written}\n"))
            }
        }
    }

    /// Changes what is inside of a field: `&[Step::Item(0)]` is the first one of a list.
    pub fn set_in(&mut self, section: &str, name: &str, steps: &[Step], value: &Value) -> Result<(), String> {
        let place = self.node(section, name, steps).ok_or_else(|| missing(section, name))?.place.clone();
        self.put(place, &to_string(value)?)
    }

    /// One more in the end of a list, in the style of the others.
    pub fn push(&mut self, section: &str, name: &str, steps: &[Step], value: &Value) -> Result<(), String> {
        let node = self.node(section, name, steps).ok_or_else(|| missing(section, name))?;
        let Kind::List(items) = &node.kind else { return Err(format!("`{name}` of `@{section}` isn't a list")) };
        let places = items.iter().map(|n| n.place.clone()).collect();
        self.append(node.place.clone(), places, to_string(value)?)
    }

    /// One more name in a map.
    pub fn insert(&mut self, section: &str, name: &str, steps: &[Step], own: &str, value: &Value) -> Result<(), String> {
        let node = self.node(section, name, steps).ok_or_else(|| missing(section, name))?;
        let Kind::Map(items) = &node.kind else { return Err(format!("`{name}` of `@{section}` isn't a map")) };
        if items.iter().any(|(n, _)| n == own) {
            return Err(format!("`{own}` is already there"));
        }
        let places = items.iter().map(|(_, n)| n.place.clone()).collect();
        self.append(node.place.clone(), places, format!("{}: {}", key(own)?, to_string(value)?))
    }

    fn append(&mut self, whole: Range<usize>, items: Vec<Range<usize>>, new: String) -> Result<(), String> {
        let Some(last) = items.last() else {
            let at = whole.start + 1;
            let close = if self.text[at..].starts_with([']', '}']) { " " } else { "" };
            return self.put(at..at, &format!(" {new}{close}"));
        };
        // a line for each one, or all in the same
        let before = items.len().checked_sub(2).map_or(whole.start, |i| items[i].end);
        let between = if self.text[before..last.start].contains('\n') { format!("\n{}", self.indent(last.start)) } else { " ".into() };
        self.put(last.end..last.end, &format!(",{between}{new}"))
    }
}

fn missing(section: &str, name: &str) -> String {
    format!("there is no `{name}` like that in `@{section}`")
}

/// The file is never half written, and keeps its permissions.
pub fn replace_file(path: &Path, text: &str) -> Result<(), String> {
    let path = path.canonicalize().unwrap_or_else(|_| path.into());
    let half = path.with_file_name(format!(".{}.new", path.file_name().unwrap_or_default().to_string_lossy()));
    let done = fs::write(&half, text)
        .and_then(|_| fs::metadata(&path).map_or(Ok(()), |m| fs::set_permissions(&half, m.permissions())))
        .and_then(|_| fs::rename(&half, &path));
    done.map_err(|e| { let _ = fs::remove_file(&half); format!("can't write {}: {e}", path.display()) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::eva::{Eva, EvaValue};

    fn doc(text: &str) -> Document {
        Document::parse(text).unwrap()
    }

    #[test]
    fn values_go_and_come_back() {
        let value = Value::Map(vec![
            ("name".into(), "ana maria".into()),
            ("with space".into(), 1.5.into()),
            ("list".into(), vec![1.0, -2.0, 1e21, 0.1].into()),
            ("deep".into(), Value::List(vec![[("a", true), ("b", false)].into(), Value::Nil, Value::List(vec![]), Value::Map(vec![])])),
            ("long".into(), (0..40).map(|i| format!("number {i}")).collect::<Vec<_>>().into()),
            ("code".into(), Value::Code("env(\"HOME\")".into())),
            ("text".into(), "two\nlines, 'this' ]} @x: é".into()),
        ]);
        let text = to_string(&value).unwrap();
        assert_eq!(from_str(&text).unwrap(), value, "{text}");
        assert_eq!(to_string(&["a", "b"].map(Value::from).to_vec().into()).unwrap(), r#"[ "a", "b" ]"#);
        assert!(to_string(&"a \" b".into()).is_err());
        assert!(to_string(&f64::NAN.into()).is_err());
    }

    #[test]
    fn what_is_wrong_says_where() {
        for (text, line) in [("@a\nb: \"x", 2), ("@a\n\nb: [ 1 2 ]", 3), ("@a\nb: { x 1 }", 2), (": 1", 1), ("@a\nb: [ 1,\n2", 3), ("@a\nb:", 2), ("@a\nb: ]", 2), ("a: f(1", 1)] {
            assert_eq!(Document::parse(text).expect_err(text).line, line, "{text}");
        }
    }

    const FILE: &str = "@target\n' the entry\nmain: \"src/main.crl\" ' here\n\nartifacts: [\n    \"auto\", ' this machine\n    { target: \"x86_64-windows\" libs: [ \"shared:a\" ] }\n]\n\n@precompiler\nname: \"norn\"\n";

    #[test]
    fn a_change_keeps_the_rest() {
        let mut d = doc(FILE);
        d.set("target", "libs", &"shared:b".into()).unwrap();
        assert_eq!(d.text(), FILE.replace("]\n\n@pre", "]\nlibs: \"shared:b\"\n\n@pre"));
        d.set("target", "libs", &"shared:c".into()).unwrap();
        assert_eq!(d.text(), FILE.replace("]\n\n@pre", "]\nlibs: \"shared:c\"\n\n@pre"));

        let mut d = doc(FILE);
        d.push("target", "artifacts", &[Step::Item(1), Step::Name("libs")], &"shared:b".into()).unwrap();
        assert_eq!(d.text(), FILE.replace("\"shared:a\" ]", "\"shared:a\", \"shared:b\" ]"));
        d.push("target", "artifacts", &[], &"wasm64-web".into()).unwrap();
        assert!(d.text().contains("] },\n    \"wasm64-web\"\n]"), "{}", d.text());
        d.insert("target", "artifacts", &[Step::Item(1)], "outputs", &vec!["native-bin"].into()).unwrap();
        assert!(d.text().contains("\"shared:b\" ], outputs: [ \"native-bin\" ] }"), "{}", d.text());
        d.set_in("target", "artifacts", &[Step::Item(0)], &[("target", "auto")].into()).unwrap();
        assert!(d.text().contains("    { target: \"auto\" }, ' this machine\n"), "{}", d.text());
        d.set("new", "x", &1.0.into()).unwrap();
        assert!(d.text().ends_with("name: \"norn\"\n\n@new\nx: 1\n"));
    }

    #[test]
    fn the_places_that_are_hard() {
        let set = |text: &str, section, name| { let mut d = doc(text); d.set(section, name, &1.0.into()).unwrap(); d.text().to_string() };
        assert_eq!(set("", "a", "b"), "@a\nb: 1\n");
        assert_eq!(set("@a", "a", "b"), "@a\nb: 1");
        assert_eq!(set("@a\nx: 2", "a", "b"), "@a\nx: 2\nb: 1");
        assert_eq!(set("@a\nx: 2 ' c\n@z\n", "a", "b"), "@a\nx: 2 ' c\nb: 1\n@z\n");
        assert_eq!(set("@a\nx: 2 y: 3\n", "a", "b"), "@a\nx: 2 y: 3\nb: 1\n");
        assert_eq!(set("@a x: 2 @b y: 3\n", "a", "b"), "@a x: 2\nb: 1\n @b y: 3\n");
        assert_eq!(set("@a\r\nx: 2\r\n\r\n@b\r\n", "a", "b"), "@a\r\nx: 2\r\nb: 1\r\n\r\n@b\r\n");

        let push = |text: &str| { let mut d = doc(text); d.push("a", "x", &[], &"n".into()).unwrap(); d.text().to_string() };
        assert_eq!(push("@a\nx: []\n"), "@a\nx: [ \"n\" ]\n");
        assert_eq!(push("@a\nx: [ ]\n"), "@a\nx: [ \"n\" ]\n");
        assert_eq!(push("@a\nx: [ 1, ]\n"), "@a\nx: [ 1, \"n\", ]\n");
        assert_eq!(push("@a\nx: [\n  1\n]\n"), "@a\nx: [\n  1,\n  \"n\"\n]\n");

        let mut d = doc("@a\nx: 1\nb: f(x)\n");
        let was = d.text().to_string();
        assert!(d.push("a", "x", &[], &1.0.into()).is_err() && d.push("a", "no", &[], &1.0.into()).is_err() && d.set("a", "y", &"\"".into()).is_err() && d.set("a", "y z", &1.0.into()).is_err());
        assert_eq!(d.text(), was);
        assert_eq!(d.get("a", "b"), Some(Value::Code("f(x)".into())));
    }

    /// The same thing read by libeva, that is the one the compiler uses.
    fn same(own: &Value, other: EvaValue) -> bool {
        match (own, other) {
            (Value::String(a), EvaValue::String(b)) => *a == b,
            (Value::Number(a), EvaValue::Number(b)) => *a == b,
            (Value::Bool(a), EvaValue::Boolean(b)) => *a == b,
            (Value::Nil, EvaValue::Nil) | (Value::Code(_), _) => true,
            (Value::List(a), EvaValue::List(b)) => a.len() as i32 == b.len() && a.iter().enumerate().all(|(i, v)| same(v, b.get(i as i32))),
            (Value::Map(a), EvaValue::Map(b)) => a.len() as i32 == b.len() && a.iter().all(|(n, v)| same(v, b.get(n.as_str()))),
            _ => false,
        }
    }

    #[test]
    fn libeva_reads_the_same() {
        let path = std::env::temp_dir().join(format!("carla-eva-{}.eva", std::process::id()));
        let check = |text: &str| {
            fs::write(&path, text).unwrap();
            let (own, other) = (doc(text), Eva::try_open(&path.to_string_lossy()).expect(text));
            for field in &own.fields {
                assert!(same(&own.get(&field.section, &field.name).unwrap(), other.get(&field.section, &field.name)), "{}.{} in\n{text}", field.section, field.name);
            }
        };
        for text in [FILE, include_str!("../../default/target.eva"), "@a\nx : 1\n' c\ny: [ ' c\n 1, ' c\n 2 ]\nz: { [\"a b\"]: nil c: [ ] d: { } }"] {
            check(text);
        }

        // values made by chance, written by this and read by both
        let mut seed = 7u64;
        let mut next = |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
        fn make(next: &mut dyn FnMut(u64) -> u64, deep: u32) -> Value {
            let names = ["a", "b-c", "with space", "é", "x1", "[", "'q"];
            match next(if deep > 2 { 5 } else { 8 }) {
                0 => ["", "shared:x", "a 'b' , ]}", "@x: 1", "é\n  two"][next(5) as usize].into(),
                1 => (next(2000) as f64 - 1000.0).into(),
                2 => (next(1000) as f64 / 7.0).into(),
                3 => (next(2) == 0).into(),
                4 => Value::Nil,
                5 | 6 => Value::List((0..next(6)).map(|_| make(next, deep + 1)).collect()),
                _ => { let from = next(7) as usize; Value::Map((0..next(5) as usize).map(|i| (names[(from + i) % 7].into(), make(next, deep + 1))).collect()) }
            }
        }
        for _ in 0..400 {
            let mut d = doc("' a file\n@one\nfirst: 1 ' c\n\n@two\nlast: \"x\"\n");
            for name in ["v", "w", "v"] {
                let value = make(&mut next, 0);
                d.set("one", name, &value).unwrap();
                assert_eq!(d.get("one", name), Some(value));
            }
            if matches!(d.get("one", "v"), Some(Value::List(_))) { d.push("one", "v", &[], &make(&mut next, 1)).unwrap(); }
            if matches!(d.get("one", "w"), Some(Value::Map(_))) { d.insert("one", "w", &[], "new one", &make(&mut next, 1)).unwrap(); }
            assert!(d.text().starts_with("' a file\n@one\nfirst: 1 ' c\n") && d.text().ends_with("\n\n@two\nlast: \"x\"\n"), "{}", d.text());
            check(d.text());
        }
        fs::remove_file(path).unwrap();
    }
}
