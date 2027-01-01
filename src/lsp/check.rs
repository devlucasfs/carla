//! `carla --lsp-check`: compiles a program up to the IR, without calling Morgana, and writes what
//! it saw. In: `{"entry", "root", "texts": {path: text}}`. Out: one line of JSON after [`MARK`].

use std::{
    collections::HashMap,
    env, fs,
    io::Read,
    path::Path,
    rc::Rc,
};

use serde_json::{Value, json};

use crate::{
    cbinds::Runa,
    commands::build::{self, BUILD_EXTENSOR},
    compiler::{
        charsert,
        patterns::concept_fn,
        modules::{self, Files},
        probe::{self, Loc, What},
        scanner::{FORWARDS, file_path},
        symbols::Symbols,
    },
    utils::{eva::{Eva, EvaValue}, sys},
};

/// The compiler and the scripts of Runa can also print.
pub const MARK: &str = "@carla-lsp@";

pub fn worker_entry() -> bool {
    if env::args().nth(1).as_deref() != Some("--lsp-check") {
        return false;
    }

    let mut input = String::new();
    _ = std::io::stdin().read_to_string(&mut input);
    let input: Value = serde_json::from_str(&input).unwrap_or_default();
    let texts = input["texts"].as_object().into_iter().flatten();
    let texts: HashMap<String, String> =
        texts.map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())).collect();
    let entry = input["entry"].as_str().unwrap_or_default();
    let root = input["root"].as_str().unwrap_or_default();

    let out = check(entry, root, texts);
    println!("\n{MARK}{out}");
    // the destructors of the libraries have nothing to add
    std::process::exit(0);
}

fn check(entry: &str, root: &str, texts: HashMap<String, String>) -> Value {
    probe::start(texts);

    let files = probe::attempt(|| match Files::load(entry) {
        Ok(files) => files,
        Err(e) => {
            probe::fail(&e);
            unreachable!()
        }
    });

    let mut types = vec![];
    let parsed = files.as_ref().is_some_and(|files| {
        let files = Rc::new(files.clone());
        probe::attempt(|| {
            let mut syms = Symbols::new();
            target(root, &files, &mut syms);
            types = syms.type_names();
            let nodes = modules::parse(files, &mut syms);
            probe::attempt(|| concept_fn::program(nodes, &mut syms));
        })
        .is_some()
    });

    let seen = probe::finish();

    // `n0123..`, the namespace of a file, is shown with the name that someone gave to it
    let names: Vec<(String, String)> = seen
        .decls
        .iter()
        .filter(|d| d.what == What::Module)
        .filter_map(|d| Some((d.space.first()?.clone(), d.name.clone())))
        .collect();
    let nice = |s: &str| names.iter().fold(s.to_string(), |s, (from, to)| s.replace(from, to));

    // a statement can be parsed more than once: the last time is the one that counts
    let mut last = HashMap::new();
    for (i, d) in seen.decls.iter().enumerate() {
        last.insert((d.at, &d.name, &d.owner, d.space.len(), (d.what == What::Function).then_some(&d.params)), i);
    }
    let mut last: Vec<usize> = last.into_values().collect();
    last.sort_unstable();

    let decls: Vec<Value> = last
        .into_iter()
        .map(|i| &seen.decls[i])
        .filter(|d| !file_path(d.at.file).ends_with(FORWARDS))
        .map(|d| {
            json!({
                "what": format!("{:?}", d.what), "name": d.name, "file": path(d.at),
                "line": d.at.line, "column": d.at.column,
                "ty": d.ty.as_deref().map(nice), "params": nice(&d.params),
                "owner": d.owner.as_deref().map(nice), "method": d.method,
                "space": d.space, "also": d.also, "local": d.local, "our": d.our,
            })
        })
        .collect();

    let errors: Vec<Value> =
        seen
            .diags
            .iter()
            .map(|d| {
                let mut out = error(d.at, &nice(&d.message), entry, &seen.texts);
                out["severity"] = json!(if d.warning { 2 } else { 1 });
                out
            })
            .collect();

    json!({
        "parsed": parsed,
        "files": files.map(|f| f.paths().cloned().collect::<Vec<_>>()).unwrap_or_else(|| vec![entry.into()]),
        "errors": errors, "decls": decls, "types": types,
    })
}

fn path(at: Loc) -> &'static str {
    file_path(at.file).trim_end_matches(FORWARDS)
}

/// The first artifact of the target.eva when it's a microcontroller, and its chip: without it, all that `hal` has
/// would be an error in the editor.
fn microcontroller(root: &str) -> Option<(String, String)> {
    let eva = Eva::try_open(&Path::new(root).join("target.eva").to_string_lossy()).ok()?;
    let build::Build::Pattern(first) = build::build_patterns(&eva).ok()?.into_iter().next()?.target else {
        return None;
    };
    let board = match eva.get("target", "mcu") {
        EvaValue::String(board) => Some(board),
        _ => None,
    };
    let chip = build::chip_of(&first.arch, board.as_deref());
    (!chip.is_empty()).then_some((first.arch, chip))
}

/// Prepares the machine of `carla build` without `-t`: the microcontroller of the project, or this one.
fn target(root: &str, files: &Files, syms: &mut Symbols) {
    let (mut arch, mut os) = sys::get(&build::Build::Auto);
    let (mut extensor, mut chip) = (format!("{arch}-{os}"), String::new());
    if let Some((board, its)) = microcontroller(root) {
        (extensor, arch, os, chip) = (board.clone(), board, Default::default(), its);
    }
    BUILD_EXTENSOR.with(|t| *t.borrow_mut() = extensor.clone());

    let own = Path::new(root).join("core").join("constexpr.lua");
    if !root.is_empty() && own.is_file() {
        Runa::init(own.display());
    } else {
        // a file without a project: the definitions of `carla init`
        let temp = env::temp_dir().join(format!("carla-lsp-{}.lua", std::process::id()));
        _ = fs::write(&temp, include_str!("../../default/constexpr.lua"));
        Runa::init(temp.display());
        _ = fs::remove_file(&temp);
    }

    let wide = files.has_wide() && charsert::int_limit(&extensor) >= 2048;
    let os = if os.is_empty() { "none".to_string() } else { os.to_string() };
    Runa::starts(format!(
        "local arch, os, larch, chip, floats, wide, pretty, avx2, bmi2 = '{arch}', '{os}', '', '{chip}', {}, {}, {}, 0, 0",
        files.has_floats() as u8, wide as u8, files.has_pretty() as u8,
    ));

    syms.push_scope();
    charsert::append(syms);
}

fn error(at: Option<Loc>, message: &str, entry: &str, texts: &HashMap<String, String>) -> Value {
    // the scanner puts the place in the message: `[file:line:column] text`
    if let Some((place, text)) = message.strip_prefix('[').and_then(|m| m.split_once("] ")) {
        let mut parts = place.rsplitn(3, ':');
        let column = parts.next().and_then(|n| n.parse::<isize>().ok());
        let line = parts.next().and_then(|n| n.parse::<isize>().ok());
        if let (Some(column), Some(line), Some(file)) = (column, line, parts.next()) {
            return json!({"file": file, "line": line, "column": column, "message": text});
        }
    }

    let file: &str = at.map_or(entry, |a| path(a));
    let (mut line, mut column) = at.map_or((0, 0), |a| (a.line, a.column));
    let mut message = message.to_string();
    // the names of the symbols in the binary say nothing to who reads the code
    while let Some(start) = message.find(" (__carla_abi") {
        let end = message[start..].find(')').map_or(message.len(), |i| start + i + 1);
        message.replace_range(start..end, "");
    }

    let text = || texts.get(file).cloned().or_else(|| fs::read_to_string(file).ok());
    if at.is_some_and(|a| file_path(a.file).ends_with(FORWARDS)) {
        // the header of a function, that Norn repeats in a text of its own
        (line, column) = (1, 1);
        if let Some((_, name)) = message.rsplit_once("Unknown type: ") {
            let name = name.trim_end_matches(')').to_string();
            message = format!("unknown type `{name}`");
            let text = text().unwrap_or_default();
            if let Some(t) = modules::scan(&text).iter().find(|t| t.text == name) {
                (line, column) = place(&text, t.end - t.text.len());
            }
        }
    }
    if line == 0 {
        // Norn and the nesting of the blocks don't say where they stopped
        if let Some((at, why)) = text().as_deref().and_then(unbalanced) {
            (line, column) = at;
            message = why;
        }
    }
    json!({"file": file, "line": line.max(1), "column": column.max(1), "message": message})
}

/// The line and the column of a byte of the text.
fn place(text: &str, offset: usize) -> (isize, isize) {
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..offset].matches('\n').count() + 1;
    (line as isize, text[line_start..offset].chars().count() as isize + 1)
}

/// The first bracket without its pair.
fn unbalanced(text: &str) -> Option<((isize, isize), String)> {
    let place = |offset| place(text, offset);

    let mut open: Vec<(&str, usize)> = vec![];
    for t in modules::scan(text) {
        let start = t.end - t.text.len();
        let pair = match t.text {
            "(" | "[" | "{" => {
                open.push((t.text, start));
                continue;
            }
            ")" => "(",
            "]" => "[",
            "}" => "{",
            _ => continue,
        };
        match open.pop() {
            Some((o, _)) if o == pair => {}
            Some(_) if !open.iter().any(|(o, _)| *o == pair) => {
                return Some((place(start), format!("this `{}` closes nothing", t.text)));
            }
            Some((o, at)) => {
                return Some((place(at), format!("this `{o}` is closed by a `{}`", t.text)));
            }
            None => return Some((place(start), format!("this `{}` closes nothing", t.text))),
        }
    }
    let (o, at) = open.pop()?;
    Some((place(at), format!("this `{o}` is never closed")))
}
