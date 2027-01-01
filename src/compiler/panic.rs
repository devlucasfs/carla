//! `panic!` and `nopanic!`, in the text that goes to Morgana.
//!
//! A `panic!` calls `__carla_panic` (the library `panic`), which ends the program. A `nopanic!`
//! function never gets there: what panics under it returns zero, and so does it. Nothing of the
//! system is used for that, so it works in every target, inside of an interrupt too, and a program
//! without `nopanic!` pays nothing.
//!
//! The functions that can panic and that a `nopanic!` reaches are compiled twice. The second one
//! has one more parameter, the address of a flag: a `panic!` turns it on and returns, and who called
//! it looks at the flag and returns as well, after its `defer`s.
//!
//! The code generator leaves the two ways out between marks (see `region`), and `finish` chooses.

use std::collections::{HashMap, HashSet};

use crate::{
    compiler::abi,
    utils::{compiler_outputs::CompilerOutputs, uuid},
};

/// Something that `Codegen::after_panics` still has to turn into a region.
pub const PENDING: &str = ";?";
/// After a call: `;?call name`.
pub const CALLED: &str = ";?call ";
/// `;?panic text, place`
pub const RAISE: &str = ";?panic";
/// Before a call, in `nopanic!(f(x))`: `;catch ok`, the variable that says if it got to its end.
pub const CATCH: &str = ";catch ";
/// The first line of a `nopanic!` function.
pub const ROOT: &str = ";nopanic\n";

const HANDLER: &str = "__carla_panic";
/// `void on_panic = fn(c_strz text, c_strz place) { ... }`: the program's own, called first.
const HOOK: &str = "on_panic";
const FLAG: &str = "__panicked";
const TWIN: &str = "__nopanic";

pub fn handler() -> String {
    format!("unfold void {HANDLER}(ptr, ptr)\n")
}

/// `what` is what comes after `PENDING`, and `leave` is how to return from the function.
pub fn region(what: &str, leave: &str) -> String {
    match what.strip_prefix("panic ") {
        Some(args) => format!(";panic\n;hook {args}\ncall {HANDLER}({args})\n;caught\n{leave};end"),
        None => format!(";try {}\n{leave};end", what.trim_start_matches("call ")),
    }
}

struct Function<'a> {
    ret: &'a str,
    name: &'a str,
    params: &'a str,
    /// Without the `}`. The first line has the names of the parameters, if there are any.
    body: Vec<&'a str>,
}

impl<'a> Function<'a> {
    /// `ret name(params) {`
    fn open(line: &'a str) -> Option<Self> {
        let head = line.strip_suffix(") {")?;
        let at = head.rfind('(')?;
        let (ret, name) = head[..at].rsplit_once(' ')?;
        Some(Self { ret, name, params: &head[at + 1..], body: vec![] })
    }

    fn is_root(&self) -> bool {
        self.body.iter().take(2).any(|l| *l == ROOT.trim_end())
    }

    fn calls(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.body.iter().filter_map(|l| l.strip_prefix(";try "))
    }

    /// What it calls in a `nopanic!(...)`.
    fn guarded(&self) -> impl Iterator<Item = &'a str> + '_ {
        let after = self.body.iter().skip(1);
        self.body.iter().zip(after).filter(|(l, _)| l.starts_with(CATCH)).filter_map(|(_, l)| Some(callee(l)?.1))
    }
}

/// How many arguments, and whether it gives something: what is known of a call through an address.
fn shape(params: &str, gives: bool) -> (usize, bool) {
    let mut depth = 0;
    let commas = params.chars().filter(|c| {
        depth += (*c == '{') as i32 - (*c == '}') as i32;
        *c == ',' && depth == 0
    });
    let commas = commas.count();
    (if params.trim().is_empty() { 0 } else { commas + 1 }, gives)
}

fn callee(line: &str) -> Option<(usize, &str)> {
    let at = match line.find(" = call ") {
        Some(at) => at + 8,
        None if line.starts_with("call ") => 5,
        None => return None,
    };
    Some((at, &line[at..at + line[at..].find('(')?]))
}

pub fn finish(code: String) -> String {
    if !code.lines().any(|l| l.starts_with(';')) {
        return code;
    }

    let mut functions: Vec<Function> = vec![];
    let mut inside = false;
    for line in code.lines() {
        if inside {
            inside = line != "}";
            if inside {
                functions.last_mut().unwrap().body.push(line);
            }
        } else if let Some(f) = Function::open(line) {
            functions.push(f);
            inside = true;
        }
    }
    let by_name: HashMap<&str, usize> =
        functions.iter().enumerate().map(|(i, f)| (f.name, i)).collect();

    // who can panic: the ones with a `panic!`, and the ones that call them
    let mut callers: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut panics: HashSet<&str> = HashSet::new();
    let mut next = vec![];
    for (i, f) in functions.iter().enumerate().filter(|(_, f)| !f.is_root()) {
        f.calls().for_each(|c| callers.entry(c).or_default().push(i));
        if f.body.contains(&";panic") && panics.insert(f.name) {
            next.push(f.name);
        }
    }
    while let Some(name) = next.pop() {
        for i in callers.get(name).into_iter().flatten() {
            if panics.insert(functions[*i].name) {
                next.push(functions[*i].name);
            }
        }
    }

    // a `nopanic!` function never panics, but there can be something that it stops
    let stops: HashSet<&str> = functions
        .iter()
        .filter(|f| f.is_root() && (f.body.contains(&";panic") || f.calls().any(|c| panics.contains(c))))
        .map(|f| f.name)
        .collect();
    let watched = |name: &str| panics.contains(name) || stops.contains(name);

    // what the `nopanic!` functions reach
    let mut twins: Vec<usize> = vec![];
    let mut next: Vec<usize> = (0..functions.len()).filter(|i| functions[*i].is_root()).collect();
    let mut seen: HashSet<usize> = next.iter().copied().collect();
    for name in functions.iter().flat_map(|f| f.guarded()).filter(|name| watched(name)) {
        let Some(to) = by_name.get(name) else { continue };
        if seen.insert(*to) {
            next.push(*to);
        } else if functions[*to].is_root() && !twins.contains(to) {
            twins.push(*to);
        }
    }
    let mut by_address = vec![];
    while let Some(i) = next.pop() {
        let f = &functions[i];
        if !f.is_root() {
            twins.push(i);
        }
        by_address.extend(f.body.iter().filter_map(|l| {
            let args = &l[l.find("call_indirect ")?..];
            let args = &args[args.find('(')? + 1..args.rfind(')')?];
            Some((f.name, shape(args, l.contains(" = call_indirect "))))
        }));
        for c in f.calls().filter(|c| panics.contains(c)) {
            if let Some(to) = by_name.get(c).filter(|to| seen.insert(**to)) {
                next.push(*to);
            }
        }
    }
    check_addresses(&functions, &by_name, &panics, &by_address);

    let hook = by_name.contains_key(HOOK);
    let mut out = String::with_capacity(code.len());
    for i in &twins {
        let f = &functions[*i];
        let comma = if f.params.is_empty() { "" } else { ", " };
        out += &format!("unfold {} {}{TWIN}({}{comma}ptr)\n", f.ret, f.name, f.params);
    }

    let mut current = 0;
    let mut lines = code.lines();
    while let Some(line) = lines.next() {
        out += line;
        out.push('\n');
        if Function::open(line).is_none() {
            continue;
        }
        let f = &functions[current];
        current += 1;
        if f.is_root() {
            write(&mut out, f, &panics, &watched, true);
        } else {
            plain(&mut out, f, hook, &watched);
        }
        lines.by_ref().find(|l| *l == "}");
        out += "}\n";
    }
    for i in twins {
        let f = &functions[i];
        let comma = if f.params.is_empty() { "" } else { ", " };
        out += &format!("\n{} {}{TWIN}({}{comma}ptr) {{\n", f.ret, f.name, f.params);
        write(&mut out, f, &panics, &watched, false);
        out += "}\n";
    }
    out
}

/// A call through an address can't take the flag with it.
fn check_addresses(
    functions: &[Function],
    by_name: &HashMap<&str, usize>,
    panics: &HashSet<&str>,
    calls: &[(&str, (usize, bool))],
) {
    if calls.is_empty() {
        return;
    }
    let taken = functions.iter().flat_map(|f| &f.body).filter_map(|l| {
        let (_, name) = l.split_once(" = ptr_to ")?;
        by_name.get(name).filter(|_| panics.contains(name)).map(|i| &functions[*i])
    });
    for to in taken {
        let kind = shape(to.params, to.ret != "void");
        if let Some((from, _)) = calls.iter().find(|(_, k)| *k == kind) {
            CompilerOutputs::fatal(format!(
                "a `nopanic!` function reaches `{}`, which calls a function by its address, and that \
                 could be `{}`, which can panic: make `{1}` a `nopanic!` too",
                abi::display_name(from),
                abi::display_name(to.name)
            ));
        }
    }
}

/// The function when a panic ends the program.
fn plain(out: &mut String, f: &Function, hook: bool, watched: &dyn Fn(&str) -> bool) {
    let mut skip = false;
    let mut ok = None;
    for line in &f.body {
        if let (false, Some(ok)) = (skip, ok.take()) {
            guard(out, line, ok, watched);
            continue;
        }
        match *line {
            ";panic" => {}
            ";caught" => skip = true,
            ";end" => skip = false,
            _ if skip => {}
            l if l.starts_with(CATCH) => ok = l.strip_prefix(CATCH),
            l if l.starts_with(";try ") => skip = true,
            l => {
                if let Some(args) = l.strip_prefix(";hook ") {
                    if hook {
                        *out += &format!("call {HOOK}({args})\n");
                    }
                    continue;
                }
                *out += l;
                out.push('\n');
            }
        }
    }
}

/// A call with a flag of its own. What can't panic always gets to its end.
fn guard(out: &mut String, call: &str, ok: &str, watched: &dyn Fn(&str) -> bool) {
    match callee(call).filter(|(_, name)| watched(name)) {
        Some((at, name)) => {
            let args = call[at + name.len() + 1..].trim_end_matches(')');
            let comma = if args.is_empty() { "" } else { ", " };
            *out += &format!(
                "{ok}_here = alloc u8\nstore {ok}_here 0\n{ok}_at = ptr_to {ok}_here\n\
                 {}{name}{TWIN}({args}{comma}{ok}_at)\n{ok}_was = load {ok}_here\n{ok} = eq {ok}_was, 0\n",
                &call[..at]
            );
        }
        None => *out += &format!("{call}\n{ok}_here = alloc u8\nstore {ok}_here 1\n{ok} = load {ok}_here\n"),
    }
}

/// The function when a panic returns. A `root` has the flag, and the others receive its address.
fn write(out: &mut String, f: &Function, panics: &HashSet<&str>, watched: &dyn Fn(&str) -> bool, root: bool) {
    let names = f.body.first().filter(|l| l.starts_with("@_ :"));
    match (names, root) {
        (Some(names), true) => *out += &format!("{names}\n"),
        (Some(names), false) => *out += &format!("{names}, {FLAG}\n"),
        (None, true) => {}
        (None, false) => *out += &format!("@_ : {FLAG}\n"),
    }
    if root {
        *out += &format!(
            "{FLAG}_here = alloc u8\nstore {FLAG}_here 0\n{FLAG}_at = ptr_to {FLAG}_here\n\
             {FLAG} = alloc ptr\nstore {FLAG} {FLAG}_at\n"
        );
    }

    let mut skip = false;
    let mut after = None; // the label after the region of a call
    let mut ok = None;
    for line in f.body.iter().skip(names.is_some() as usize) {
        if let (false, Some(ok)) = (skip, ok.take()) {
            guard(out, line, ok, watched);
            continue;
        }
        match *line {
            ";nopanic" => {}
            ";panic" => skip = true,
            ";caught" => {
                skip = false;
                let p = format!("p{}", uuid::name_hex());
                *out += &format!("{p} = load {FLAG}\nstorep u8 {p}, 1\n");
            }
            ";end" => {
                skip = false;
                if let Some(label) = after.take() {
                    *out += &format!("::{label}::\n");
                }
            }
            _ if skip => {}
            l if l.starts_with(CATCH) => ok = l.strip_prefix(CATCH),
            l if l.starts_with(";try ") => {
                skip = !panics.contains(&l[5..]);
                if !skip {
                    let id = uuid::name_hex();
                    *out += &format!(
                        "p{id} = load {FLAG}\nf{id} = deref u8 p{id}\nbrez f{id}, L{id}\n"
                    );
                    after = Some(format!("L{id}"));
                }
            }
            l => match callee(l).filter(|(_, name)| panics.contains(name)) {
                Some((at, name)) => {
                    let args = l[at + name.len() + 1..].trim_end_matches(')');
                    let comma = if args.is_empty() { "" } else { ", " };
                    let id = uuid::name_hex();
                    *out += &format!(
                        "q{id} = load {FLAG}\n{}{name}{TWIN}({args}{comma}q{id})\n",
                        &l[..at]
                    );
                }
                None => {
                    *out += l;
                    out.push('\n');
                }
            },
        }
    }
}
