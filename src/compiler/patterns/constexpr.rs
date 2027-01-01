use crate::{cbinds, compiler::{
    iterator::ContextIterator,
    nesting::Context::{Block, Common},
    node::Node,
    scanner::{PBB, Token, TokenKind::RunaString},
    symbols::Symbols,
}};


/// Is the condition true for this target? Runa compares (`os == Linux`), and here is what joins the comparisons: `and`,
/// `or`, `not ( )` and the parentheses, as in Lua.
fn chosen(text: &str) -> Result<bool, String> {
    let words = words(text)?;
    let mut at = 0;
    let value = any(&words, &mut at)?;
    match words.get(at) {
        None => Ok(value),
        Some(word) => Err(format!("`constexpr({text})`: there is a `{word}` out of place")),
    }
}

/// The comparisons, each one whole, and what is between them.
fn words(text: &str) -> Result<Vec<String>, String> {
    let (mut out, mut atom, mut deep) = (Vec::new(), String::new(), 0usize);
    let mut rest = text;
    let end = |atom: &mut String, out: &mut Vec<String>| {
        if !atom.trim().is_empty() { out.push(atom.trim().to_string()); }
        atom.clear();
    };
    while let Some(c) = rest.chars().next() {
        if c == '"' || c == '\'' {
            let size = rest[1..].find(c).ok_or_else(|| format!("`constexpr({text})`: a text doesn't end"))? + 2;
            atom += &rest[..size];
            rest = &rest[size..];
            continue;
        }
        if c.is_alphanumeric() || c == '_' {
            let size = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            let word = &rest[..size];
            rest = &rest[size..];
            // `not x == 1` is of Runa, and `not (...)` of here
            if deep == 0 && (word == "and" || word == "or" || word == "not" && rest.trim_start().starts_with('(')) {
                end(&mut atom, &mut out);
                out.push(word.into());
            } else {
                atom += word;
            }
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            // of a function, as `found("x")`
            '(' if deep > 0 || !atom.trim().is_empty() => { deep += 1; atom.push(c); }
            ')' if deep > 0 => { deep -= 1; atom.push(c); }
            '(' | ')' => { end(&mut atom, &mut out); out.push(c.into()); }
            _ => atom.push(c),
        }
    }
    end(&mut atom, &mut out);
    Ok(out)
}

fn any(words: &[String], at: &mut usize) -> Result<bool, String> {
    let mut value = all(words, at)?;
    while words.get(*at).is_some_and(|w| w == "or") {
        *at += 1;
        value |= all(words, at)?;
    }
    Ok(value)
}

fn all(words: &[String], at: &mut usize) -> Result<bool, String> {
    let mut value = one(words, at)?;
    while words.get(*at).is_some_and(|w| w == "and") {
        *at += 1;
        value &= one(words, at)?;
    }
    Ok(value)
}

fn one(words: &[String], at: &mut usize) -> Result<bool, String> {
    let word = words.get(*at).ok_or("a `constexpr` ends where a comparison should be")?;
    *at += 1;
    match word.as_str() {
        "not" => one(words, at).map(|v| !v),
        "(" => {
            let value = any(words, at)?;
            if words.get(*at).is_none_or(|w| w != ")") {
                return Err("a `)` is missing in a `constexpr`".into());
            }
            *at += 1;
            Ok(value)
        }
        "and" | "or" | ")" => Err(format!("a `constexpr` has a `{word}` where a comparison should be")),
        comparison => Ok(cbinds::Runa::constexpr(comparison)),
    }
}

#[allow(unused_variables)]
fn run(_: &mut Symbols, iterator: &mut ContextIterator<'_>) -> Result<bool, String> {
    match iterator.next() {
        Some(Common(Token {
            kind: RunaString(runa_expr), ..
        })) => chosen(runa_expr),
        _ => Err("Expected a Runa Code String into the constexpr keyword context block".into())
    }
}

pub fn work(
    _: &Token,
    syms: &mut Symbols,
    iterator: &mut ContextIterator<'_>,
) -> Result<Node, String> {
    let Some(Block(PBB::Paren, ctx)) = iterator.next() else {
        return Err(
            "After a constexpr you need to use a parenthesis context block with your constexpr"
                .into(),
        );
    };

    let mut it = ContextIterator::new(ctx.as_slice(), 0);
    match run(syms, &mut it) {
        Err(err) => return Err(err),
        Ok(false) => iterator.consume(),
        _ => {}
    }

    return Ok(Node::Nop);
}
