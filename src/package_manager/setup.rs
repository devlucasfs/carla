//! After a package is installed, the project uses it: its library in `target.eva`, and its `.crl` in the main file.
//! What can't be changed by itself is said, and who installs it does it by hand.
use std::{
    fs,
    path::{Component, Path},
};

use colorize::AnsiColor;

use crate::utils::eva_text::{Document, Step, Value, replace_file};

pub struct Package<'a> {
    pub name: &'a str,
    /// `shared` or `static`, when it has something to link.
    pub kind: Option<&'static str>,
    pub header: bool,
    /// In `~/.carla`, and not in `./libs`.
    pub global: bool,
}

impl Package<'_> {
    /// As the linker takes it: `-lfoo` is `libfoo.so`.
    fn lib(&self) -> Option<String> {
        Some(format!("{}:{}", self.kind?, self.name.strip_prefix("lib").unwrap_or(self.name)))
    }
}

const FILE: &str = "target.eva";
const SECTION: &str = "target";

fn is_board(target: &str) -> bool {
    target.starts_with("avr") || target.starts_with("xtensa")
}

/// True when something changed.
fn add_lib(eva: &mut Document, lib: &str) -> Result<bool, String> {
    let own = |text: &str| text.split(',').any(|l| l.trim() == lib);
    match eva.get(SECTION, "libs") {
        // the one of all the artifacts
        Some(Value::String(all)) if own(&all) => return Ok(false),
        Some(Value::String(all)) => {
            let all = all.trim().trim_end_matches(',');
            eva.set(SECTION, "libs", &if all.is_empty() { lib.into() } else { format!("{all},{lib}") }.into())?;
            return Ok(true);
        }
        Some(_) => return Err("its `libs` isn't a text".into()),
        None => {}
    }

    let artifacts = match eva.get(SECTION, "artifacts") {
        Some(Value::List(all)) => all,
        None => Vec::new(),
        Some(_) => return Err("its `artifacts` isn't a list".into()),
    };
    let target = |one: &Value| one.as_str().or_else(|| one.get("target").and_then(Value::as_str)).unwrap_or("auto").to_string();
    // `libs` of `@target` takes the place of the ones of each artifact, and a board has no libraries
    if !artifacts.iter().any(|one| one.get("libs").is_some() || is_board(&target(one))) {
        eva.set(SECTION, "libs", &lib.into())?;
        return Ok(true);
    }
    let mut changed = false;
    for (i, one) in artifacts.iter().enumerate() {
        if is_board(&target(one)) {
            continue;
        }
        let list: Value = vec![lib].into();
        match one {
            Value::String(name) => eva.set_in(SECTION, "artifacts", &[Step::Item(i)], &Value::Map(vec![("target".into(), name.as_str().into()), ("libs".into(), list)]))?,
            Value::Map(_) => match one.get("libs") {
                None => eva.insert(SECTION, "artifacts", &[Step::Item(i)], "libs", &list)?,
                Some(Value::List(all)) if all.iter().any(|l| l.as_str() == Some(lib)) => continue,
                Some(_) => eva.push(SECTION, "artifacts", &[Step::Item(i), Step::Name("libs")], &lib.into())?,
            },
            _ => return Err(format!("its artifact {} isn't a text or a map", i + 1)),
        }
        changed = true;
    }
    Ok(changed)
}

/// The path from the file to `libs`, as `@import` takes it: it starts with `./`.
fn import_of(package: &Package, main: &str) -> Result<String, String> {
    if package.global {
        return Ok(format!("{}.h", package.name));
    }
    let mut deep = 0usize;
    for part in Path::new(main).parent().into_iter().flat_map(Path::components) {
        match part {
            Component::Normal(_) => deep += 1,
            Component::CurDir => {}
            _ => return Err(format!("{main} isn't inside of the project")),
        }
    }
    Ok(format!("./{}libs/{}.h.crl", "../".repeat(deep), package.name))
}

/// Does this text import it, in any way?
fn imports(text: &str, file: &str) -> bool {
    text.lines().map(str::trim_start).filter(|l| !l.starts_with("--")).any(|line| {
        line.split("@import(").skip(1).any(|rest| {
            let name = rest.trim_start().trim_start_matches('"').split('"').next().unwrap_or("");
            name.rsplit('/').next() == Some(file) || name.rsplit('/').next() == file.strip_suffix(".crl")
        })
    })
}

fn is_used(folder: &Path, file: &str, deep: usize) -> bool {
    fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || deep > 16 || (deep == 0 && ["target", "libs", "local-packages"].contains(&name.as_str())) {
            return false;
        }
        let path = entry.path();
        if path.is_dir() { is_used(&path, file, deep + 1) } else { name.ends_with(".crl") && fs::read_to_string(&path).is_ok_and(|t| imports(&t, file)) }
    })
}

/// After the last import of the top, or before the first line of code.
fn add_import(text: &str, import: &str) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let (mut at, mut after, mut seen) = (None, None, 0);
    for line in text.split_inclusive('\n') {
        let code = line.trim();
        let is_import = code.starts_with("..@import(") || (code.contains(":= @import(") && code.contains("const "));
        if is_import {
            after = Some(seen + line.len());
        } else if !code.is_empty() && !code.starts_with("--") {
            at = Some(seen);
            break;
        }
        seen += line.len();
    }
    let line = format!("..@import(\"{import}\");{end}");
    match (after, at) {
        (Some(after), _) => {
            let gap = if text[..after].ends_with('\n') { "" } else { end };
            [&text[..after], gap, &line, &text[after..]].concat()
        }
        (None, Some(at)) => [&text[..at], &line, end, &text[at..]].concat(),
        (None, None) => [text, if text.is_empty() || text.ends_with('\n') { "" } else { end }, &line].concat(),
    }
}

fn did(file: &str, what: &str) {
    println!("{} {file}: {}", "+".green().bold(), what.to_string().cyan());
}

/// Makes the project of this folder use the package.
pub fn run(project: &Path, package: &Package) {
    let path = project.join(FILE);
    if !path.is_file() {
        return;
    }
    let by_hand = |file: &str, what: &str, why: String| println!("{} {file} stays as it is, as {why}. Put this in it: {}", "!".yellow().bold(), what.to_string().cyan());

    let mut eva = match Document::open(&path) {
        Ok(eva) => eva,
        Err(e) => {
            let what = package.lib().map_or("the package".into(), |l| format!("libs: \"{l}\""));
            by_hand(FILE, &what, format!("it has a mistake ({e})"));
            return;
        }
    };
    if let Some(lib) = package.lib() {
        match add_lib(&mut eva, &lib).and_then(|changed| if changed { eva.save(&path).map(|_| true) } else { Ok(false) }) {
            Ok(true) => did(FILE, &lib),
            Ok(false) => {}
            Err(e) => by_hand(FILE, &format!("libs: \"{lib}\""), e),
        }
    }

    let file = format!("{}.h.crl", package.name);
    if !package.header || is_used(project, &file, 0) {
        return;
    }
    let main = eva.get(SECTION, "main").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "src/main.crl".into());
    let added = import_of(package, &main).and_then(|import| {
        let path = project.join(&main);
        let text = fs::read_to_string(&path).map_err(|e| format!("it can't be read ({e})"))?;
        replace_file(&path, &add_import(&text, &import)).map(|_| import)
    });
    match added {
        Ok(import) => did(&main, &format!("..@import(\"{import}\")")),
        Err(e) => by_hand(&main, &format!("..@import(\"./libs/{file}\");"), e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn libs(text: &str) -> String {
        let mut eva = Document::parse(text).unwrap();
        let changed = add_lib(&mut eva, "shared:b").unwrap();
        let first = eva.text().to_string();
        assert_eq!(changed, first != text);
        assert!(!add_lib(&mut eva, "shared:b").unwrap() && eva.text() == first, "twice: {first}");
        first
    }

    #[test]
    fn a_library_in_each_kind_of_project() {
        assert_eq!(libs("@target\nartifacts: [ \"auto\" ]\n"), "@target\nartifacts: [ \"auto\" ]\nlibs: \"shared:b\"\n");
        assert_eq!(libs("@target\nlibs: \"shared:a\" ' mine\n"), "@target\nlibs: \"shared:a,shared:b\" ' mine\n");
        assert_eq!(libs("@target\nlibs: \"\"\n"), "@target\nlibs: \"shared:b\"\n");
        assert_eq!(libs("@target\nlibs: \"shared:a, shared:b\"\n"), "@target\nlibs: \"shared:a, shared:b\"\n");
        assert_eq!(libs("@target\nartifacts: [ { target: \"auto\", libs: [ \"shared:a\" ] }, \"wasm64-web\" ]\n"),
            "@target\nartifacts: [ { target: \"auto\", libs: [ \"shared:a\", \"shared:b\" ] }, { target: \"wasm64-web\", libs: [ \"shared:b\" ] } ]\n");
        // the board doesn't get it, and would not compile with it
        assert_eq!(libs("@target\nartifacts: [ \"auto\", \"xtensa_lx6\" ]\n"), "@target\nartifacts: [ { target: \"auto\", libs: [ \"shared:b\" ] }, \"xtensa_lx6\" ]\n");
        assert_eq!(libs("@target\nartifacts: [ \"avr_atmega328p\" ]\n"), "@target\nartifacts: [ \"avr_atmega328p\" ]\n");
        assert!(add_lib(&mut Document::parse("@target\nlibs: env(\"LIBS\")\n").unwrap(), "shared:b").is_err());
    }

    #[test]
    fn where_an_import_goes() {
        let add = |text| add_import(text, "./libs/b.h.crl");
        let line = "..@import(\"./libs/b.h.crl\");\n";
        assert_eq!(add(""), line);
        assert_eq!(add("-- a program\n\n@_start\nint main = fn() { 0 }\n"), format!("-- a program\n\n{line}\n@_start\nint main = fn() {{ 0 }}\n"));
        assert_eq!(add("const io := @import(\"stdio\");\n..@import(\"text\"); -- c\n\nusing A = int;\n..@import(\"late\");\n"),
            format!("const io := @import(\"stdio\");\n..@import(\"text\"); -- c\n{line}\nusing A = int;\n..@import(\"late\");\n"));
        assert_eq!(add("..@import(\"a\");"), format!("..@import(\"a\");\n{line}"));
        assert_eq!(add("..@import(\"a\");\r\nx\r\n"), "..@import(\"a\");\r\n..@import(\"./libs/b.h.crl\");\r\nx\r\n");

        assert!(imports("const b := @import(\"./../libs/b.h.crl\");", "b.h.crl") && imports("..@import(\"b.h\");", "b.h.crl"));
        assert!(!imports("-- ..@import(\"b.h\");\n..@import(\"bb.h\"); let b := \"b.h\";", "b.h.crl"));
        let package = |global| Package { name: "b", kind: None, header: true, global };
        assert_eq!(import_of(&package(false), "src/a/main.crl").unwrap(), "./../../libs/b.h.crl");
        assert_eq!(import_of(&package(false), "./main.crl").unwrap(), "./libs/b.h.crl");
        assert_eq!(import_of(&package(true), "src/main.crl").unwrap(), "b.h");
        assert!(import_of(&package(false), "../main.crl").is_err());
    }
}
