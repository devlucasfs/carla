//! What `carla` does for a plugin. All of it goes through one function, `call(operation, frame)`: `frame[0]` is the answer,
//! and the arguments come after it. A new operation has a new number, so an old plugin never stops working.
//!
//! While `setup` runs, the plugin says its rules with the operations from 20 on; the ones from 30 on are of a command, or of
//! a trick, that is being done.
//!
//! The Carla side of it is `plugin.crl`, in the standard library: the two change together.
use std::{
    cell::RefCell,
    collections::HashMap,
    env,
    ffi::{CStr, CString, c_char},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::UNIX_EPOCH,
};

use colorize::AnsiColor;

use super::{rules::{Command as Own, Program, Rule}, valid};
use crate::{
    commands::{build::Build, version::CARLA_VERSION},
    terminal::menu::{self, Answer},
    utils::{browser, eva::{Eva, EvaValue}, sys},
};

/// A function of the plugin: it gets where to call `carla`, and gives how it ended.
pub type Function = unsafe extern "C" fn(i64) -> i64;

enum Place {
    /// A flag of all the commands.
    Every(usize),
    Flag(usize, usize),
    Arg(usize, usize),
    Trick(usize),
}

/// What `setup` said.
#[derive(Default)]
pub struct Registry {
    pub commands: Vec<Own>,
    pub every: Vec<Rule>,
    pub tricks: Vec<Rule>,
    pub programs: Vec<Program>,
    pub functions: Vec<Function>,
    pub trick_functions: Vec<Function>,
    places: Vec<Place>,
    pub wrong: Vec<String>,
}

impl Registry {
    fn rule(&mut self, number: i64) -> Option<&mut Rule> {
        match self.places.get(usize::try_from(number).ok()?.checked_sub(1)?)? {
            Place::Every(i) => self.every.get_mut(*i),
            Place::Flag(c, i) => self.commands[*c].flags.get_mut(*i),
            Place::Arg(c, i) => self.commands[*c].args.get_mut(*i),
            Place::Trick(i) => self.tricks.get_mut(*i),
        }
    }

    fn keep(&mut self, place: Place) -> i64 {
        self.places.push(place);
        self.places.len() as i64
    }
}

/// What is being done now.
#[derive(Default)]
pub struct Now {
    pub command: String,
    pub flags: Vec<(String, String)>,
    pub args: Vec<String>,
    pub trick: Option<String>,
    /// The flags that a trick can change: the ones of the command.
    pub known: Vec<String>,
}

#[derive(Default)]
struct Host {
    folder: PathBuf,
    registry: Registry,
    now: Now,
    children: HashMap<i64, Child>,
    next: i64,
    /// What was given to the plugin lives until its command ends.
    texts: Vec<CString>,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

/// Calls `setup`, and gives what it said.
pub fn set_up(folder: PathBuf, setup: Function) -> Registry {
    HOST.with(|h| { let mut h = h.borrow_mut(); h.folder = folder; h.registry = Registry::default(); });
    unsafe { setup(call as *const () as i64) };
    HOST.with(|h| std::mem::take(&mut h.borrow_mut().registry))
}

/// Calls one of its functions. What it changed in `now` comes back.
pub fn run(folder: PathBuf, function: Function, now: Now) -> (i64, Now) {
    HOST.with(|h| { let mut h = h.borrow_mut(); h.folder = folder; h.now = now; });
    let code = unsafe { function(call as *const () as i64) };
    (code, HOST.with(|h| std::mem::take(&mut h.borrow_mut().now)))
}

fn with<T>(what: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with(|h| what(&mut h.borrow_mut()))
}

fn rule_of(name: &str, letter: &str, about: &str) -> Rule {
    Rule { name: name.into(), letter: letter.into(), about: about.into(), ..Default::default() }
}

/// What the plugin started doesn't stay after it.
pub fn end() {
    HOST.with(|h| for (_, mut child) in h.borrow_mut().children.drain() {
        let _ = child.kill();
        let _ = child.wait();
    });
}

unsafe fn text(at: i64) -> String {
    if at == 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(at as *const c_char) }.to_string_lossy().into_owned()
}

unsafe fn list(count: i64, at: i64) -> Vec<String> {
    (0..count.max(0) as usize).map(|i| unsafe { text(*(at as *const i64).add(i)) }).collect()
}

fn give(text: impl Into<Vec<u8>>) -> i64 {
    let mut bytes: Vec<u8> = text.into();
    bytes.retain(|b| *b != 0);
    let text = CString::new(bytes).unwrap();
    let at = text.as_ptr() as i64;
    HOST.with(|h| h.borrow_mut().texts.push(text));
    at
}

/// `carla` is this same compiler, and not the one of the PATH. The programs and the libraries of the plugin are found.
fn command(words: &[String], folder: &str) -> Option<Command> {
    let (name, rest) = words.split_first()?;
    let own = HOST.with(|h| h.borrow().folder.clone());
    let mine = [own.join(name), own.join(format!("{name}{}", env::consts::EXE_SUFFIX))].into_iter()
        .find(|p| name != "carla" && !name.contains(['/', '\\']) && p.is_file());
    let is_mine = mine.is_some();
    let program = if name == "carla" { env::current_exe().ok()? } else { mine.unwrap_or_else(|| name.into()) };
    let mut command = Command::new(program);
    command.args(rest);
    if !folder.is_empty() {
        command.current_dir(folder);
    }
    // only for these: a program of the project has libraries of its own, maybe with the same names
    if is_mine {
        let variable = if cfg!(windows) { "PATH" } else if cfg!(target_os = "macos") { "DYLD_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };
        let all = env::var_os(variable).unwrap_or_default();
        if let Ok(all) = env::join_paths(std::iter::once(own).chain(env::split_paths(&all).filter(|p| !p.as_os_str().is_empty()))) {
            command.env(variable, all);
        }
    }
    Some(command)
}

fn code(status: std::io::Result<std::process::ExitStatus>) -> i64 {
    match status {
        Ok(status) => status.code().unwrap_or(-1) as i64,
        Err(_) => 127,
    }
}

/// A number that changes when a file of the folder does. What is made by a build, and what is hidden, doesn't count.
pub fn mark_of(folder: &Path) -> i64 {
    fn walk(folder: &Path, hasher: &mut DefaultHasher, deep: usize) {
        let mut all: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().collect();
        all.sort_by_key(|e| e.file_name());
        for entry in all {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // `~`, `.swp`, and the number that vim makes to try the folder: what an editor leaves for a moment
            if name.starts_with('.') || name.ends_with('~') || name == "4913" {
                continue;
            }
            let Ok(data) = entry.metadata() else { continue };
            if data.is_dir() {
                if name != "target" && name != "node_modules" && deep < 32 {
                    walk(&entry.path(), hasher, deep + 1);
                }
                continue;
            }
            name.hash(hasher);
            data.len().hash(hasher);
            data.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|t| t.as_nanos()).hash(hasher);
        }
    }
    let mut hasher = DefaultHasher::new();
    walk(folder, &mut hasher, 0);
    hasher.finish() as i64
}

/// Called from the plugin, only from its first thread: the ones of Carla don't have what Rust keeps for each thread.
///
/// # Safety
/// `frame` has the room of the operation, and its texts end with a zero. `plugin.crl` does it.
pub unsafe extern "C" fn call(operation: i64, frame: *mut i64) {
    let arg = |i: usize| unsafe { *frame.add(i) };
    let words = || unsafe { list(arg(1), arg(2)) };
    let answer: i64 = match operation {
        // run(words, folder): waits, and gives how it ended
        1 => match command(&words(), &unsafe { text(arg(3)) }) {
            Some(mut c) => code(c.status()),
            None => 127,
        },
        // start(words, folder): its number, or 0
        2 => match command(&words(), &unsafe { text(arg(3)) }) {
            Some(mut c) => {
                #[cfg(target_os = "linux")]
                unsafe {
                    use std::os::unix::process::CommandExt;
                    // even if `carla` is killed, and can't end them
                    c.pre_exec(|| { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM); Ok(()) });
                }
                match c.stdin(Stdio::null()).spawn() {
                    Ok(child) => HOST.with(|h| {
                        let mut h = h.borrow_mut();
                        h.next += 1;
                        let id = h.next;
                        h.children.insert(id, child);
                        id
                    }),
                    Err(_) => 0,
                }
            }
            None => 0,
        },
        // is_running(number)
        3 => HOST.with(|h| h.borrow_mut().children.get_mut(&arg(1)).is_some_and(|c| matches!(c.try_wait(), Ok(None)))) as i64,
        // stop(number)
        4 => HOST.with(|h| h.borrow_mut().children.remove(&arg(1))).map_or(0, |mut c| {
            #[cfg(unix)]
            {
                // it can save what it has; if it doesn't want to end, it's killed
                unsafe { libc::kill(c.id() as i32, libc::SIGTERM) };
                for _ in 0..50 {
                    if !matches!(c.try_wait(), Ok(None)) { return 1; }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            let _ = c.kill();
            let _ = c.wait();
            1
        }),
        // wait(number)
        5 => HOST.with(|h| h.borrow_mut().children.remove(&arg(1))).map_or(127, |mut c| code(c.wait())),
        // output(words, folder): what it wrote, and in frame[4] how it ended
        6 => match command(&words(), &unsafe { text(arg(3)) }).map(|mut c| c.stdin(Stdio::null()).output()) {
            Some(Ok(out)) => {
                unsafe { *frame.add(4) = out.status.code().unwrap_or(-1) as i64 };
                give([out.stdout, out.stderr].concat())
            }
            _ => {
                unsafe { *frame.add(4) = 127 };
                give("")
            }
        },
        // ask(words, first, title): which one, or -1 if nobody chose
        7 => match menu::choose(&unsafe { text(arg(4)) }, &words(), arg(3).max(0) as usize) {
            Answer::Chosen(i) => i as i64,
            Answer::Cancelled | Answer::Nobody => -1,
        },
        // mark(folder)
        8 => mark_of(Path::new(&unsafe { text(arg(1)) })),
        // open(address)
        9 => browser::open(&unsafe { text(arg(1)) }) as i64,
        // setting(section, name): of target.eva, or nil
        10 => match Eva::try_open("target.eva").map(|eva| eva.get(unsafe { text(arg(1)) }, unsafe { text(arg(2)) })) {
            Ok(EvaValue::String(s)) => give(s),
            Ok(EvaValue::Number(n)) => give(n.to_string()),
            Ok(EvaValue::Boolean(b)) => give(b.to_string()),
            _ => 0,
        },
        // variable(name): of the environment, or nil
        11 => env::var_os(unsafe { text(arg(1)) }).map_or(0, |v| give(v.to_string_lossy().into_owned())),
        // where(0: the plugin, 1: the project, 2: this machine, as `x86_64-linux`)
        12 => give(match arg(1) {
            0 => HOST.with(|h| h.borrow().folder.clone()),
            2 => { let (arch, os) = sys::get(&Build::Auto); format!("{arch}-{os}").into() }
            _ => env::current_dir().unwrap_or_default(),
        }.to_string_lossy().into_owned()),
        // say(kind, text): 0 it's fine, 1 something to know, 2 a mistake, 3 what matters less
        13 => {
            let text = unsafe { text(arg(2)) };
            match arg(1) {
                0 => println!("{} {text}", "✔".green().bold()),
                1 => println!("{} {text}", "!".yellow().bold()),
                2 => println!("{} {text}", "x".red().bold()),
                _ => println!("{}", text.grey()),
            }
            0
        }
        // version
        14 => give(CARLA_VERSION),
        // add_command(name, about, function): its number
        20 => {
            let (name, about) = unsafe { (text(arg(1)), text(arg(2))) };
            with(|h| {
                let all = &mut h.registry;
                if !valid(&name) { all.wrong.push(format!("`{name}` can't be the name of a command: small letters, numbers, `-` and `_`")); }
                if all.commands.iter().any(|c| c.name == name) { all.wrong.push(format!("there are two commands `{name}`")); }
                if arg(3) == 0 { all.wrong.push(format!("the command `{name}` has no function")); return 0; }
                all.functions.push(unsafe { std::mem::transmute::<i64, Function>(arg(3)) });
                all.commands.push(Own { name, about, ..Default::default() });
                all.commands.len() as i64
            })
        }
        // add_flag(command, or 0 for all of them, name, letter, about): the number of the rule
        21 => {
            let (name, letter, about) = unsafe { (text(arg(2)), text(arg(3)), text(arg(4))) };
            with(|h| {
                let all = &mut h.registry;
                if !valid(&name) || name == "help" { all.wrong.push(format!("`--{name}` can't be a flag")); }
                if letter.chars().count() > 1 || letter.starts_with(|c: char| c == '-' || c == '=' || c.is_ascii_digit()) { all.wrong.push(format!("`-{letter}`, of `--{name}`, isn't one letter")); }
                let rule = rule_of(&name, &letter, &about);
                match usize::try_from(arg(1)).ok().filter(|c| *c <= all.commands.len()) {
                    Some(0) => { all.every.push(rule); let at = all.every.len() - 1; all.keep(Place::Every(at)) }
                    Some(c) => { all.commands[c - 1].flags.push(rule); let at = all.commands[c - 1].flags.len() - 1; all.keep(Place::Flag(c - 1, at)) }
                    None => 0,
                }
            })
        }
        // add_arg(command, name, about)
        22 => {
            let (name, about) = unsafe { (text(arg(2)), text(arg(3))) };
            with(|h| {
                let all = &mut h.registry;
                let Some(c) = usize::try_from(arg(1)).ok().and_then(|c| c.checked_sub(1)).filter(|c| *c < all.commands.len()) else { return 0 };
                all.commands[c].args.push(rule_of(&name, "", &about));
                let at = all.commands[c].args.len() - 1;
                all.keep(Place::Arg(c, at))
            })
        }
        // rule(number, what, ...)
        23 => {
            let words = if arg(2) == 3 { unsafe { list(arg(3), arg(4)) } } else { Vec::new() };
            let word = if matches!(arg(2), 1 | 5) { unsafe { text(arg(3)) } } else { String::new() };
            with(|h| match h.registry.rule(arg(1)) {
                Some(rule) => {
                    match arg(2) {
                        1 => rule.takes = Some(word),
                        2 => rule.needed = true,
                        3 => rule.one_of = words,
                        4 => rule.number = Some((arg(3), arg(4))),
                        5 => rule.otherwise = Some(word),
                        6 => rule.file = true,
                        _ => return i64::MIN,
                    }
                    1
                }
                None => 0,
            })
        }
        // add_trick(name, about, function)
        24 => {
            let (name, about) = unsafe { (text(arg(1)), text(arg(2))) };
            with(|h| {
                let all = &mut h.registry;
                if !valid(&name) { all.wrong.push(format!("`--{name}` can't be a trick")); }
                if all.tricks.iter().any(|t| t.name == name) { all.wrong.push(format!("there are two tricks `--{name}`")); }
                if arg(3) == 0 { all.wrong.push(format!("the trick `--{name}` has no function")); return 0; }
                all.trick_functions.push(unsafe { std::mem::transmute::<i64, Function>(arg(3)) });
                all.tricks.push(rule_of(&name, "", &about));
                let at = all.tricks.len() - 1;
                all.keep(Place::Trick(at))
            })
        }
        // example(command, text)
        25 => {
            let example = unsafe { text(arg(2)) };
            with(|h| usize::try_from(arg(1)).ok().and_then(|c| c.checked_sub(1)).and_then(|c| h.registry.commands.get_mut(c)).map_or(0, |c| { c.example = example; 1 }))
        }
        // add_program(name, main, libs)
        26 => {
            let (name, main, libs) = unsafe { (text(arg(1)), text(arg(2)), text(arg(3))) };
            with(|h| {
                if !valid(&name) || name == "carla" || main.is_empty() { h.registry.wrong.push(format!("the program `{name}` needs a name and a main file")); }
                h.registry.programs.push(Program { name, main, libs });
                1
            })
        }
        // flag(name): its value, "true" when it has none, or nil
        30 => {
            let name = unsafe { text(arg(1)) };
            with(|h| h.now.flags.iter().rev().find(|(n, _)| *n == name).map(|(_, v)| v.clone())).map_or(0, give)
        }
        // arg(number), or nil
        31 => usize::try_from(arg(1)).ok().and_then(|i| with(|h| h.now.args.get(i).cloned())).map_or(0, give),
        32 => with(|h| h.now.args.len()) as i64,
        33 => give(with(|h| h.now.command.clone())),
        // the value of the trick, or nil
        34 => with(|h| h.now.trick.clone()).map_or(0, give),
        // set_flag(name, value): false when the command has no flag like that
        35 => {
            let (name, value) = unsafe { (text(arg(1)), text(arg(2))) };
            with(|h| {
                if !h.now.known.contains(&name) { return 0; }
                h.now.flags.retain(|(n, _)| *n != name);
                h.now.flags.push((name, value));
                1
            })
        }
        // drop_flag(name)
        36 => {
            let name = unsafe { text(arg(1)) };
            with(|h| { let had = h.now.flags.len(); h.now.flags.retain(|(n, _)| *n != name); (had != h.now.flags.len()) as i64 })
        }
        // an operation of a newer carla: `plugin.crl` tells it
        _ => i64::MIN,
    };
    unsafe { *frame = answer };
}
