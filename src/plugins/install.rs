use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use colorize::AnsiColor;

use super::{all, clash, extension, home, library, load, rules::Manifest};
use crate::{
    commands::build::Build,
    package_manager::Provider,
    utils::{eva_text::{Document, Value}, sys},
};

/// What is already compiled, a folder for each machine: `lib-binaries/x86_64-linux/`.
const BINARIES: &str = "lib-binaries";
/// Where it came from, for the `--update`.
const ORIGIN: &str = ".origin";

fn here() -> String {
    let (arch, os) = sys::get(&Build::Auto);
    format!("{arch}-{os}")
}

fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() { copy_all(&from, &to)?; } else { fs::copy(&from, &to)?; }
    }
    Ok(())
}

fn build(source: &Path, format: &str, more: &[String]) -> Result<PathBuf, String> {
    let carla = env::current_exe().map_err(|e| e.to_string())?;
    // by its name, and not `auto`: the library can go to another machine
    let status = Command::new(carla).args(["build", "-t", &here(), "-o", format]).args(more).current_dir(source).status();
    match status {
        Ok(s) if s.success() => Ok(source.join("target").join(here()).join(format)),
        Ok(_) => Err(format!("{} didn't compile", source.display())),
        Err(e) => Err(format!("can't run the compiler: {e}")),
    }
}

fn first(folder: &Path, names: &[String]) -> Result<PathBuf, String> {
    names.iter().map(|n| folder.join(n)).find(|p| p.is_file())
        .ok_or_else(|| format!("the build left no {} in {}", names.join(" or "), folder.display()))
}

/// The linker writes in the program where the libraries were when it was made: a folder of who made it, that isn't
/// there in another machine and tells who it is. What is there now is the folder of the program.
fn look_around(program: &Path, source: &Path) -> io::Result<()> {
    const HERE: &[u8] = b"$ORIGIN";
    let folder = source.join("libs").to_string_lossy().into_owned().into_bytes();
    let mut bytes = fs::read(program)?;
    if !bytes.starts_with(b"\x7fELF") || folder.len() < HERE.len() {
        return Ok(());
    }
    let mut changed = false;
    let mut from = 0;
    while let Some(at) = bytes[from..].windows(folder.len()).position(|w| w == folder).map(|at| at + from) {
        let end = bytes[at..].iter().position(|b| *b == 0).map_or(bytes.len(), |n| at + n);
        // only the list of folders, that starts with it
        if at > 0 && bytes[at - 1] == 0 && matches!(bytes.get(at + folder.len()), Some(0 | b':')) {
            bytes[at..end].fill(0);
            bytes[at..at + HERE.len()].copy_from_slice(HERE);
            changed = true;
        }
        from = end;
    }
    if changed { fs::write(program, bytes) } else { Ok(()) }
}

/// The library in `to`, and what it says about itself.
fn compile_library(source: &Path, to: &Path) -> Result<Manifest, String> {
    fs::create_dir_all(to).map_err(|e| cant(to, e))?;
    let ending = extension(env::consts::OS);
    let made = build(source, "shared-object", &[])?;
    fs::copy(first(&made, &[format!("shared.{ending}"), format!("libshared.{ending}")])?, library(to)).map_err(|e| cant(to, e))?;
    load(to).map(|(manifest, _)| manifest)
}

/// Its other programs, and the libraries of them, next to it.
fn compile_programs(source: &Path, plugin: &Manifest, to: &Path) -> Result<(), String> {
    for program in &plugin.programs {
        let mut more = vec![format!("--main={}", program.main)];
        if !program.libs.is_empty() {
            more.push(format!("--libs={}", program.libs));
        }
        let made = build(source, "native-bin", &more)?;
        let to = to.join(format!("{}{}", program.name, env::consts::EXE_SUFFIX));
        fs::copy(first(&made, &["bin".into(), "bin.exe".into()])?, &to).map_err(|e| cant(&to, e))?;
        look_around(&to, source).map_err(|e| cant(&to, e))?;
    }
    for entry in fs::read_dir(source.join("libs")).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == extension(env::consts::OS)) {
            fs::copy(entry.path(), to.join(entry.file_name())).map_err(|e| cant(to, e))?;
        }
    }
    Ok(())
}

fn cant(path: &Path, e: io::Error) -> String {
    format!("can't write in {}: {e}", path.display())
}

/// For who publishes one: the files of this machine, in the repository.
pub fn pack() -> Result<(), String> {
    let source = env::current_dir().map_err(|e| e.to_string())?;
    let (to, half) = (source.join(BINARIES).join(here()), source.join(BINARIES).join(format!(".new-{}", here())));
    let _ = fs::remove_dir_all(&half);
    let made = compile_library(&source, &half).and_then(|plugin| compile_programs(&source, &plugin, &half).map(|_| plugin));
    let plugin = made.inspect_err(|_| _ = fs::remove_dir_all(&half))?;
    if to.exists() {
        fs::remove_dir_all(&to).map_err(|e| cant(&to, e))?;
    }
    fs::rename(&half, &to).map_err(|e| cant(&to, e))?;
    println!("{}", format!("{} {} for {} is in {}", plugin.name(), plugin.get("version"), here(), to.display()).green());
    Ok(())
}

/// Puts the plugin of a folder in `~/.carla/plugins`. `ready`: what is compiled is used, if it's there.
fn place(source: &Path, origin: &str, ready: bool) -> Result<Manifest, String> {
    let home = home().ok_or("can't find the home folder")?;
    // Whole or not at all: it's made next to where it goes, and takes the place of the old one in the end
    let (stage, old) = (home.join(format!(".new-{}", std::process::id())), home.join(format!(".old-{}", std::process::id())));
    let made = (|| {
        fs::create_dir_all(&stage).map_err(|e| cant(&stage, e))?;
        let binaries = source.join(BINARIES).join(here());
        let is_ready = ready && binaries.is_dir();
        let plugin = if is_ready {
            copy_all(&binaries, &stage).map_err(|e| cant(&stage, e))?;
            load(&stage)?.0
        } else if source.join("target.eva").is_file() {
            compile_library(source, &stage)?
        } else {
            return Err(format!("it has nothing for {0}: no `{BINARIES}/{0}`, and no `target.eva` to compile it", here()));
        };
        if let Some(why) = clash(&plugin) {
            return Err(why);
        }
        if !is_ready {
            compile_programs(source, &plugin, &stage)?;
        }
        if source.join("files").is_dir() {
            copy_all(&source.join("files"), &stage.join("files")).map_err(|e| cant(&stage, e))?;
        }
        fs::write(stage.join(super::MANIFEST), plugin.to_eva()?).map_err(|e| cant(&stage, e))?;
        fs::write(stage.join(ORIGIN), origin).map_err(|e| cant(&stage, e))?;
        Ok(plugin)
    })();
    let plugin = made.inspect_err(|_| _ = fs::remove_dir_all(&stage))?;

    let to = home.join(plugin.name());
    let had = to.exists();
    let swap = || -> io::Result<()> {
        if had { fs::rename(&to, &old)?; }
        fs::rename(&stage, &to).inspect_err(|_| if had { let _ = fs::rename(&old, &to); })
    };
    swap().map_err(|e| cant(&to, e))?;
    let _ = fs::remove_dir_all(&old);
    Ok(plugin)
}

fn from_repository(name: &str, provider: &str) -> Result<Manifest, String> {
    let from = Provider::from(provider).ok_or_else(|| format!("unknown provider `{provider}`: github, codeberg or bitbucket"))?;
    let (author, repository) = name.split_once('@')
        .filter(|(a, r)| [a, r].iter().all(|s| !s.is_empty() && !s.starts_with(['-', '.']) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))))
        .ok_or_else(|| format!("`{name}` isn't `author@repository`, and isn't a folder"))?;
    let folder = env::temp_dir().join(format!("carla-plugin-{}-{repository}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let placed = from.clone_to(author, repository, &folder)
        .and_then(|_| place(&folder, &format!("{provider} {name}"), true));
    let _ = fs::remove_dir_all(&folder);
    placed
}

fn is_folder(source: &str) -> bool {
    !source.contains('@') || Path::new(source).is_dir()
}

/// `source` is `author@repository`, or a folder of this machine.
pub fn install(source: &str, provider: &str) -> Result<Manifest, String> {
    if !is_folder(source) {
        return from_repository(source, provider);
    }
    let folder = Path::new(source).canonicalize().map_err(|e| format!("{source}: {e}"))?;
    place(&folder, &format!("folder {}", folder.display()), false)
}

pub fn is_remote(source: &str) -> bool {
    !is_folder(source)
}

fn installed(name: &str) -> Result<PathBuf, String> {
    all().into_iter().map(|(folder, _)| folder).find(|f| f.file_name().is_some_and(|n| n == name))
        .ok_or_else(|| format!("there is no plugin `{name}` installed"))
}

/// The same place where it came from, as it is now.
pub fn update(name: &str) -> Result<Manifest, String> {
    let folder = installed(name)?;
    let origin = fs::read_to_string(folder.join(ORIGIN)).map_err(|_| format!("nobody knows where `{name}` came from: install it again"))?;
    match origin.trim().split_once(' ') {
        Some(("folder", path)) => install(path, ""),
        Some((provider, source)) => install(source, provider),
        None => Err(format!("nobody knows where `{name}` came from: install it again")),
    }
}

pub fn remove(name: &str) -> Result<(), String> {
    let folder = installed(name)?;
    fs::remove_dir_all(&folder).map_err(|e| format!("can't remove {}: {e}", folder.display()))
}

/// The `target.eva` of any project, that makes a library.
fn library_project() -> Result<String, String> {
    let mut eva = Document::parse(include_str!("../../default/target.eva")).map_err(|e| e.to_string())?;
    let artifact = Value::Map(vec![("target".into(), "auto".into()), ("outputs".into(), vec!["shared-object"].into())]);
    eva.set("target", "artifacts", &vec![artifact].into())?;
    Ok(eva.text().into())
}

/// A plugin that already works, to start from.
pub fn create(name: &str) -> Result<(), String> {
    if !super::valid(name) {
        return Err(format!("`{name}` can't be the name of a plugin: small letters, numbers, `-` and `_`"));
    }
    let folder = PathBuf::from(name);
    if folder.exists() {
        return Err(format!("{name} already exists"));
    }
    let own = |text: &str| text.replace("PLUGIN_NAME", name);
    for (path, text) in [
        ("src/main.crl", own(include_str!("../../default/plugin/main.crl"))),
        ("target.eva", library_project()?),
        ("Sake", include_str!("../../default/Sake").into()),
        ("core/constexpr.lua", include_str!("../../default/constexpr.lua").into()),
        (".gitignore", include_str!("../../default/default_gitignore").into()),
    ] {
        let path = folder.join(path);
        path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&path, text))
            .map_err(|e| format!("can't write {}: {e}", path.display()))?;
    }
    Ok(())
}
