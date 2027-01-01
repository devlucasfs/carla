//! Commands that aren't of `carla`: a library written in Carla, in `~/.carla/plugins/<name>`. It is only loaded when one of
//! its commands or of its tricks is used; what `carla help` shows is in the `plugin.eva` that is made when it's installed.
pub mod help;
pub mod host;
pub mod install;
pub mod rules;

use std::{
    env,
    ffi::{CStr, CString, c_char, c_void},
    fs,
    path::{Path, PathBuf},
};

use crate::{
    commands::{COMMANDS, version::CARLA_VERSION},
    terminal::{Args, Command, Flag, parser::{LARCH, LIBC, POSITIONAL}},
    utils::compiler_outputs::CompilerOutputs,
};
use host::{Function, Now, Registry};
use rules::{CONFIG, Manifest, NEEDED};

/// Of the three functions that it exports. It changes when an old plugin can't be called anymore.
pub const API: i64 = 2;
pub const MANIFEST: &str = "plugin.eva";

/// It becomes the name of a file and of a command.
fn valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub fn extension(os: &str) -> &'static str {
    match os {
        "windows" => "dll",
        "darwin" | "macos" => "dylib",
        _ => "so",
    }
}

pub fn library(folder: &Path) -> PathBuf {
    folder.join(format!("plugin.{}", extension(env::consts::OS)))
}

pub fn home() -> Option<PathBuf> {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".carla").join("plugins"))
}

/// The ones that are installed, by name. A folder that is broken is an error, and not silence.
pub fn all() -> Vec<(PathBuf, Result<Manifest, String>)> {
    let mut folders: Vec<_> = home().and_then(|home| fs::read_dir(home).ok()).into_iter().flatten().flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.path().is_dir())
        .map(|e| e.path())
        .collect();
    folders.sort();
    folders.into_iter().map(|folder| {
        let manifest = Manifest::read(&folder.join(MANIFEST)).and_then(|m| {
            if CONFIG[..NEEDED].iter().all(|f| !m.get(f).is_empty()) { Ok(m) } else { Err("it's of an older Carla: install it again with `carla plugins -i`".into()) }
        });
        (folder, manifest)
    }).collect()
}

fn good() -> impl Iterator<Item = (PathBuf, Manifest)> {
    all().into_iter().filter_map(|(folder, manifest)| Some((folder, manifest.ok()?)))
}

type Api = unsafe extern "C" fn() -> i64;
type Config = unsafe extern "C" fn(*mut *const c_char);

/// A library that stays open: threads of the plugin may be in its code until the process ends.
struct Library(*mut c_void);

#[cfg(unix)]
impl Library {
    fn open(path: &Path) -> Result<Self, String> {
        let name = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        unsafe {
            let handle = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if handle.is_null() {
                return Err(std::ffi::CStr::from_ptr(libc::dlerror()).to_string_lossy().into_owned());
            }
            Ok(Library(handle))
        }
    }

    fn find(&self, name: &std::ffi::CStr) -> Option<*mut c_void> {
        let at = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        (!at.is_null()).then_some(at)
    }
}

#[cfg(windows)]
impl Library {
    fn open(path: &Path) -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        unsafe extern "system" {
            fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        }
        // the libraries that it needs are next to it
        const WITH_ITS_FOLDER: u32 = 0x0000_0008;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let handle = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), WITH_ITS_FOLDER) };
        if handle.is_null() { Err(std::io::Error::last_os_error().to_string()) } else { Ok(Library(handle)) }
    }

    fn find(&self, name: &std::ffi::CStr) -> Option<*mut c_void> {
        unsafe extern "system" {
            fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        let at = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        (!at.is_null()).then_some(at)
    }
}

/// Opens it, sees if this `carla` can call it, and asks what it is and what it has.
fn load(folder: &Path) -> Result<(Manifest, Registry), String> {
    let path = library(folder);
    if !path.is_file() {
        return Err(format!("there is no {}", path.display()));
    }
    let library = Library::open(&path)?;
    let api = library.find(c"carla_plugin_api").ok_or("it isn't a plugin: it has no `PLUGIN(...)`, of `@import(\"plugin\")`")?;
    let api = unsafe { std::mem::transmute::<*mut c_void, Api>(api)() };
    if api != API {
        return Err(format!("it was made for the plugins {api} of Carla, and this one has the {API}: update the {}", if api > API { "compiler" } else { "plugin" }));
    }
    let setup = library.find(c"carla_plugin_setup").ok_or("it has no `PLUGIN(...)`")?;
    let config = library.find(c"carla_plugin_config").ok_or("it doesn't say what it is: `!!CONFIG { name: \"...\", reason: \"...\", version: \"...\", author: \"...\" }`")?;

    // the tuple can have more members than this `carla` knows
    let mut texts = [std::ptr::null::<c_char>(); 64];
    unsafe { std::mem::transmute::<*mut c_void, Config>(config)(texts.as_mut_ptr()) };
    let mut manifest = Manifest::default();
    for (own, text) in manifest.config.iter_mut().zip(texts) {
        if !text.is_null() {
            *own = unsafe { CStr::from_ptr(text) }.to_string_lossy().trim().into();
        }
    }
    let missing: Vec<_> = CONFIG[..NEEDED].iter().filter(|f| manifest.get(f).is_empty()).map(|f| format!("`{f}`")).collect();
    if !missing.is_empty() {
        return Err(format!("its `!!CONFIG` needs {}", missing.join(", ")));
    }
    if !valid(manifest.name()) {
        return Err(format!("the `name` of its `!!CONFIG` has to be of small letters, numbers, `-` and `_`, and it's `{}`", manifest.name()));
    }
    let needs = manifest.get("needs");
    if rules::version_numbers(needs) > rules::version_numbers(CARLA_VERSION) {
        return Err(format!("it needs Carla {needs}, and this one is the {CARLA_VERSION}"));
    }

    let registry = host::set_up(folder.into(), unsafe { std::mem::transmute::<*mut c_void, Function>(setup) });
    if !registry.wrong.is_empty() {
        return Err(registry.wrong.join("; "));
    }
    if registry.commands.is_empty() && registry.tricks.is_empty() {
        return Err("it has no `add_command` and no `add_trick`: there is nothing that it does".into());
    }
    manifest.commands = registry.commands.clone();
    for command in &mut manifest.commands {
        command.flags.extend(registry.every.iter().cloned());
        for (i, flag) in command.flags.iter().enumerate() {
            if command.flags[..i].iter().any(|o| o.name == flag.name || !flag.letter.is_empty() && o.letter == flag.letter) {
                return Err(format!("`--{}` of `{}` has the name or the letter of another flag", flag.name, command.name));
            }
        }
    }
    manifest.tricks = registry.tricks.clone();
    manifest.programs = registry.programs.clone();
    Ok((manifest, registry))
}

/// What would take the place of something of Carla, or of another plugin.
fn clash(plugin: &Manifest) -> Option<String> {
    if let Some(c) = plugin.commands.iter().find(|c| COMMANDS.iter().any(|d| d.name == c.name)) {
        return Some(format!("`carla {}` is already a command of Carla", c.name));
    }
    let is_flag = |name: &str| COMMANDS.iter().flat_map(|c| c.flags).any(|(f, _)| matches!(f, Flag::Evaluated(l, _) | Flag::Boolean(l, _) if *l == name));
    if let Some(t) = plugin.tricks.iter().find(|t| is_flag(&t.name) || ["platform", LARCH, LIBC, "help"].contains(&t.name.as_str())) {
        return Some(format!("`--{}` is already of Carla", t.name));
    }
    good().filter(|(_, other)| other.name() != plugin.name()).find_map(|(_, other)| {
        let command = other.commands.iter().find(|c| plugin.commands.iter().any(|d| d.name == c.name)).map(|c| format!("carla {}", c.name));
        let trick = other.tricks.iter().find(|t| plugin.tricks.iter().any(|u| u.name == t.name)).map(|t| format!("--{}", t.name));
        command.or(trick).map(|what| format!("`{what}` is already of the plugin `{}`", other.name()))
    })
}

fn fail(text: impl ToString) -> ! {
    CompilerOutputs::fatal(text);
    unreachable!()
}

fn load_or_fail(folder: &Path, name: &str) -> (Manifest, Registry) {
    load(folder).unwrap_or_else(|e| fail(format!("The plugin `{name}` didn't open: {e}")))
}

/// `carla <name> ...`, when `name` isn't a command of Carla. None if no plugin has it.
pub fn run(name: &str, argv: &[String]) -> Option<i32> {
    let wants_help = argv.iter().take_while(|a| *a != "--").any(|a| a == "--help" || a == "-h");
    let all: Vec<_> = good().collect();
    // the name of a plugin shows all that it has, also when it isn't one of its commands
    if let Some((_, plugin)) = all.iter().find(|(_, p)| p.name() == name && (wants_help && p.commands.len() != 1 || !p.commands.iter().any(|c| c.name == name))) {
        help::plugin(plugin);
        return Some(if wants_help || argv.is_empty() { 0 } else { 14 });
    }
    let (folder, plugin) = all.into_iter().find(|(_, p)| p.commands.iter().any(|c| c.name == name))?;

    let (argv, tricks) = take_tricks(argv);
    let (manifest, registry) = load_or_fail(&folder, plugin.name());
    let at = manifest.commands.iter().position(|c| c.name == name)
        .unwrap_or_else(|| fail(format!("The plugin `{0}` doesn't have `{name}` anymore: `carla plugins -u {0}`", plugin.name())));
    let command = &manifest.commands[at];
    let given = rules::read(command, &argv).unwrap_or_else(|e| fail(format!("{e}\n  `carla {name} --help` shows how it's used")));
    if given.help {
        help::command(&manifest, command);
        return Some(0);
    }
    let now = Now { command: name.into(), flags: given.flags, args: given.args, known: command.flags.iter().map(|f| f.name.clone()).collect(), trick: None };
    let now = do_tricks(&tricks, now);
    let (code, _) = host::run(folder, registry.functions[at], now);
    host::end();
    Some(code as i32)
}

// ------------------------------------------------------------------------------- tricks

/// `--<trick>`, `--<trick>:<value>` or `--<trick>=<value>`, as it was written.
pub type Trick = (PathBuf, String, String, Option<String>);

/// Takes the ones of the plugins out of the command: they are good for all of them, and none knows them.
pub fn take_tricks(argv: &[String]) -> (Vec<String>, Vec<Trick>) {
    let end = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
    if !argv[..end].iter().any(|a| a.starts_with("--")) {
        return (argv.to_vec(), Vec::new());
    }
    let known: Vec<_> = good().flat_map(|(folder, p)| {
        let plugin = p.name().to_string();
        p.tricks.into_iter().map(move |t| (folder.clone(), plugin.clone(), t.name)).collect::<Vec<_>>()
    }).collect();
    let (mut rest, mut tricks) = (Vec::new(), Vec::new());
    for (i, arg) in argv.iter().enumerate() {
        let found = arg.strip_prefix("--").filter(|_| i < end).and_then(|text| {
            let (name, value) = text.split_once([':', '=']).map_or((text, None), |(n, v)| (n, Some(v.to_string())));
            known.iter().find(|(_, _, t)| t == name).map(|(folder, plugin, t)| (folder.clone(), plugin.clone(), t.clone(), value))
        });
        match found {
            Some(trick) => tricks.push(trick),
            None => rest.push(arg.clone()),
        }
    }
    (rest, tricks)
}

fn do_tricks(tricks: &[Trick], mut now: Now) -> Now {
    for (folder, plugin, name, value) in tricks {
        let (_, registry) = load_or_fail(folder, plugin);
        let at = registry.tricks.iter().position(|t| t.name == *name).unwrap_or_else(|| fail(format!("The plugin `{plugin}` doesn't have `--{name}` anymore")));
        now.trick = rules::trick_value(&registry.tricks[at], value.as_deref()).unwrap_or_else(|e| fail(e));
        let (code, after) = host::run(folder.clone(), registry.trick_functions[at], now);
        if code != 0 {
            host::end();
            std::process::exit(code as i32);
        }
        now = after;
        now.trick = None;
    }
    now
}

/// The same for a command of Carla: what it got, and what the tricks changed in it.
pub fn before(command: &Command, args: Args, tricks: &[Trick]) -> Args {
    if tricks.is_empty() {
        return args;
    }
    let (args, flags) = args.into_iter().partition::<Args, _>(|(name, _)| name == POSITIONAL);
    let known = command.flags.iter().filter_map(|(f, _)| match f { Flag::Evaluated(l, _) | Flag::Boolean(l, _) => Some(l.to_string()), Flag::None => None }).collect();
    let now = do_tricks(tricks, Now { command: command.name.into(), flags, args: args.into_iter().map(|(_, v)| v).collect(), known, trick: None });
    now.flags.into_iter().chain(now.args.into_iter().map(|a| (POSITIONAL.into(), a))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid("hot-reload") && valid("a1_b"));
        for wrong in ["", "-i", "..", "a/b", "Web", "a b", "a\n"] {
            assert!(!valid(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_change_is_seen_and_the_build_is_not() {
        let folder = env::temp_dir().join(format!("carla-mark-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::create_dir_all(folder.join("target")).unwrap();
        fs::write(folder.join("src/main.crl"), "a").unwrap();
        let first = host::mark_of(&folder);
        fs::write(folder.join("target/x"), "x").unwrap();
        fs::write(folder.join("src/.main.crl.swp"), "x").unwrap();
        assert_eq!(first, host::mark_of(&folder));
        fs::write(folder.join("src/main.crl"), "ab").unwrap();
        assert_ne!(first, host::mark_of(&folder));
        fs::remove_dir_all(folder).unwrap();
    }
}
