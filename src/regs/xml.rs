//! As much XML as the files of the manufacturers have: elements, attributes and text.

#[derive(Debug, Default)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub text: String,
}

impl Element {
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn first(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    /// `<name>text</name>` inside of it.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.first(name).map(|c| c.text.trim()).filter(|t| !t.is_empty())
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

fn plain(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let end = rest.find(';').filter(|e| *e < 12);
        let known = end.and_then(|end| match &rest[1..end] {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            code => match code.strip_prefix("#x") {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => code.strip_prefix('#')?.parse().ok(),
            }
            .and_then(char::from_u32),
        });
        match (known, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn tag(text: &str) -> Result<Element, String> {
    let bad = || format!("a tag that isn't right: `<{}>`", text.chars().take(60).collect::<String>());
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let mut element = Element { name: text[..end].to_string(), ..Default::default() };
    let mut rest = text[end..].trim_start();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('=').ok_or_else(bad)?;
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\'')).ok_or_else(bad)?;
        let close = after[1..].find(quote).ok_or_else(bad)? + 1;
        element.attributes.push((name.trim().to_string(), plain(&after[1..close])));
        rest = after[close + 1..].trim_start();
    }
    Ok(element)
}

/// The end of a tag: a `>` can be inside of the quotes of an attribute.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    text.char_indices().find_map(|(i, c)| {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
        None
    })
}

pub fn parse(text: &str) -> Result<Element, String> {
    let mut open = vec![Element::default()];
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        if let Some(last) = open.last_mut() {
            last.text += &plain(&rest[..at]);
        }
        rest = &rest[at..];
        let special = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>"), ("<!", ">")];
        if let Some((start, end)) = special.iter().find(|(start, _)| rest.starts_with(start)) {
            let close = rest.find(end).ok_or_else(|| format!("a `{start}` that doesn't end"))?;
            if *start == "<![CDATA[" {
                if let Some(last) = open.last_mut() {
                    last.text += &rest[start.len()..close];
                }
            }
            rest = &rest[close + end.len()..];
            continue;
        }
        let close = tag_end(rest).ok_or("a tag that doesn't end")?;
        let inside = &rest[1..close];
        rest = &rest[close + 1..];

        if let Some(name) = inside.strip_prefix('/') {
            let done = open.pop().unwrap_or_default();
            if done.name != name.trim() || open.is_empty() {
                return Err(format!("`</{}>` closes a `<{}>`", name.trim(), done.name));
            }
            open.last_mut().unwrap().children.push(done);
        } else if let Some(inside) = inside.strip_suffix('/') {
            let alone = tag(inside.trim_end())?;
            open.last_mut().unwrap().children.push(alone);
        } else {
            open.push(tag(inside)?);
        }
    }
    let mut root = open.pop().unwrap_or_default();
    if !open.is_empty() {
        return Err(format!("the `<{}>` doesn't end", root.name));
    }
    match root.children.len() {
        1 => Ok(root.children.remove(0)),
        n => Err(format!("it has {n} elements at the top, not one")),
    }
}
