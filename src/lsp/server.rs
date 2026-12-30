//! The side of the editor: JSON-RPC by stdin and stdout.

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, BufRead, Read, Write},
    panic::{self, AssertUnwindSafe},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{
    check::MARK,
    docs, format,
    index::{self, Decl, Index, Meaning, Programs, View, is_name, split_params, start},
};
use crate::{commands::version::CARLA_VERSION, compiler::modules::Kind};

/// The numbers of the colors are the places in these lists (`semanticTokens`).
const COLORS: [&str; 7] = ["keyword", "type", "function", "method", "parameter", "variable", "namespace"];
const MARKS: [&str; 3] = ["declaration", "constant", "defaultLibrary"];

/// How long the text has to stay still before a check.
const STILL: Duration = Duration::from_millis(200);
/// A check that takes longer than this is stuck.
const PATIENCE: Duration = Duration::from_secs(15);

/// The answer of a request that can't be done, with the reason.
const REFUSED: &str = "$refused";

fn refuse(why: String) -> Option<Value> {
    Some(json!({REFUSED: why}))
}

enum Event {
    Message(Value),
    Checked(Checked),
    End,
}

/// What came of checking some files.
struct Checked {
    /// The files that the user changed, with the program that each one is part of.
    owners: Vec<(String, String)>,
    /// Entry and result.
    results: Vec<(String, Value)>,
}

#[derive(Default)]
struct Server {
    /// What the editor has open.
    texts: HashMap<String, String>,
    programs: Programs,
    /// Errors of each program, by file.
    errors: HashMap<String, HashMap<String, Vec<Value>>>,
    published: HashSet<String>,
    changed: HashSet<String>,
    due: Option<Instant>,
    checking: bool,
    asked_to_stop: bool,
}

pub fn run() {
    let (send, receive) = mpsc::channel();
    let input = send.clone();
    thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        while let Some(message) = read_message(&mut stdin) {
            if input.send(Event::Message(message)).is_err() {
                return;
            }
        }
        _ = input.send(Event::End);
    });

    let mut server = Server::default();
    loop {
        let wait = match server.due {
            Some(due) if !server.checking => due.saturating_duration_since(Instant::now()),
            _ => Duration::from_secs(3600),
        };
        match receive.recv_timeout(wait) {
            Ok(Event::Message(message)) => {
                if message["method"] == "exit" {
                    std::process::exit(!server.asked_to_stop as i32);
                }
                server.message(&message);
            }
            Ok(Event::Checked(checked)) => server.checked(checked),
            Ok(Event::End) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !server.checking && server.due.is_some_and(|due| due <= Instant::now()) {
            server.check(send.clone());
        }
    }
}

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    let mut length = 0;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok()?;
            }
        }
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body).ok()?;
    Some(serde_json::from_slice(&body).unwrap_or_default())
}

fn send(message: Value) {
    let body = message.to_string();
    let mut out = io::stdout().lock();
    _ = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len());
    _ = out.flush();
}

// -------------------------------------------------------------------------------------- places

fn path_of(uri: &str) -> Option<String> {
    let raw = uri.strip_prefix("file://")?.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < raw.len() {
        let hex = raw.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) if raw[i] == b'%' => {
                out.push(byte);
                i += 3;
            }
            _ => {
                out.push(raw[i]);
                i += 1;
            }
        }
    }
    let path = String::from_utf8(out).ok()?;
    // `/C:/folder`
    let drive = path.as_bytes().get(2) == Some(&b':');
    Some(if drive { path[1..].replace('/', "\\") } else { path })
}

fn uri_of(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut out = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for b in path.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A byte of the text as a line and UTF-16 units, both from 0.
fn position(text: &str, at: usize) -> Value {
    let before = &text[..at];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let character = before[line_start..].encode_utf16().count();
    json!({"line": before.matches('\n').count(), "character": character})
}

fn range(text: &str, from: usize, to: usize) -> Value {
    json!({"start": position(text, from), "end": position(text, to)})
}

fn offset(text: &str, at: &Value) -> usize {
    let line = at["line"].as_u64().unwrap_or(0) as usize;
    let mut left = at["character"].as_u64().unwrap_or(0) as usize;
    let line_start = match line {
        0 => 0,
        n => text.match_indices('\n').nth(n - 1).map_or(text.len(), |(i, _)| i + 1),
    };
    for (i, c) in text[line_start..].char_indices() {
        if left == 0 || c == '\n' {
            return line_start + i;
        }
        left = left.saturating_sub(c.len_utf16());
    }
    text.len()
}

/// The folder of the project that has the file, and the file where its program starts.
fn project(path: &str) -> Option<(PathBuf, String)> {
    let root = Path::new(path).ancestors().skip(1).find(|p| p.join("target.eva").is_file())?;
    let eva = fs::read_to_string(root.join("target.eva")).ok()?;
    let main = eva.lines().find_map(|l| l.trim().strip_prefix("main:"))?;
    let main = root.join(main.trim().trim_matches('"'));
    main.is_file().then(|| (root.to_path_buf(), main.display().to_string()))
}

fn libraries() -> Option<PathBuf> {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?;
    Some(Path::new(&home).join(".carla").join("libs"))
}

// --------------------------------------------------------------------------------------- checks

fn check(entry: &str, root: &str, texts: &HashMap<String, String>) -> Option<Value> {
    let input = json!({"entry": entry, "root": root, "texts": texts}).to_string();
    let mut child = Command::new(env::current_exe().ok()?)
        .arg("--lsp-check")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut stdin = child.stdin.take()?;
    let mut stdout = child.stdout.take()?;
    thread::spawn(move || stdin.write_all(input.as_bytes()));
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut out = vec![];
        _ = stdout.read_to_end(&mut out);
        _ = send.send(String::from_utf8_lossy(&out).into_owned());
    });

    let out = receive.recv_timeout(PATIENCE);
    _ = child.kill();
    _ = child.wait();
    let out = out.ok()?;
    serde_json::from_str(out.rsplit_once(MARK)?.1.trim()).ok()
}

impl Server {
    fn touch(&mut self, path: String) {
        self.changed.insert(path);
        self.due = Some(Instant::now() + STILL);
    }

    fn check(&mut self, done: Sender<Event>) {
        self.due = None;
        self.checking = true;
        let changed: Vec<String> = self.changed.drain().collect();
        let texts = self.texts.clone();
        let known: HashMap<String, Vec<String>> =
            self.programs.all.iter().map(|(k, i)| (k.clone(), i.files.clone())).collect();

        thread::spawn(move || {
            let mut owners = vec![];
            let mut results: Vec<(String, Value)> = vec![];
            for path in changed {
                // a library, or a file without a project, is part of the program that imports it
                let user = || {
                    let mut programs = known.iter().filter(|(k, f)| **k != path && f.contains(&path));
                    let entry = programs.next()?.0.clone();
                    let root = project(&entry).map_or(PathBuf::new(), |(root, _)| root);
                    Some((root, entry))
                };
                let found = project(&path).or_else(user);
                let root = found.as_ref().map_or(String::new(), |(r, _)| r.display().to_string());

                if let Some((_, main)) = found {
                    if !results.iter().any(|(entry, _)| *entry == main) {
                        if let Some(result) = check(&main, &root, &texts) {
                            results.push((main.clone(), result));
                        }
                    }
                    // a main that can't be read doesn't say which files it has
                    let covers = |v: &Value| {
                        index::strings(&v["files"]).contains(&path)
                            || v["errors"].as_array().into_iter().flatten().any(|e| e["file"] == *path)
                            || v["parsed"] == false && known.get(&main).is_some_and(|f| f.contains(&path))
                    };
                    if results.iter().any(|(entry, v)| *entry == main && covers(v)) {
                        owners.push((path, main));
                        continue;
                    }
                }
                if let Some(result) = check(&path, &root, &texts) {
                    results.push((path.clone(), result));
                }
                owners.push((path.clone(), path));
            }
            _ = done.send(Event::Checked(Checked { owners, results }));
        });
    }

    fn text(&self, path: &str) -> Option<String> {
        self.texts.get(path).cloned().or_else(|| fs::read_to_string(path).ok())
    }

    fn checked(&mut self, checked: Checked) {
        self.checking = false;
        for (path, owner) in &checked.owners {
            if path != owner {
                self.programs.all.remove(path);
                self.errors.remove(path);
            }
        }
        for (entry, result) in checked.results {
            let mut by_file: HashMap<String, Vec<Value>> = HashMap::new();
            for error in result["errors"].as_array().into_iter().flatten() {
                let (file, diagnostic) = self.diagnostic(error, &entry);
                let all = by_file.entry(file).or_default();
                if !all.contains(&diagnostic) {
                    all.push(diagnostic);
                }
            }
            self.errors.insert(entry.clone(), by_file);

            // without the declarations, the ones of before are better
            if result["parsed"] == true || !self.programs.all.contains_key(&entry) {
                self.programs.all.insert(entry, Index::read(&result));
            }
        }
        self.publish();
    }

    fn publish(&mut self) {
        let mut all: HashMap<&String, Vec<&Value>> = HashMap::new();
        for (file, errors) in self.errors.values().flatten() {
            let list = all.entry(file).or_default();
            for e in errors {
                if !list.contains(&e) {
                    list.push(e);
                }
            }
        }
        for file in self.published.iter().filter(|f| !all.contains_key(f)) {
            publish(file, json!([]));
        }
        for (file, errors) in &all {
            publish(file, json!(errors));
        }
        self.published = all.keys().map(|f| f.to_string()).collect();
    }

    /// The file where an error is shown, and the error as the editor wants it.
    fn diagnostic(&self, error: &Value, entry: &str) -> (String, Value) {
        let severity = error["severity"].as_u64().unwrap_or(1);
        let file = error["file"].as_str().unwrap_or(entry).to_string();
        let message = error["message"].as_str().unwrap_or_default();
        let line = error["line"].as_u64().unwrap_or(1).max(1) as usize;
        let column = error["column"].as_u64().unwrap_or(1).max(1) as usize;

        // nobody looks for an error in the libraries: it goes to the program that has it
        if file != entry && libraries().is_some_and(|l| Path::new(&file).starts_with(l)) {
            let text = self.text(entry).unwrap_or_default();
            let end = text.find('\n').unwrap_or(text.len());
            let message = format!("{message}\n\n(in {file}:{line}:{column})");
            let range = range(&text, 0, end);
            return (entry.into(), json!({"range": range, "severity": severity, "source": "carla", "message": message}));
        }

        let text = self.text(&file).unwrap_or_default();
        let at = offset(&text, &json!({"line": line - 1, "character": 0}));
        let rest = &text[at..];
        let from = at + rest.char_indices().nth(column - 1).map_or(rest.len(), |(i, _)| i);
        let line_end = at + rest.find('\n').unwrap_or(rest.len());
        let from = from.min(line_end);

        let toks = crate::compiler::modules::scan(&text);
        let here = || toks.iter().filter(|t| start(t) >= from && t.end <= line_end);
        // a name between `` that is in the line says exactly where it is: the last one is what is
        // wrong ("namespace `io` has no `printl`")
        let quoted: Vec<&str> = message.split('`').skip(1).step_by(2).collect();
        let named = quoted
            .into_iter()
            .rev()
            .find_map(|name| here().find(|t| t.text == name && is_name(t)));
        let (from, to) = match named {
            Some(t) => (start(t), t.end),
            None => (from, here().last().map_or(line_end, |t| t.end)),
        };
        let range = range(&text, from, to);
        (file, json!({"range": range, "severity": severity, "source": "carla", "message": message}))
    }
}

fn publish(file: &str, diagnostics: Value) {
    send(json!({
        "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
        "params": {"uri": uri_of(file), "diagnostics": diagnostics},
    }));
}

// ------------------------------------------------------------------------------------- requests

impl Server {
    fn message(&mut self, message: &Value) {
        let params = &message["params"];
        let path = params["textDocument"]["uri"].as_str().and_then(path_of);
        let method = message["method"].as_str().unwrap_or_default();

        let Some(id) = message.get("id").filter(|_| !method.is_empty()) else {
            let Some(path) = path else { return };
            match method {
                "textDocument/didOpen" => {
                    let text = params["textDocument"]["text"].as_str().unwrap_or_default();
                    self.texts.insert(path.clone(), text.into());
                    self.touch(path);
                }
                "textDocument/didChange" => {
                    let last = params["contentChanges"].as_array().and_then(|c| c.last());
                    if let Some(text) = last.and_then(|c| c["text"].as_str()) {
                        self.texts.insert(path.clone(), text.into());
                        self.touch(path);
                    }
                }
                "textDocument/didSave" => self.touch(path),
                "textDocument/didClose" => {
                    self.texts.remove(&path);
                    self.errors.remove(&path);
                    self.publish();
                }
                _ => {}
            }
            return;
        };

        let answer = match method {
            "initialize" => Some(json!({
                "serverInfo": {"name": "carla", "version": CARLA_VERSION},
                "capabilities": {
                    "textDocumentSync": {"openClose": true, "change": 1, "save": true},
                    "completionProvider": {"triggerCharacters": [".", ":", "@", "\"", "/"]},
                    "signatureHelpProvider": {"triggerCharacters": ["(", ","]},
                    "hoverProvider": true,
                    "definitionProvider": true,
                    "referencesProvider": true,
                    "documentHighlightProvider": true,
                    "renameProvider": {"prepareProvider": true},
                    "semanticTokensProvider": {
                        "legend": {"tokenTypes": COLORS, "tokenModifiers": MARKS}, "full": true, "range": true,
                    },
                    "documentSymbolProvider": true,
                    "inlayHintProvider": true,
                    "documentFormattingProvider": true,
                    "documentRangeFormattingProvider": true,
                },
            })),
            "shutdown" => {
                self.asked_to_stop = true;
                Some(Value::Null)
            }
            // a mistake here is worth one answer, not the whole server
            _ => path.and_then(|path| {
                let request = AssertUnwindSafe(|| self.request(method, &path, params));
                panic::catch_unwind(request).unwrap_or_default()
            }),
        };

        if let Some(why) = answer.as_ref().and_then(|a| a[REFUSED].as_str()) {
            send(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32803, "message": why}}));
            return;
        }
        let known = method.starts_with("textDocument/") || matches!(method, "initialize" | "shutdown");
        send(match answer {
            Some(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            None if known => json!({"jsonrpc": "2.0", "id": id, "result": null}),
            None => json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": format!("`{method}` isn't supported")},
            }),
        });
    }

    fn request(&self, method: &str, path: &str, params: &Value) -> Option<Value> {
        let text = self.text(path)?;
        if matches!(method, "textDocument/formatting" | "textDocument/rangeFormatting") {
            return Some(formatted(&text, params));
        }
        let empty = Index::default();
        let index = self.programs.of(path).unwrap_or(&empty);
        let view = View::new(index, path, &text);
        let at = offset(&text, &params["position"]);

        match method {
            "textDocument/completion" => Some(complete(&view, at)),
            "textDocument/hover" => self.hover(&view, at),
            "textDocument/definition" => self.definition(&view, at),
            "textDocument/references" => self.references(&view, at),
            "textDocument/documentHighlight" => self.highlight(&view, at),
            "textDocument/prepareRename" => self.can_rename(&view, at),
            "textDocument/rename" => self.rename(&view, at, params["newName"].as_str().unwrap_or_default()),
            "textDocument/semanticTokens/full" => Some(colors(&view, 0, text.len())),
            "textDocument/semanticTokens/range" => {
                let of = |side: &str| offset(&text, &params["range"][side]);
                Some(colors(&view, of("start"), of("end")))
            }
            "textDocument/signatureHelp" => self.signature(&view, at),
            "textDocument/documentSymbol" => Some(symbols(&view)),
            "textDocument/inlayHint" => Some(hints(&view, &params["range"])),
            _ => None,
        }
    }

    fn location(&self, view: &View, d: &Decl) -> Option<Value> {
        let text = self.text(&d.file)?;
        let there = View::new(view.index, &d.file, &text);
        // a name that a macro makes isn't in the text: then the line of it
        let line = offset(&text, &json!({"line": d.line - 1, "character": 0}));
        let (from, to) = there.locate(d).unwrap_or((line, line));
        Some(json!({"uri": uri_of(&d.file), "range": range(&text, from, to)}))
    }

    fn definition(&self, view: &View, at: usize) -> Option<Value> {
        let i = view.token_at(at)?;
        let t = &view.toks[i];
        let imported = |name: &str| {
            let file = crate::compiler::modules::resolve(view.path, name).ok()?;
            let start = json!({"line": 0, "character": 0});
            Path::new(&file)
                .is_file()
                .then(|| json!({"uri": uri_of(&file), "range": {"start": start, "end": start}}))
        };
        if t.kind == Kind::Str {
            let import = i >= 2 && view.toks[i - 2].text == "@import";
            return import.then(|| imported(t.text.trim_matches('"'))).flatten();
        }
        let Meaning::Decls(all) = view.chosen(i)? else { return None };
        let mut places: Vec<Value> = vec![];
        for place in all.iter().filter_map(|d| self.location(view, d)) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        (!places.is_empty()).then(|| json!(places))
    }

    /// Where a declaration is used, by file, and the places with its name that nobody knows what they are.
    fn uses(&self, view: &View, wanted: &[Decl], only_here: bool) -> (Vec<(String, Value)>, Vec<(String, Value)>) {
        let same = |a: &Decl, b: &Decl| {
            a.file == b.file && a.line == b.line && a.column == b.column && a.owner == b.owner
        };
        let library = libraries().unwrap_or_default();
        let (mut found, mut unknown) = (vec![], vec![]);
        let mut files = view.index.files.clone();
        files.sort();
        for file in files {
            let here = file == view.path;
            if !here && (only_here || wanted[0].local || Path::new(&file).starts_with(&library)) {
                continue;
            }
            // the text of the view can be newer than the one of the disk
            let text = if here { Some(view.text.to_string()) } else { self.text(&file) };
            let Some(text) = text else { continue };
            let there = View::new(view.index, &file, &text);
            for i in there.places_of(&wanted[0].name).to_vec() {
                let t = &there.toks[i];
                let place = || (file.clone(), range(&text, start(t), t.end));
                match there.meaning(i) {
                    Some(Meaning::Decls(all)) => {
                        if all.iter().any(|d| wanted.iter().any(|w| same(d, w))) {
                            found.push(place());
                        }
                    }
                    None if is_name(t) && !there.is_keyword(i) => {
                        // a member can't be a variable
                        if !wanted[0].local || there.before_member(i).is_none() {
                            unknown.push(place());
                        }
                    }
                    _ => {}
                }
            }
        }
        (found, unknown)
    }

    fn references(&self, view: &View, at: usize) -> Option<Value> {
        let Meaning::Decls(wanted) = view.meaning(view.token_at(at)?)? else { return None };
        let (found, _) = self.uses(view, &wanted, false);
        Some(json!(found.iter().map(|(file, range)| json!({"uri": uri_of(file), "range": range})).collect::<Vec<_>>()))
    }

    fn highlight(&self, view: &View, at: usize) -> Option<Value> {
        let Meaning::Decls(wanted) = view.meaning(view.token_at(at)?)? else { return None };
        let (found, _) = self.uses(view, &wanted, true);
        Some(json!(found.iter().map(|(_, range)| json!({"range": range})).collect::<Vec<_>>()))
    }

    /// The name under the cursor, if it is of this project.
    fn renamed(&self, view: &View, at: usize) -> Result<(usize, Vec<Decl>), String> {
        let named = view.token_at(at).filter(|i| is_name(&view.toks[*i]) && !view.is_keyword(*i));
        let i = named.ok_or("There is no name here.")?;
        let name = view.toks[i].text;
        let Some(Meaning::Decls(all)) = view.meaning(i) else {
            return Err(format!("`{name}` can't be renamed: it isn't known where it was declared."));
        };
        let library = libraries().unwrap_or_default();
        if all.iter().any(|d| Path::new(&d.file).starts_with(&library)) {
            return Err(format!("`{name}` is of the standard library."));
        }
        // what a macro makes has no name in the text
        let written = |d: &Decl| {
            self.text(&d.file).is_some_and(|text| View::new(view.index, &d.file, &text).locate(d).is_some())
        };
        if !all.iter().all(written) {
            return Err(format!("`{name}` was made by a macro."));
        }
        Ok((i, all))
    }

    fn can_rename(&self, view: &View, at: usize) -> Option<Value> {
        match self.renamed(view, at) {
            Ok((i, _)) => {
                let t = &view.toks[i];
                Some(json!({"range": range(view.text, start(t), t.end), "placeholder": t.text}))
            }
            Err(why) => refuse(why),
        }
    }

    /// All the places or none: with one that isn't understood, the program could change its meaning.
    fn rename(&self, view: &View, at: usize, new: &str) -> Option<Value> {
        let (i, mut wanted) = match self.renamed(view, at) {
            Ok(found) => found,
            Err(why) => return refuse(why),
        };
        let old = view.toks[i].text;
        let letter = |c: char| c.is_ascii_alphabetic() || c == '_';
        if !new.starts_with(letter) || !new.chars().all(|c| letter(c) || c.is_ascii_digit()) {
            return refuse(format!("`{new}` isn't a name."));
        }
        if index::RESERVED.contains(&new) || view.index.types.iter().any(|t| t == new) {
            return refuse(format!("`{new}` is a word of the language."));
        }
        if new == old {
            return Some(json!({"changes": {}}));
        }

        // the overloads of a function are one name
        let first = wanted[0].clone();
        if first.is("Function") {
            let of = |d: &&Decl| d.is("Function") && d.owner == first.owner && d.space == first.space;
            wanted = view.index.named(old).filter(of).cloned().collect();
        }

        let (found, unknown) = self.uses(view, &wanted, false);
        if let Some((file, place)) = unknown.first() {
            let line = place["start"]["line"].as_u64().unwrap_or(0) + 1;
            return refuse(format!(
                "{} of the places with `{old}` can't be understood, and nothing was changed. The first is {file}:{line}.",
                unknown.len()
            ));
        }
        for (file, _) in &found {
            let text = if file == view.path { view.text.to_string() } else { self.text(file).unwrap_or_default() };
            let there = View::new(view.index, file, &text);
            let taken = there.places_of(new).iter().find(|i| {
                let at = start(&there.toks[**i]);
                if there.is_keyword(**i) {
                    return false;
                }
                // a local is only in the way where it's seen
                !first.local && there.before_member(**i).is_none()
                    || there.spans().iter().any(|(from, to, d)| {
                        d.name == old && *from <= at && at <= *to && wanted.contains(d)
                    })
                    // a name that is declared before, and whose uses would now be of the other
                    || there.spans().iter().any(|(from, to, d)| {
                        d.name == new && wanted.iter().any(|w| there.locate(w).is_some_and(|(p, _)| *from <= p && p <= *to))
                    })
            });
            let taken = taken.map(|i| start(&there.toks[*i]));
            if let Some(at) = taken {
                let line = text[..at].matches('\n').count() + 1;
                return refuse(format!("`{new}` is already in use in {file}:{line}."));
            }
        }
        if view.index.named(new).any(|d| !d.local && d.owner == first.owner && (first.owner.is_some() || view.sees(d))) {
            return refuse(format!("there is already a `{new}`."));
        }

        let mut changes: HashMap<String, Vec<Value>> = HashMap::new();
        for (file, range) in found {
            changes.entry(uri_of(&file)).or_default().push(json!({"range": range, "newText": new}));
        }
        Some(json!({"changes": changes}))
    }

    fn about(&self, d: &Decl) -> String {
        if d.local {
            return String::new();
        }
        let text = self.text(&d.file).unwrap_or_default();
        index::comment_above(&text, d.line)
    }

    fn hover(&self, view: &View, at: usize) -> Option<Value> {
        let i = view.token_at(at)?;
        let t = &view.toks[i];
        let (code, about) = if let Some((_, usage, about)) = docs::BUILTINS.iter().find(|b| b.0 == t.text) {
            (usage.to_string(), about.to_string())
        } else {
            match view.chosen(i)? {
                Meaning::Value(ty) => (format!("{ty} {}", t.text), String::new()),
                Meaning::Type(ty) => (ty, "A type of the language.".into()),
                Meaning::Space(path) => (format!("namespace {}", path.join(".")), String::new()),
                Meaning::Decls(all) => {
                    let mut shown: Vec<String> = all.iter().take(8).map(Decl::shown).collect();
                    if all.len() > 8 {
                        shown.push(format!("-- and {} more", all.len() - 8));
                    }
                    (shown.join("\n"), self.about(&all[0]))
                }
            }
        };
        let value = format!("```carla\n{code}\n```\n\n{about}");
        Some(json!({
            "contents": {"kind": "markdown", "value": value.trim()},
            "range": range(view.text, start(t), t.end),
        }))
    }

    fn signature(&self, view: &View, at: usize) -> Option<Value> {
        let (callee, argument) = view.call(at)?;
        let name = view.toks[callee].text;
        if let Some((_, usage, about)) = docs::BUILTINS.iter().find(|b| b.0 == name) {
            let all = usage.lines().map(|l| json!({"label": l, "documentation": about}));
            return Some(json!({"signatures": all.collect::<Vec<_>>(), "activeSignature": 0}));
        }

        let Meaning::Decls(all) = view.meaning(callee)? else { return None };
        if !all[0].is("Function") {
            return None;
        }
        let method = view.before_member(callee).is_some();
        let mut best = None;
        let mut signatures = vec![];
        for (n, d) in all.iter().enumerate() {
            let params: Vec<&str> = split_params(&d.params);
            // `value.f(...)`: the `self` is the value
            let hidden = (method && d.method) as usize;
            let list: Vec<Value> = params.iter().skip(hidden).map(|p| json!({"label": p})).collect();
            let more = params.last().is_some_and(|p| p.starts_with("[]"));
            if best.is_none() && (argument < list.len() || more) {
                best = Some(n);
            }
            let active = if more { argument.min(list.len().saturating_sub(1)) } else { argument };
            signatures.push(json!({
                "label": d.shown(), "parameters": list, "activeParameter": active,
                "documentation": self.about(d),
            }));
        }
        let best = best.unwrap_or(0);
        let active = signatures[best]["activeParameter"].clone();
        Some(json!({"signatures": signatures, "activeSignature": best, "activeParameter": active}))
    }
}

/// What each name is, for the editor to give it a color: five numbers for each one, that start from the one before.
fn colors(view: &View, first: usize, last: usize) -> Value {
    let color = |name: &str| COLORS.iter().position(|c| *c == name).unwrap_or(0);
    let mark = |name: &str| 1 << MARKS.iter().position(|m| *m == name).unwrap_or(0);
    let library = libraries().unwrap_or_default();

    let mut out: Vec<usize> = vec![];
    let (mut line, mut line_start) = (0, 0);
    let (mut old_line, mut old_character) = (0, 0);
    for (i, t) in view.toks.iter().enumerate() {
        let from = start(t);
        while let Some(n) = view.text[line_start..from].find('\n') {
            (line, line_start) = (line + 1, line_start + n + 1);
        }
        if from < first || from >= last || !is_name(t) || t.text == "self" || t.text.starts_with('@') {
            continue;
        }
        let (kind, marks) = if view.is_keyword(i) {
            if matches!(t.text, "true" | "false" | "nil") {
                continue; // they have a color of their own
            }
            (color("keyword"), 0)
        } else {
            match view.meaning(i) {
                Some(Meaning::Type(_)) => (color("type"), mark("defaultLibrary")),
                Some(Meaning::Space(_)) => (color("namespace"), 0),
                Some(Meaning::Decls(all)) => {
                    let d = &all[0];
                    let kind = match d.what.as_str() {
                        "Function" if d.method => "method",
                        "Function" => "function",
                        "Type" => "type",
                        "Module" => "namespace",
                        "Parameter" => "parameter",
                        _ => "variable",
                    };
                    let here = d.file == view.path && view.locate(d) == Some((from, t.end));
                    let mut marks = if here { mark("declaration") } else { 0 };
                    if d.is("Constant") {
                        marks |= mark("constant");
                    }
                    if Path::new(&d.file).starts_with(&library) {
                        marks |= mark("defaultLibrary");
                    }
                    (color(kind), marks)
                }
                _ => continue,
            }
        };
        let units = |text: &str| text.encode_utf16().count();
        let character = units(&view.text[line_start..from]);
        // `panic!` has its mark in the same color
        let length = units(t.text) + (kind == 0 && view.text[t.end..].starts_with('!')) as usize;
        let before = if line == old_line { old_character } else { 0 };
        out.extend([line - old_line, character - before, length, kind, marks]);
        (old_line, old_character) = (line, character);
    }
    json!({"data": out})
}

// The numbers are of the protocol (`CompletionItemKind`)
fn item(d: &Decl) -> Value {
    let kind = match d.what.as_str() {
        "Function" if d.owner.is_some() => 2,
        "Function" => 3,
        "Type" => 22,
        "Module" => 9,
        "Constant" => 21,
        _ => 6,
    };
    json!({"label": d.name, "kind": kind, "detail": d.shown()})
}

fn complete(view: &View, at: usize) -> Value {
    let count = view.toks.iter().take_while(|t| start(t) < at).count();
    let current = count.checked_sub(1);

    // in a text: only the path of an `@import`
    if let Some(i) = current.filter(|i| view.toks[*i].kind == Kind::Str && at < view.toks[*i].end) {
        let import = i >= 2 && view.toks[i - 2].text == "@import";
        let typed = view.text[start(&view.toks[i])..at].trim_start_matches('"');
        return if import { imports(view.path, typed) } else { json!([]) };
    }
    // in a comment
    let last_end = current.map_or(0, |i| view.toks[i].end);
    if last_end < at {
        let line = view.text[last_end..at].rsplit('\n').next().unwrap_or_default();
        if line.contains("--") {
            return json!([]);
        }
    }

    let typing = current.filter(|i| view.toks[*i].end >= at && is_name(&view.toks[*i]));
    let next = typing.unwrap_or(count);
    let mut items: Vec<Value> = vec![];

    if let Some(before) = view.before_member(next) {
        if let Some(base) = view.value_ending(before) {
            items.extend(view.members(&base).into_iter().map(item));
            if view.type_of(base).is_some_and(|ty| ty.ends_with('*')) {
                items.push(json!({"label": "*", "kind": 24, "detail": "what the pointer points to"}));
            }
        }
        return unique(items);
    }
    if typing.is_some_and(|i| view.toks[i].text.starts_with('@')) {
        let all = docs::BUILTINS.iter().map(|(name, usage, about)| {
            json!({"label": name, "kind": 3, "detail": usage, "documentation": about,
                   "filterText": name, "textEdit": {
                       "range": range(view.text, start(&view.toks[next]), at), "newText": name}})
        });
        return json!(all.collect::<Vec<_>>());
    }

    items.extend(view.locals(at).into_iter().map(item));
    let private = |d: &&Decl| !d.name.starts_with('_');
    items.extend(view.index.decls.iter().filter(|d| view.sees(d)).filter(private).map(item));
    items.extend(view.index.types.iter().map(|t| json!({"label": t, "kind": 22})));
    // `where` only goes in a `concept` or in a `case`, and there nothing else does
    if view.takes_where(next) {
        return json!([{"label": "where", "kind": 14}]);
    }
    let keywords = docs::KEYWORDS.iter().filter(|k| **k != "where");
    items.extend(keywords.map(|k| json!({"label": k, "kind": 14})));
    unique(items)
}

/// Each name once, with how many overloads it has.
fn unique(items: Vec<Value>) -> Value {
    let mut out: Vec<(Value, HashSet<String>)> = vec![];
    let mut places: HashMap<String, usize> = HashMap::new();
    for item in items {
        let label = item["label"].as_str().unwrap_or_default().to_string();
        let detail = item["detail"].as_str().unwrap_or_default().to_string();
        match places.get(&label) {
            Some(i) if out[*i].0["kind"] == item["kind"] => {
                out[*i].1.insert(detail);
            }
            Some(_) => {}
            None => {
                places.insert(label, out.len());
                out.push((item, HashSet::from([detail])));
            }
        }
    }
    let shown = out.into_iter().map(|(mut item, details)| {
        if details.len() > 1 {
            let detail = item["detail"].as_str().unwrap_or_default();
            item["detail"] = json!(format!("{detail} (+{} overloads)", details.len() - 1));
        }
        item
    });
    json!(shown.collect::<Vec<_>>())
}

/// The files that can be imported, after what was `typed` of the path.
fn imports(path: &str, typed: &str) -> Value {
    let (folder, _) = typed.rsplit_once('/').unwrap_or_default();
    let base = if typed.starts_with('.') {
        Path::new(path).parent().map(Path::to_path_buf)
    } else {
        libraries()
    };
    let Some(entries) = base.and_then(|b| fs::read_dir(b.join(folder)).ok()) else {
        return json!([]);
    };
    let mut items = vec![];
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() && !name.starts_with('.') {
            items.push(json!({"label": name, "kind": 19}));
        } else if let Some(name) = name.strip_suffix(".crl").filter(|_| entry.path() != Path::new(path)) {
            // a library goes without the extension, and a file with it
            let name = if typed.starts_with('.') { format!("{name}.crl") } else { name.to_string() };
            items.push(json!({"label": name, "kind": 17}));
        }
    }
    json!(items)
}

/// The edits that format the text, or none while something in it is open.
fn formatted(text: &str, params: &Value) -> Value {
    let tab = params["options"]["tabSize"].as_u64().filter(|t| (1..=16).contains(t)).unwrap_or(4);
    let Some(new) = format::format(text, tab as usize) else { return json!([]) };
    let first = params["range"]["start"]["line"].as_u64().unwrap_or(0) as usize;
    let last = params["range"]["end"]["line"].as_u64().map_or(usize::MAX, |l| l as usize);
    let edits = format::changes(text, &new, first, last).into_iter().map(|(from, to, new)| {
        // the end of a text without a line break at the end isn't the start of another line
        let end = position(text, text.len());
        let line = |line| match end["line"].as_u64() {
            Some(last) if line > last as usize => end.clone(),
            _ => json!({"line": line, "character": 0}),
        };
        json!({"range": {"start": line(from), "end": line(to)}, "newText": new})
    });
    json!(edits.collect::<Vec<_>>())
}

// The numbers are of the protocol (`SymbolKind`)
fn symbols(view: &View) -> Value {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for d in view.index.decls.iter().filter(|d| !d.local && d.file == view.path) {
        let Some((from, to)) = view.locate(d) else { continue };
        if !seen.insert((from, d.owner.clone())) {
            continue;
        }
        let kind = match d.what.as_str() {
            "Function" if d.owner.is_some() => 6,
            "Function" => 12,
            "Type" => 23,
            "Module" => 2,
            _ => 14,
        };
        let owner = d.owner.as_ref().map(|o| format!("{o}.")).unwrap_or_default();
        let selection = range(view.text, from, to);
        out.push((from, json!({
            "name": format!("{owner}{}", d.name), "detail": d.shown(), "kind": kind,
            "range": selection, "selectionRange": selection,
        })));
    }
    out.sort_by_key(|(from, _)| *from);
    json!(out.into_iter().map(|(_, s)| s).collect::<Vec<_>>())
}

/// The type of each variable that doesn't say it.
fn hints(view: &View, shown: &Value) -> Value {
    let (first, last) = (offset(view.text, &shown["start"]), offset(view.text, &shown["end"]));
    let mut out = vec![];
    for d in view.index.decls.iter().filter(|d| d.is("Variable") && d.file == view.path) {
        let (Some((from, to)), Some(ty)) = (view.locate(d), &d.ty) else { continue };
        let before = view.toks.iter().rev().find(|t| t.end <= from).map_or("", |t| t.text);
        if first <= from && to <= last && matches!(before, "let" | "var" | ",") {
            out.push(json!({"position": position(view.text, to), "label": format!(": {ty}"), "kind": 1}));
        }
    }
    json!(out)
}
