//! `carla run`: builds, and runs what was built in the way of its target.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command as Process, exit},
};

use colorize::AnsiColor;

#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command};
use crate::{
    commands::build::{self, Build, Larch},
    terminal::{menu::{self, Answer}, parser::{LARCH, LIBC, positionals, trick}},
    utils::{browser, compiler_outputs::CompilerOutputs, eva::Eva, sys},
};

/// It asks for the target in the first of each `TURNS` runs.
const TURNS: usize = 3;

const WEB: &str = "wasm64-web";

/// What was chosen, and how many times it ran: `target/.run`.
struct Memory {
    runs: usize,
    target: String,
}

impl Memory {
    fn read(at: &Path) -> Option<Self> {
        let text = fs::read_to_string(at).ok()?;
        let (runs, target) = text.trim().split_once(' ')?;
        Some(Memory { runs: runs.parse().ok()?, target: target.into() })
    }

    fn write(&self, at: &Path) {
        let _ = at.parent().map(fs::create_dir_all);
        let _ = fs::write(at, format!("{} {}\n", self.runs, self.target));
    }
}

fn this_machine() -> String {
    let (arch, os) = sys::get(&Build::Auto);
    format!("{arch}-{os}")
}

fn name_of(build: &Build) -> String {
    match build {
        Build::Auto => this_machine(),
        Build::Pattern(pattern) => pattern.to_string(),
    }
}

/// The ones of target.eva, this machine, and the web.
fn targets(declared: &[build::ArtifactBuild]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for name in declared.iter().map(|a| name_of(&a.target)).chain([this_machine(), WEB.into()]) {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all
}

fn shown(target: &str) -> String {
    let what = match target {
        WEB => "in the browser",
        _ if target == this_machine() => "this machine",
        _ if is_board(target) => "a board, with `carla upload`",
        _ => "",
    };
    if what.is_empty() { target.into() } else { format!("{target:<16} {what}") }
}

fn is_board(target: &str) -> bool {
    target.starts_with("avr") || target.starts_with("xtensa")
}

/// The first program of `names` that is installed.
fn installed(names: &[String]) -> Option<String> {
    let paths = env::var_os("PATH")?;
    names.iter().find(|name| env::split_paths(&paths).any(|folder| folder.join(name).is_file())).cloned()
}

/// Who runs a program of another machine, if it isn't this one.
fn runner(arch: &str, os: &str) -> Result<Option<String>, String> {
    let (here_arch, here_os) = sys::get(&Build::Auto);
    if os == here_os && arch == here_arch {
        return Ok(None);
    }
    if os == here_os && os == "linux" {
        let names = [format!("qemu-{arch}"), format!("qemu-{arch}-static")];
        return installed(&names).map(Some).ok_or(format!("a program of {arch}-{os} runs here with `qemu-{arch}`, that isn't installed"));
    }
    if os == "windows" && arch == here_arch {
        return installed(&["wine".into()]).map(Some).ok_or("a program of Windows runs here with `wine`, that isn't installed".into());
    }
    Err(format!("a program of {arch}-{os} doesn't run in this machine, but it's built"))
}

/// It takes the place of `carla`, so the Ctrl+C, the input and the code of the end are of the program.
fn become_it(mut program: Process) -> ! {
    #[cfg(unix)]
    let error = std::os::unix::process::CommandExt::exec(&mut program);
    #[cfg(not(unix))]
    let error = match program.status() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => e,
    };
    CompilerOutputs::fatal(format!("Can't run {}: {error}", program.get_program().to_string_lossy()));
    unreachable!()
}

fn fail(text: impl ToString) -> ! {
    CompilerOutputs::fatal(text);
    unreachable!()
}

command_fn!(run(args) {
    target:    String = "target",
    main:      String = "main",
    constexpr: String = "constexpr",
    libs:      String = "libs",
    mcu:       String = "mcu",
    cpu:       String = "cpu",
    @bool ask      = "ask",
    @bool no_cache = "no-cache",
} => {
    let eva = match Eva::try_open("target.eva") {
        Ok(eva) => eva,
        Err(e) => fail(format!("There is no project here ({e}). `carla init` makes one.")),
    };
    let declared = build::build_patterns(&eva).unwrap_or_else(|e| fail(e));
    let options = targets(&declared);

    let chosen = match target {
        // who says it isn't asked, and the turns stay as they were
        Some(target) => if target == "auto" { this_machine() } else { target },
        None => {
            let file = PathBuf::from("target").join(".run");
            let mut memory = Memory::read(&file)
                .filter(|m| options.contains(&m.target))
                .unwrap_or(Memory { runs: 0, target: options[0].clone() });
            if ask {
                memory.runs = 0;
            }
            if memory.runs % TURNS == 0 {
                let names: Vec<_> = options.iter().map(|t| shown(t)).collect();
                let last = options.iter().position(|t| *t == memory.target).unwrap_or(0);
                match menu::choose("Where does it run?", &names, last) {
                    Answer::Chosen(i) => memory.target = options[i].clone(),
                    Answer::Cancelled => exit(130),
                    Answer::Nobody => {}
                }
            }
            memory.runs = memory.runs % TURNS + 1;
            memory.write(&file);
            let left = TURNS - memory.runs;
            println!("{}", match left {
                0 => format!("{}, and the next run asks again", memory.target),
                _ => format!("{}, for {left} more run{} (`carla run --ask` to change)", memory.target, if left == 1 { "" } else { "s" }),
            }.grey());
            memory.target
        }
    };

    let carla = env::current_exe().unwrap_or_else(|e| fail(format!("Can't locate the compiler: {e}")));
    let mut build = Process::new(&carla);
    build.args(["build", "-t", &chosen, "-o", "native-bin"]);

    // `-t` makes all the artifacts be this one: its libs, and not the ones of the others
    let own = declared.iter().find(|a| name_of(&a.target) == chosen).filter(|a| !a.libs.is_empty())
        .map(|a| a.libs.iter().map(|l| l.to_arg()).collect::<Vec<_>>().join(","));
    for (flag, value) in [("--main", main), ("--constexpr", constexpr), ("--libs", own.or(libs)), ("--mcu", mcu), ("--cpu", cpu)] {
        if let Some(value) = value {
            build.arg(format!("{flag}={value}"));
        }
    }
    if no_cache {
        build.arg("--no-cache");
    }
    if let Some(larch) = trick(&args, LARCH) {
        build.arg(format!("--{LARCH}:{larch}"));
    }
    if trick(&args, LIBC).is_some() {
        build.arg(format!("--{LIBC}"));
    }
    build.args(env::args().skip(1).take_while(|a| a != "--").filter(|a| a.starts_with("--platform:")));

    match build.status() {
        Ok(status) if status.success() => {}
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => fail(format!("Can't build: {e}")),
    }
    println!();

    let (folder, arch, os) = if chosen == "llvm" {
        let larch = Larch::from_trick(trick(&args, LARCH));
        (format!("llvm-{}", larch.to_string()), larch.arch.clone(), larch.os.clone())
    } else {
        let (arch, os) = chosen.split_once('-').unwrap_or((&chosen, ""));
        (chosen.clone(), arch.to_string(), os.to_string())
    };
    let folder = PathBuf::from("target").join(&folder).join("native-bin");

    if chosen == WEB {
        let page = folder.join("index.html");
        let page = page.canonicalize().unwrap_or_else(|_| fail(format!("there is no {}", page.display())));
        println!("{} {}", "open".green().bold(), page.display());
        if !browser::open(&page.to_string_lossy()) {
            CompilerOutputs::log("No browser was found: open the file above in one.");
        }
        return;
    }

    if is_board(&chosen) || os.is_empty() || os == "none" {
        let mut upload = Process::new(&carla);
        upload.arg("upload");
        match trick(&args, LARCH) {
            Some(larch) if chosen == "llvm" => upload.arg(format!("--{LARCH}:{larch}")),
            _ => upload.args(["-t", &chosen]),
        };
        become_it(upload);
    }

    let binary = ["bin", "bin.exe"].iter().map(|name| folder.join(name)).find(|path| path.is_file())
        .unwrap_or_else(|| fail(format!("there is no program in {}", folder.display())));
    let binary = binary.canonicalize().unwrap_or(binary);
    let mut program = match runner(&arch, &os).unwrap_or_else(|e| fail(e)) {
        None => Process::new(&binary),
        Some(with) => {
            let mut program = Process::new(with);
            program.arg(&binary);
            program
        }
    };
    program.args(positionals(&args));
    become_it(program);
});

pub const RUN: Command = command! {
    name: "run",
    description: "Build your project and run it. It asks where in one of each 3 runs",
    since: "27.0",
    example: "carla run -t wasm64-web    carla run -- what the program gets",
    flags: {
        Evaluated("target", "t") => "Run in this one, and don't ask",
        Boolean("ask", "a") => "Ask for the target now",
        Evaluated("main", "m") => "Entrypoint file",
        Evaluated("constexpr", "C") => "Lua Defines file",
        Evaluated("libs", "l") => "Libs as <kind>:<name>, comma separated",
        Evaluated("mcu", "M") => "Board name",
        Evaluated("cpu", "c") => "native or baseline",
        Boolean("no-cache", "N") => "Make all of the code again",
    },
    function: run,
};
