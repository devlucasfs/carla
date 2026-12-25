//! The formatter. It only changes spaces and lines. Where a line breaks is a choice of who writes,
//! and so are the columns that were aligned by hand, but for a tuple with notes: each member goes
//! in a line of its own, with the notes in one column.

use crate::compiler::modules::starts_comment;

/// Words that aren't a value: what comes after them starts an expression or a type.
const KEYWORDS: &[&str] = &[
    "as", "case", "concept", "const", "constexpr", "defer", "else", "export", "extend", "extern",
    "fn", "for", "if", "in", "let", "mut", "namespace", "our", "reg", "reg_ok", "repeat", "return",
    "set_symbol!", "sizeof", "switch", "unfold", "using", "var", "where", "while",
];

/// Longest first.
const OPERATORS: &[&str] = &[
    "<<=", ">>=", "..=", ".*", "..", ":=", "::", "->", "++", "--", "+=", "-=", "*=", "/=", "%=",
    "&=", "|=", "^=", "~=", "==", "!=", "<=", ">=", "<<", ">>", "&&", "||", "//",
];

/// Always between two values, with a space on each side.
const BINARY: &[&str] = &[
    "<<=", ">>=", ":=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "~=", "==", "!=", "<=",
    ">=", "<<", ">>", "&&", "||", "//", "=", "%", "/", "^",
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Text,
    Note,
    Comment,
    Sign,
}

#[derive(Debug, Clone, Copy)]
struct Tok<'a> {
    kind: Kind,
    text: &'a str,
    /// Column in the original, and how many spaces are before it.
    col: usize,
    gap: usize,
}

type Line<'a> = Vec<Tok<'a>>;

/// The lines that have something, and how many blank ones come before each.
fn lex(text: &str, tab: usize) -> Vec<(usize, Line<'_>)> {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'@' || b >= 0x80;
    let mut lines: Vec<(usize, Line)> = vec![];
    let mut line: Line = vec![];
    let (mut i, mut col, mut gap, mut blank) = (0, 0, 0, 0);
    let mut last = "";

    while i < bytes.len() {
        let c = bytes[i];
        let rest = &text[i..];
        if c == b'\n' {
            match line.is_empty() {
                true => blank += 1,
                false => lines.push((std::mem::take(&mut blank), std::mem::take(&mut line))),
            }
            (i, col, gap) = (i + 1, 0, 0);
            continue;
        }
        if c.is_ascii_whitespace() {
            let width = if c == b'\t' { tab - col % tab } else { (c == b' ') as usize };
            (i, col, gap) = (i + 1, col + width, gap + width);
            continue;
        }

        let line_end = rest.find('\n').unwrap_or(rest.len());
        // from `i`, the end of a text that starts in `from`
        let closed = |from: usize, quote: u8, escapes: bool| {
            let mut k = from + 1;
            while k < line_end && bytes[i + k] != quote {
                k += if escapes && bytes[i + k] == b'\\' { 2 } else { 1 };
            }
            (k + 1).min(line_end)
        };
        let (kind, len) = if starts_comment(text, i, line.is_empty(), last) {
            (Kind::Comment, rest[..line_end].trim_end().len())
        } else if c == b'"' {
            (Kind::Text, closed(0, b'"', true))
        } else if c == b'`' {
            (Kind::Note, closed(0, b'`', false))
        } else if c == b'\\' {
            // `\ 10 "text"`: what is before the quotes is part of the text
            let quote = rest[..line_end].find('"');
            (Kind::Text, quote.map_or(1, |q| closed(q, b'"', true)))
        } else if rest.starts_with("runa:") {
            (Kind::Text, runa(rest))
        } else if c.is_ascii_digit() {
            (Kind::Word, number(bytes, i))
        } else if word(c) {
            let len = bytes[i..].iter().take_while(|b| word(**b)).count();
            // `syscall!`, but not `a!=b`
            let bang = bytes.get(i + len) == Some(&b'!') && bytes.get(i + len + 1) != Some(&b'=');
            (Kind::Word, len + bang as usize)
        } else {
            let found = OPERATORS.iter().find(|o| rest.starts_with(**o));
            (Kind::Sign, found.map_or(1, |o| o.len()))
        };

        let mut len = len.max(1);
        while !rest.is_char_boundary(len) {
            len += 1;
        }
        line.push(Tok { kind, text: &rest[..len], col, gap });
        if kind != Kind::Comment {
            last = line.last().unwrap().text;
        }
        (i, col, gap) = (i + len, col + width(&rest[..len]), 0);
    }
    if !line.is_empty() {
        lines.push((blank, line));
    }
    lines
}

/// The Lua of a `constexpr(runa: ...)`, up to the `)` that closes it.
fn runa(rest: &str) -> usize {
    let (mut depth, mut text, mut before) = (0, false, ' ');
    for (i, c) in rest.char_indices() {
        match c {
            '"' if before != '\\' => text = !text,
            '(' if !text => depth += 1,
            ')' if !text && depth == 0 => return rest[..i].trim_end().len(),
            ')' if !text => depth -= 1,
            _ => {}
        }
        before = c;
    }
    rest.trim_end().len()
}

fn number(bytes: &[u8], start: usize) -> usize {
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut i = start;
    let based = bytes[i] == b'0' && matches!(bytes.get(i + 1), Some(b'x' | b'b' | b'o'));
    while !based && digit(i) {
        i += 1;
    }
    if !based && bytes.get(i) == Some(&b'.') && digit(i + 1) {
        i += 1;
        while digit(i) {
            i += 1;
        }
    }
    let signed = matches!(bytes.get(i + 1), Some(b'+' | b'-')) as usize;
    if !based && matches!(bytes.get(i), Some(b'e' | b'E')) && digit(i + 1 + signed) {
        i += 1 + signed;
    }
    while bytes.get(i).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_') {
        i += 1;
    }
    i - start
}

fn width(text: &str) -> usize {
    text.chars().count()
}

/// Something that is open.
struct Frame {
    open: &'static str,
    /// Of the line that opens it, and of what is inside.
    indent: usize,
    inner: usize,
    /// If something comes after the opening in its line, the column of it: before and now.
    align: Option<(usize, usize)>,
    /// The indentation of the statement that is being written inside it: before and now.
    statement: (usize, usize),
    /// After an `if`, a `while`...: its `:` isn't the one of a `case`.
    header: bool,
    case: bool,
    tuple: Tuple,
}

/// The tokens of a tuple type, by their line and their place in it.
#[derive(Default)]
struct Tuple {
    notes: Vec<(usize, usize)>,
    /// What starts a line if it has notes: each member, and the `|` that closes it.
    starts: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// A name, a number, a `)`: an operator can come after it.
    Value,
    /// `-` in `-x`: glued to what comes after it.
    Prefix,
    Open,
    /// Leaves the space after it as it is.
    Same,
    Other,
}

struct Placed<'a> {
    toks: Vec<(Tok<'a>, usize)>, // with the new column
    old_indent: usize,
    /// The last token that isn't a comment.
    last: Option<(Tok<'a>, Role)>,
}

/// The text formatted. `None` if it can't be: something is open, or closed twice.
pub fn format(text: &str, tab: usize) -> Option<String> {
    // without its last quote, a text has code in it, and the code after it is in a text
    let open = |t: &Tok| {
        let quote = match t.kind {
            Kind::Note => '`',
            Kind::Text if t.text.starts_with('"') => '"',
            _ => return false,
        };
        let mut rest = t.text[1..].chars();
        while let Some(c) = rest.next() {
            if c == quote {
                return false;
            }
            if c == '\\' && quote == '"' {
                rest.next();
            }
        }
        true
    };
    if lex(text, tab).iter().flat_map(|(_, l)| l).any(open) {
        return None;
    }

    let mut now = pass(&split(text, tab)?, tab)?;
    // a change can align, or not, what is next to it
    for _ in 0..4 {
        let next = pass(&now, tab)?;
        if next == now {
            break;
        }
        now = next;
    }

    // whatever happens above, the code has to be the same
    let words = |text| -> Vec<&str> {
        lex(text, tab).into_iter().flat_map(|(_, l)| l).map(|t| t.text).collect()
    };
    (words(text) == words(&now)).then(|| match text.contains("\r\n") {
        true => now.replace("\r\n", "\n").replace('\n', "\r\n"),
        false => now,
    })
}

/// Breaks the lines of the tuples with notes.
fn split(text: &str, tab: usize) -> Option<String> {
    let lines = lex(text, tab);
    let (_, tuples) = arrange(&lines, tab)?;
    let mut breaks: Vec<(usize, usize)> = tuples.into_iter().flat_map(|t| t.starts).collect();
    breaks.retain(|(n, i)| *i > 0 && lines[*n].1[*i].kind != Kind::Comment);
    if breaks.is_empty() {
        return Some(text.into());
    }

    let mut out = String::new();
    for (n, (blank, line)) in lines.iter().enumerate() {
        out.extend(std::iter::repeat_n('\n', *blank));
        for (i, tok) in line.iter().enumerate() {
            let broken = breaks.contains(&(n, i));
            if broken {
                out.push('\n');
            }
            out.extend(std::iter::repeat_n(' ', if broken { line[0].col + tab } else { tok.gap }));
            out.push_str(tok.text);
        }
        out.push('\n');
    }
    Some(out)
}

fn pass(text: &str, tab: usize) -> Option<String> {
    let lines = lex(text, tab);
    let (mut placed, tuples) = arrange(&lines, tab)?;

    // the notes of each tuple
    for tuple in &tuples {
        let alone = |(n, i): &(usize, usize)| {
            *i > 0 && tuple.notes.iter().filter(|(line, _)| line == n).count() == 1
        };
        let notes: Vec<_> = tuple.notes.iter().copied().filter(alone).collect();
        let after = |(n, i): &(usize, usize)| {
            let (before, at) = placed[*n].toks[i - 1];
            at + width(before.text) + 1
        };
        let Some(column) = notes.iter().map(after).max() else { continue };
        for (n, i) in notes {
            move_to(&mut placed[n], i, column);
        }
    }
    align_comments(&mut placed);

    let mut out = String::new();
    for (n, line) in placed.iter().enumerate() {
        if n > 0 && lines[n].0 > 0 {
            out.push('\n');
        }
        let mut at = 0;
        for (tok, column) in &line.toks {
            out.extend(std::iter::repeat_n(' ', column.saturating_sub(at)));
            out.push_str(tok.text);
            at = column.max(&at) + width(tok.text);
        }
        out.push('\n');
    }
    Some(out)
}

/// The column of each token, and the tuples that have notes.
fn arrange<'a>(lines: &[(usize, Line<'a>)], tab: usize) -> Option<(Vec<Placed<'a>>, Vec<Tuple>)> {
    let mut tuples = vec![];
    let mut placed: Vec<Placed> = vec![];
    let mut frames = vec![Frame {
        open: "",
        indent: 0,
        inner: 0,
        align: None,
        statement: (0, 0),
        header: false,
        case: false,
        tuple: Tuple::default(),
    }];
    let mut before: Option<(Tok, Role)> = None; // the last token of the code, in the lines above

    for n in 0..lines.len() {
        let indent = indentation(lines, n, &mut frames, &placed, before, tab);
        let line = place(lines, n, &mut frames, &mut tuples, indent, before, tab)?;
        before = line.last.or(before);
        placed.push(line);
    }
    if frames.iter().any(|f| matches!(f.open, "(" | "[" | "{")) {
        return None;
    }

    Some((placed, tuples))
}

fn move_to(line: &mut Placed, tok: usize, column: usize) {
    let moved = column as isize - line.toks[tok].1 as isize;
    for (_, at) in &mut line.toks[tok..] {
        *at = (*at as isize + moved) as usize;
    }
}

/// Puts in one column the comments that end lines that are together.
fn align_comments(lines: &mut [Placed]) {
    let mut n = 0;
    while n < lines.len() {
        let mut column = 0;
        let mut count = 0;
        for line in &lines[n..] {
            let last = line.toks.len() - 1;
            let (tok, _) = line.toks[last];
            if last == 0 || tok.kind != Kind::Comment || line.toks[0].1 != lines[n].toks[0].1 {
                break;
            }
            // where it was, so a comment that is far away on purpose stays there
            let moved = line.toks[0].1 as isize - line.old_indent as isize;
            let (before, at) = line.toks[last - 1];
            column = column.max((tok.col as isize + moved).max(0) as usize);
            column = column.max(at + width(before.text) + 1);
            count += 1;
        }
        for line in &mut lines[n..n + count] {
            move_to(line, line.toks.len() - 1, column);
        }
        n += count.max(1);
    }
}

fn is_value(t: &Tok) -> bool {
    match t.kind {
        Kind::Word => !KEYWORDS.contains(&t.text),
        Kind::Text | Kind::Note => true,
        _ => matches!(t.text, ")" | "]" | "}" | ".*" | "++" | "--" | ">" | "|" | "*"),
    }
}

/// Where the line `n` starts.
fn indentation(
    lines: &[(usize, Line)],
    n: usize,
    frames: &mut [Frame],
    placed: &[Placed],
    before: Option<(Tok, Role)>,
    tab: usize,
) -> usize {
    let own = lines[n].1[0];
    let above = placed.last();

    // the comment of the line above goes on here
    if own.kind == Kind::Comment {
        if let Some((last, at)) = above.and_then(|l| l.toks.last()) {
            let trailing = above.is_some_and(|l| l.toks.len() > 1) || own.col != 0 && *at != 0;
            if last.kind == Kind::Comment && last.col == own.col && lines[n].0 == 0 && trailing {
                return *at;
            }
        }
    }

    // a comment goes where the code after it goes
    let next = lines[n..].iter().flat_map(|(_, l)| l).find(|t| t.kind != Kind::Comment);
    let first = next.map_or("", |t| t.text);
    let comment = own.kind == Kind::Comment;
    if first == "||" && !comment && frames.last().unwrap().open == "|" {
        return frames[frames.len() - 2].indent; // two tuples end here
    }
    let frame = frames.last_mut().unwrap();
    let value = before.is_some_and(|(_, role)| role == Role::Value);
    let after = lines[n].1.get(1).map_or("", |t| t.text);
    let closes = matches!(first, "}" | ")" | "]")
        || first == "|" && frame.open == "|" && (value || ends_tuple(after));
    if closes && !comment {
        let inside = frame.align.is_some() && first != "}";
        return if inside { follow(own.col, frame, above, tab) } else { frame.indent };
    }

    let block = matches!(frame.open, "{" | "");
    let last = before.map_or("", |(t, _)| t.text);
    let starts = |frame: &mut Frame, at: usize| {
        if !comment {
            frame.statement = (own.col, at);
        }
        at
    };
    if !block {
        // a list: each item in its line, or below the first one
        let item = matches!(last, "," | "(" | "[" | "|" | "<" | ";") || comment;
        return match frame.align {
            None if item => starts(frame, frame.inner),
            Some((old, new)) if old == own.col => new,
            _ => follow(own.col, frame, above, tab),
        };
    }

    if matches!(first, "case" | "default") {
        frame.case = !comment || frame.case;
        return starts(frame, frame.inner);
    }
    let body = frame.inner + if frame.case { tab } else { 0 };
    let base = match frame.align {
        Some((old, new)) if old == own.col => new,
        _ => body,
    };
    if closes || matches!(last, "" | ";" | "{") || last == ":" && frame.case && !frame.header {
        return starts(frame, base);
    }
    if last == ":" {
        return frame.statement.1 + tab; // `if x :` with its body below
    }

    let joins = BINARY.contains(&first)
        || matches!(first, "," | "->" | "::" | "+" | "-" | "*" | "&" | "<" | ">" | ":")
        || first == "|" && lines[n].1.get(1).is_some_and(|t| t.gap > 0)
        || matches!(first, "where" | "as")
        || first == "." && next.is_some_and(|t| glued_after(lines, n, t));
    let unfinished = before.is_some_and(|(_, role)| role != Role::Value);
    if unfinished || joins && last != "}" {
        follow(own.col, frame, above, tab)
    } else if first == "{" && own.col >= frame.statement.0 {
        frame.statement.1 + own.col - frame.statement.0
    } else {
        starts(frame, base)
    }
}

/// After a `|`, says that it isn't the start of a tuple, even with a `,` before it.
fn ends_tuple(after: &str) -> bool {
    matches!(after, ";" | ")" | ">" | "=" | "{" | "}")
}

/// `.name` goes on with the line above, and `.(value)` starts something.
fn glued_after(lines: &[(usize, Line)], n: usize, dot: &Tok) -> bool {
    let line = lines[n..].iter().find(|(_, l)| l.iter().any(|t| std::ptr::eq(t, dot)));
    line.and_then(|(_, l)| l.get(1)).is_some_and(|t| t.kind == Kind::Word)
}

/// A line that goes on with a statement keeps its distance to it. If it was below something of the
/// line above, it stays below it.
fn follow(col: usize, frame: &Frame, above: Option<&Placed>, tab: usize) -> usize {
    let below = above.and_then(|l| l.toks.iter().find(|(t, _)| t.col == col));
    let (old, new) = frame.statement;
    match below {
        _ if col == old => new,
        _ if col < old => new + tab,
        Some((_, at)) => *at,
        None => new + col - old,
    }
}

/// Puts the tokens of a line in their columns, opening and closing what is in them.
fn place<'a>(
    lines: &[(usize, Line<'a>)],
    n: usize,
    frames: &mut Vec<Frame>,
    tuples: &mut Vec<Tuple>,
    indent: usize,
    before: Option<(Tok<'a>, Role)>,
    tab: usize,
) -> Option<Placed<'a>> {
    let line = &lines[n].1;
    let mut toks: Vec<(Tok, usize)> = vec![];
    let mut at = indent;
    let mut role = before.map_or(Role::Other, |(_, role)| role);
    let mut last = None;
    // in the line below, for what ends this one
    let below = lines.get(n + 1).map(|(_, l)| l[0]);
    let mut angles = 0;
    // a table: one long name in it is no reason to lose the other columns
    let aligned = |i: &usize| line[*i].gap > 1 && in_column(lines, n, line[*i].col);
    let table = (1..line.len()).filter(aligned).count() > 1;
    // blocks of Norn can leave their body without indentation
    let norn = ["@define", "@redef", "@if", "@elseif", "@else", "@for", "@match"];
    let norn = line.iter().any(|t| norn.contains(&t.text));

    for (i, &tok) in line.iter().enumerate() {
        let prev = i.checked_sub(1).map(|i| line[i]);
        let next = line.get(i + 1).copied();
        let text = tok.text;
        let same = tok.gap.min(1);
        let value = role == Role::Value;
        let top = frames.last_mut()?.open;
        let was = prev.map_or("", |t| t.text);
        let after = next.filter(|t| t.kind != Kind::Comment).or(below).map_or("", |t| t.text);

        // what it opens or closes
        let mut opens = None;
        let mut closes = false;
        match text {
            "(" => opens = Some("("),
            "[" => opens = Some("["),
            "{" => opens = Some("{"),
            ")" | "]" | "}" => {
                // a `|` or a `<` that wasn't what it seemed
                while matches!(frames.last()?.open, "|" | "<") {
                    frames.pop();
                }
                let pair = matches!((frames.last()?.open, text), ("(", ")") | ("[", "]") | ("{", "}"));
                if !pair {
                    return None;
                }
                closes = true;
            }
            "|" if top == "|" && (value || ends_tuple(after)) => closes = true,
            "|" if !value || i == 0 && next.is_none_or(|t| t.gap == 0) => opens = Some("|"),
            "||" if top == "|" => {
                let mut tuple = frames.pop()?.tuple;
                if !tuple.notes.is_empty() {
                    tuple.starts.push((n, i));
                    tuples.push(tuple);
                }
                closes = frames.last()?.open == "|";
            }
            "<" if was == "fn" => opens = Some("<"),
            ">" if top == "<" => closes = true,
            _ => {}
        }

        // the space before it, and what it means for the next one
        let glued = |yes: bool| if yes { 0 } else { 1 };
        let normal = match role {
            Role::Open | Role::Prefix => 0,
            Role::Same => same,
            _ => 1,
        };
        let binary = value && opens.is_none() && !closes;
        let (gap, now) = match text {
            _ if tok.kind == Kind::Comment => (1, Role::Other),
            "}" => (if matches!(was, "{" | "::") { 0 } else { 1 }, Role::Value),
            "," => (0, Role::Other),
            ";" => (0, Role::Other),
            _ if closes => (0, Role::Value),
            "{" => (normal, Role::Other),
            "(" if tok.kind == Kind::Sign => {
                let gap = match prev {
                    Some(t) if matches!(t.text, "fn" | "constexpr") => 0,
                    Some(t) if matches!(t.text, "sizeof" | "reg" | "reg_ok") || t.text.starts_with('@') => same,
                    Some(t) if t.kind == Kind::Word => glued(value),
                    Some(t) if matches!(t.text, ")" | "]" | "}") => same,
                    Some(t) if t.text == ">" && value => 0,
                    _ => normal,
                };
                (gap, Role::Open)
            }
            "[" => {
                let gap = if was.starts_with('@') || matches!(was, "}" | "reg" | "reg_ok") { same } else if value { 0 } else { normal };
                (gap, Role::Open)
            }
            "<" if opens.is_some() => (0, Role::Open),
            "|" if opens.is_some() => (if i > 0 && value { 1 } else { normal }, Role::Open),
            "." => {
                let starts = matches!(after, "(" | "[");
                (if !value { normal } else if starts { same } else { 0 }, Role::Prefix)
            }
            ".*" => (if value { 0 } else { normal }, Role::Value),
            ".." | "..=" => {
                (if value { 0 } else if was == "{" { same } else { normal }, Role::Prefix)
            }
            // `T :: name` in a concept, `value::name()` in the rest
            "::" => {
                let spaced = next.is_some_and(|t| t.gap > 0);
                let gap = if value { same } else if was == "{" { 0 } else { normal };
                (gap, if spaced { Role::Same } else { Role::Prefix })
            }
            "&&" if !value => (normal, Role::Prefix),
            "++" | "--" => (if value { 0 } else { normal }, if value { Role::Value } else { Role::Prefix }),
            "->" => (same, Role::Same),
            ":" => {
                let frame = frames.last_mut()?;
                let header = std::mem::take(&mut frame.header);
                let label = line.iter().take(i).any(|t| matches!(t.text, "case" | "default"));
                (if header { 1 } else if label || top == "<" { 0 } else { same }, Role::Other)
            }
            "*" if binary => {
                let spaces = (same, next.map_or(1, |t| t.gap.min(1)));
                let number = |t: Option<Tok>| t.is_some_and(|t| t.text.starts_with(|c: char| c.is_ascii_digit()));
                let ends = matches!(after, ")" | "," | ";" | "]" | "|" | "||" | ">" | "=" | "*" | "{" | "}" | "[" | ":")
                    || next.is_some_and(|t| t.kind == Kind::Note)
                    || top == "|";
                if ends {
                    (same * (after != "*" && was != "*") as usize * (top != "|") as usize, Role::Value)
                } else if spaces == (1, 1) || number(prev) || number(next) || matches!(was, ")" | "]") {
                    (1, Role::Other)
                } else if spaces == (0, 1) {
                    (0, Role::Value)
                } else {
                    (same, Role::Same)
                }
            }
            "<" | ">" if binary => {
                // `name<T>(...)` or `a<b`
                let pair = text == "<" && line[i..].iter().any(|t| t.text == ">");
                let tight = same == 0 && next.is_some_and(|t| t.gap == 0);
                if tight && (pair || angles > 0) {
                    angles = if pair { angles + 1 } else { angles - 1 };
                    (0, Role::Same)
                } else {
                    (1, Role::Other)
                }
            }
            "-" | "+" | "&" | "|" if binary => {
                if was == "}" { (same, Role::Same) } else { (1, Role::Other) }
            }
            // `- 1` and `-1` aren't the same for the compiler
            "-" => (normal, if next.is_some_and(|t| t.gap > 0) { Role::Same } else { Role::Prefix }),
            "!" | "&" => (if value { same } else { normal }, Role::Prefix),
            "$" | "#" | "~" => (same, Role::Same),
            _ if BINARY.contains(&text) => (normal, Role::Other),
            _ if tok.kind == Kind::Sign => (same, Role::Same),
            _ => {
                let gap = if was == "]" && i > 1 && line[i - 2].text == "[" {
                    same // `[]int`
                } else {
                    normal
                };
                // `\` at the end of a line: the text goes on in the next one
                (gap, if is_value(&tok) && text != "\\" { Role::Value } else { Role::Other })
            }
        };

        // two signs that become one, or a name that Norn would read as another one
        let sign = |t: Tok| t.kind == Kind::Sign && !matches!(t.text, "(" | ")" | "[" | "]" | "{" | "}" | "," | ";" | "|");
        let joined = tok.gap > 0 && prev.is_some_and(|p| sign(p) && sign(tok));
        let mut gap = if joined && gap == 0 { 1 } else { gap };
        if tok.gap > 1 && tok.kind != Kind::Comment && i > 0 && (table || aligned(&i)) {
            gap = tok.gap;
        }
        // `{   return x; }` below its header
        if i == 1 && was == "{" && tok.gap + 1 == tab {
            gap = tok.gap;
        }
        if i > 0 {
            at += gap;
        }

        // the keywords and the brackets
        let frame = frames.last_mut()?;
        if closes {
            let mut tuple = frames.pop()?.tuple;
            if !tuple.notes.is_empty() {
                tuple.starts.push((n, i));
                tuples.push(tuple);
            }
        } else if frame.open == "|" {
            if i > 0 && (was == "," || was == "|" && role == Role::Open) {
                frame.tuple.starts.push((n, i));
            }
            if tok.kind == Kind::Note {
                frame.tuple.notes.push((n, i));
            }
        }
        let frame = frames.last_mut()?;
        match text {
            "if" | "while" | "for" | "else" | "repeat" => frame.header = true,
            "case" | "default" | "{" => frame.header = false,
            _ => {}
        }
        if let Some(open) = opens {
            let rest = next.filter(|t| t.kind != Kind::Comment);
            let deeper = below.is_some_and(|t| t.col > line[0].col);
            let flat = norn && open == "{" && !deeper;
            // the body of a header that has more than one line isn't below the last one
            let block = i > 0 && open == "{" && matches!(frame.open, "" | "{") && !deeper;
            let indent = if block { frame.statement.1 } else { indent };
            frames.push(Frame {
                open,
                indent,
                inner: indent + if flat { 0 } else { tab },
                // the space after it isn't known yet: see below
                align: rest.map(|t| (t.col, usize::MAX)),
                statement: (line[0].col, indent),
                header: false,
                case: false,
                tuple: Tuple::default(),
            });
        }
        // what comes right after an opening is what the next lines can be below of
        for frame in frames.iter_mut() {
            if let Some((old, new)) = &mut frame.align {
                if *new == usize::MAX && *old == tok.col {
                    *new = at;
                }
            }
        }

        toks.push((tok, at));
        // the Lua of a `constexpr` can have more than one line
        at = match text.rsplit_once('\n') {
            Some((_, last)) => width(last),
            None => at + width(text),
        };
        role = now;
        if tok.kind != Kind::Comment {
            last = Some((tok, now));
        }
    }

    Some(Placed { toks, old_indent: line[0].col, last })
}

/// Is there something in this column in the line above or below? Then who wrote it aligned them.
fn in_column(lines: &[(usize, Line)], n: usize, col: usize) -> bool {
    let near = [n.checked_sub(1), Some(n + 1)];
    near.into_iter()
        .flatten()
        .filter_map(|n| lines.get(n))
        .any(|(_, l)| l.iter().skip(1).any(|t| t.col == col && t.gap > 0 && t.kind != Kind::Comment))
}

/// What changes in the lines, from `first` to `last`: from which line to which one (without it),
/// and the text that takes their place.
pub fn changes(old: &str, new: &str, first: usize, last: usize) -> Vec<(usize, usize, String)> {
    let size = |line: &str| line.chars().filter(|c| !c.is_whitespace()).count();
    let old: Vec<&str> = old.split_inclusive('\n').collect();
    let mut new = new.split_inclusive('\n').peekable();
    let mut out = vec![];
    let mut to = 0;

    // both have the same characters but for the spaces, so a piece ends where they are even
    while to < old.len() {
        let from = to;
        let mut text = String::new();
        let (mut a, mut b) = (0, 0);
        while to < old.len() && (a == 0 || a != b) {
            if a <= b {
                a += size(old[to]);
                to += 1;
            } else {
                let Some(line) = new.next() else { break };
                b += size(line);
                text.push_str(line);
            }
        }
        while a != b {
            let Some(line) = new.next() else { break };
            b += size(line);
            text.push_str(line);
        }
        if old[from..to].concat() != text && first < to && from <= last {
            out.push((from, to, text));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(from: &str, to: &str) {
        assert_eq!(format(from, 4).as_deref(), Some(to));
        assert_eq!(format(to, 4).as_deref(), Some(to), "formatting twice");
    }

    #[test]
    fn spaces_and_indentation() {
        check(
            "int  f=fn( int x,byte* p ){\nif x>3{return x*2- 1;}\n  else:g( -1,!x,&p );\n\n\n\n     x\n}",
            "int f = fn(int x, byte* p) {\n    if x > 3 { return x * 2 - 1; }\n    else : g(-1, !x, &p);\n\n    x\n}\n",
        );
        check(
            "switch x{\ncase 1,2 :\"a\"\ndefault:\nf(p->0.*,a[ 1 ],0..3);\n}",
            "switch x {\n    case 1, 2: \"a\"\n    default:\n        f(p->0.*, a[1], 0..3);\n}\n",
        );
    }

    #[test]
    fn concepts() {
        check(
            "concept  Any = T where  _;\nconcept Solid=Shape+Named;\nconcept Send=T;\nextend Shape+Named for Box{ int area = fn(self){ 1 } }\n\
             T f = fn<T:Shape+Named,U : Any>(T a,U* b) { a }\nT g=fn<T>(T:Shape+Any a, T* b,T c) { let p:=::part<T>; T.make(@sizeof(T)) }\n",
            "concept Any = T where _;\nconcept Solid = Shape + Named;\nconcept Send = T;\nextend Shape + Named for Box { int area = fn(self) { 1 } }\n\
             T f = fn<T: Shape + Named, U: Any>(T a, U* b) { a }\nT g = fn<T>(T: Shape + Any a, T* b, T c) { let p := ::part<T>; T.make(@sizeof(T)) }\n",
        );
    }

    #[test]
    fn columns_stay_aligned() {
        check(
            "using P=|\nint `a`,\n  string `b`\n|;\nf();-- one\nlonger(); -- two\n",
            "using P = |\n    int    `a`,\n    string `b`\n|;\nf();      -- one\nlonger(); -- two\n",
        );
        check("let a := f(b,\n           c);\n", "let a := f(b,\n           c);\n");
    }

    #[test]
    fn a_member_with_a_note_has_its_line() {
        check(
            "using P = |int `a`, |int, bool| `b` , string|; -- why\nusing Q = |int, bool|;\n",
            "using P = |\n    int         `a`,\n    |int, bool| `b`,\n    string\n|; -- why\nusing Q = |int, bool|;\n",
        );
        let old = "a;\nusing P=|int `a`,\nint `b`|;\nb;\n";
        let new = format(old, 4).unwrap();
        let first = "using P = |\n    int `a`,\n".to_string();
        let second = "    int `b`\n|;\n".to_string();
        assert_eq!(changes(old, &new, 0, 9), [(1, 2, first), (2, 3, second)]);
    }

    #[test]
    fn what_is_not_code_stays() {
        check(
            "constexpr(runa: os==Linux  and x){ f(\"a  ,b\"); }\n",
            "constexpr(runa: os==Linux  and x) { f(\"a  ,b\"); }\n",
        );
        assert_eq!(format("f( {)}", 4), None);
        assert_eq!(format("int f = fn() {", 4), None);
        assert_eq!(format("using P = |int `a, int `b`|;", 4), None);
        assert_eq!(format("f( \"a);", 4), None);
        assert_eq!(format("f( \"a\\\");", 4), None);
        check("f( \"\\\\\",\"\\\"\" );", "f(\"\\\\\", \"\\\"\");\n");
    }
}
