#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command, versions::FIRST_VERSION_EVER};

use std::{
    cell::RefCell, env, ffi::{CString, c_char}, fs, io::{self, Write}, process::Command as ProcessCommand, rc::Rc, sync::mpsc, thread, time::Instant,
};

use colorize::AnsiColor;

use crate::terminal::parser::{trick, LARCH, LIBC};

use crate::{
    cbinds::Runa, compiler::{charsert, modules::{self, Files}, patterns::concept_fn, symbols::Symbols}, utils::{
        compiler_outputs::CompilerOutputs, eva::{Eva, EvaValue}, sys, uuid,
    },
};

thread_local! {
    pub static BUILD_EXTENSOR: RefCell<String> = RefCell::new(String::new());
}

unsafe extern "C" {
    fn __morgana_build(
        path: *mut c_char,
        target: *mut c_char,
        extensor: *mut c_char,
        sake: *mut c_char,
        extra: *mut c_char,
        output: *mut c_char,
        libs: *mut c_char,
    );
}

/// What Morgana writes when the code comes from the cache.
const CACHED: &str = "morgana: cached";

struct BuildResult {
    owner: String,
    success: bool,
    status: Option<i32>,
    stdout: String,
    stderr: String,
    logs: Vec<String>,
    elapsed: f64,
    /// Morgana had the code of this program already (see `cache.hpp` there).
    cached: bool,
}

/// Samar's `log` lines out of a worker's stderr: they inform, the rest is an error (Samar doesn't
/// look at the status of the commands, a failing tool is seen in stderr). A log starts with
/// `LOG: ` and its other lines with 5 spaces (Samar wraps it).
fn split_logs(stderr: &str) -> (Vec<String>, String) {
    let mut logs: Vec<String> = Vec::new();
    let mut rest = String::new();
    let mut in_log = false;

    for line in stderr.lines() {
        if let Some(msg) = line.strip_prefix("LOG: ") {
            logs.push(msg.trim().to_string());
            in_log = true;
        } else if in_log && line.starts_with("     ") {
            let last = logs.last_mut().unwrap();
            last.push(' ');
            last.push_str(line.trim());
        } else if line.trim().is_empty() {
            in_log = false;
        } else {
            in_log = false;
            rest.push_str(line);
            rest.push('\n');
        }
    }

    (logs, rest)
}

pub fn morgana_worker_entry() -> bool {
    let args: Vec<String> = env::args().collect();

    if args.get(1).map(String::as_str) != Some("--morgana-worker") {
        return false;
    }

    if args.len() < 9 {
        eprintln!("Invalid Morgana worker arguments.");
        std::process::exit(2);
    }

    let path = CString::new(args[2].as_str()).unwrap();
    let target = CString::new(args[3].as_str()).unwrap();
    let extensor = CString::new(args[4].as_str()).unwrap();
    let sake = CString::new(args[5].as_str()).unwrap();
    let extra = CString::new(args[6].as_str()).unwrap();
    let output = CString::new(args[7].as_str()).unwrap();
    let libs = CString::new(args[8].as_str()).unwrap();

    unsafe {
        __morgana_build(
            path.as_ptr() as *mut c_char,
            target.as_ptr() as *mut c_char,
            extensor.as_ptr() as *mut c_char,
            sake.as_ptr() as *mut c_char,
            extra.as_ptr() as *mut c_char,
            output.as_ptr() as *mut c_char,
            libs.as_ptr() as *mut c_char,
        );
    }

    std::process::exit(0);
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildPattern {
    pub arch: String,
    pub os: String,
}

impl BuildPattern {
    pub fn to_string(&self) -> String {
        if self.os.is_empty() {
            self.arch.clone()
        } else {
            format!("{}-{}", self.arch, self.os)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Build {
    Pattern(BuildPattern),
    Auto,
}

fn pattern_from_string(s: String) -> Build {
    if s.contains('-') {
        let (arch, os) = s.rsplit_once('-').unwrap();
        return Build::Pattern(BuildPattern {
            arch: arch.into(),
            os: sys::os_name(os).into(),
        });
    }

    Build::Pattern(BuildPattern {
        arch: s, ..Default::default()
    })
}

fn parse_target(s: String) -> Build {
    if s.eq_ignore_ascii_case("auto") {
        Build::Auto
    } else {
        pattern_from_string(s)
    }
}

/// Microcontrollers of `--larch:<chip>` and their core (a core of `core_arch`). The rest of each
/// chip (memories, board support) is Morgana's: llvm/asmgen.hpp, `find_chip`.
const CHIPS: &[(&str, &str)] = &[
    ("stm32f103", "armv7m"),
    ("stm32f205", "armv7m"),
    ("stm32f405", "armv7em+fp"),
    ("esp32c3", "riscv32imc"),
];

/// The microcontroller of a target that isn't `llvm`: what `-M` says, or the one that the target has.
/// `xtensa_lx7` alone is still the ESP32, as when it was the only name of the Xtensas.
pub fn chip_of(arch: &str, board: Option<&str>) -> String {
    match (arch, board) {
        ("avr_atmega328p", None | Some("arduino")) => "atmega328p",
        ("xtensa_lx6" | "xtensa_lx7", None) => "esp32",
        (a, Some(board)) if a.starts_with("avr") || a.starts_with("xtensa") => board,
        _ => "",
    }
    .into()
}

/// A bare-metal core of `--larch:<core>` (`<arch>[+<ext>...]`, the same for every vendor):
/// Carla's name of its arch, as in constexpr.lua (`armv7em+fp` -> armv7em, `armv8m.main+dsp` ->
/// armv8m, `riscv32imc` -> riscv32). Morgana checks the extensions (llvm/asmgen.hpp, `core_t`).
fn core_arch(spec: &str) -> Option<&'static str> {
    let base = spec.split('+').next().unwrap_or(spec);
    match base {
        "armv6m" => Some("armv6m"),
        "armv7m" => Some("armv7m"),
        "armv7em" => Some("armv7em"),
        "armv8m.base" | "armv8m.main" => Some("armv8m"),
        b if b.starts_with("riscv32e") => Some("riscv32e"),
        b if b.starts_with("riscv32") => Some("riscv32"),
        _ => None,
    }
}

/// The machine that the `llvm` target compiles to: the `--larch` trick (`<arch>-<os>`, a core or a
/// chip), or this one. Morgana checks that LLVM is supported there (llvm/asmgen.hpp, `larch_t`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Larch {
    /// on a core or a chip, the arch of its core
    pub arch: String,
    pub os: String,
    /// a core or a chip: the name Morgana takes after `llvm@`
    pub machine: Option<String>,
    pub chip: Option<String>,
}

impl Larch {
    pub fn from_trick(spec: Option<&str>) -> Larch {
        if let Some(&(chip, core)) = spec.and_then(|s| CHIPS.iter().find(|(c, _)| s.eq_ignore_ascii_case(c))) {
            return Larch {
                arch: core_arch(core).unwrap_or_default().into(),
                os: "no_os".into(),
                machine: Some(chip.into()),
                chip: Some(chip.into()),
            };
        }

        // a core, maybe with its os written (`armv7em+fp-none`)
        if let Some(s) = spec {
            let s = s.to_ascii_lowercase();
            let core = s.strip_suffix("-none").or_else(|| s.strip_suffix("-no_os")).unwrap_or(&s);
            if let Some(arch) = core_arch(core) {
                return Larch { arch: arch.into(), os: "no_os".into(), machine: Some(core.into()), chip: None };
            }
        }

        let (arch, os) = match spec {
            None => (env::consts::ARCH, env::consts::OS),
            Some(s) => s.split_once('-').unwrap_or((s, env::consts::OS)),
        };

        let arch = match arch {
            "arm64" => "aarch64",
            "amd64" => "x86_64",
            other => other,
        };

        Larch { arch: arch.into(), os: os.to_lowercase(), machine: None, chip: None }
    }

    /// `stm32f405`, `armv7em+fp` or `aarch64-linux`: the name Morgana takes after `llvm@`
    pub fn to_string(&self) -> String {
        match &self.machine {
            Some(machine) => machine.clone(),
            None => format!("{}-{}", self.arch, self.os),
        }
    }
}

/// `llvm`: its larch. `llvm-gnu` is the old name of `llvm`.
fn llvm_target(build: &Build) -> Result<bool, String> {
    match build {
        Build::Pattern(BuildPattern { arch, os }) if arch == "llvm" => match os.as_str() {
            "" => Ok(true),
            "gnu" => Err("The `llvm-gnu` target is now just `llvm`: use `-t llvm`, and \
                         `--larch:<arch>-<os>` to choose the machine it compiles to.".into()),
            other => Err(format!("Unknown target `llvm-{other}`: use `-t llvm --larch:<arch>-<os>`.")),
        },
        _ => Ok(false),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibKind {
    Shared,
    Static,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lib {
    pub kind: LibKind,
    pub name: String,
}

impl Lib {
    pub fn parse(s: &str) -> Result<Lib, String> {
        let Some((kind, name)) = s.split_once(':') else {
            return Err(format!("Invalid lib `{s}`: expected `<kind>:<name>`."));
        };

        let kind = match kind {
            "shared" => LibKind::Shared,
            "static" => LibKind::Static,
            other => return Err(format!("Unknown lib kind `{other}` in `{s}`.")),
        };

        if name.is_empty() {
            return Err(format!("Lib `{s}` has an empty name."));
        }

        Ok(Lib { kind, name: name.into() })
    }

    pub fn to_arg(&self) -> String {
        let kind = match self.kind {
            LibKind::Shared => "shared",
            LibKind::Static => "static",
        };
        format!("{kind}:{}", self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactBuild {
    pub target: Build,
    pub outputs: Vec<String>,
    pub libs: Vec<Lib>,
}

fn default_outputs() -> Vec<String> {
    vec!["native-bin".into()]
}

const OUTPUT_FORMATS: [&str; 3] = ["native-bin", "static-archive", "shared-object"];

fn validate_output(output: &str) -> Result<(), String> {
    if OUTPUT_FORMATS.contains(&output) {
        Ok(())
    } else {
        Err(format!("Unknown output format `{output}`."))
    }
}

fn parse_outputs(value: EvaValue, n: usize) -> Result<Vec<String>, String> {
    let EvaValue::List(outputs) = value else {
        return Err(format!("The `outputs` field in artifact {n} must be a list."));
    };

    let mut formats = Vec::new();
    for j in 0..outputs.len() {
        let EvaValue::String(output) = outputs.get(j) else {
            return Err(format!("The {}th output in artifact {n} must be a string.", j + 1));
        };

        validate_output(&output)?;
        formats.push(output);
    }

    if formats.is_empty() {
        return Err(format!("Artifact {n} has no output formats."));
    }

    Ok(formats)
}

/// `native-bin,shared-object` -> ["native-bin", "shared-object"]
fn parse_outputs_arg(s: &str) -> Result<Vec<String>, String> {
    let formats: Vec<String> = s
        .split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(String::from)
        .collect();

    if formats.is_empty() {
        return Err("The `--output-format` flag has no output formats.".into());
    }

    for format in &formats {
        validate_output(format)?;
    }

    Ok(formats)
}

fn parse_libs(value: EvaValue, n: usize) -> Result<Vec<Lib>, String> {
    let EvaValue::List(libs) = value else {
        return Err(format!("The `libs` field in artifact {n} must be a list."));
    };

    let mut out = Vec::new();
    for j in 0..libs.len() {
        let EvaValue::String(lib) = libs.get(j) else {
            return Err(format!("The {}th lib in artifact {n} must be a string.", j + 1));
        };

        out.push(Lib::parse(&lib).map_err(|e| format!("Artifact {n}: {e}"))?);
    }

    Ok(out)
}

/// `shared:foo,static:bar` -> [Lib, Lib]. Empty string = no libs.
fn parse_libs_arg(s: &str) -> Result<Vec<Lib>, String> {
    s.split(',')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| Lib::parse(l).map_err(|e| format!("`--libs` flag: {e}")))
        .collect()
}

/// Is the program for the processor of this machine, and not for all the ones of its architecture?
/// `auto` is, as it is the machine that builds; a target written by its name is for others too.
fn is_native(cpu: Option<&str>, build: &Build, arch: &str) -> Result<bool, String> {
    let possible = arch == "x86_64" && cfg!(target_arch = "x86_64");
    match cpu {
        None => Ok(possible && matches!(build, Build::Auto)),
        Some("baseline") => Ok(false),
        Some("native") if possible => Ok(true),
        Some("native") => Err(format!("`--cpu native` is only for x86_64, in a machine that is one too, and not for `{arch}`.")),
        Some(other) => Err(format!("Unknown cpu: `{other}`. It can be `native` or `baseline`.")),
    }
}

/// The instructions that a program can ask for in a `constexpr`: 1 when its processor is known to have them.
pub fn cpu_features(native: bool) -> (u8, u8) {
    #[cfg(target_arch = "x86_64")]
    if native {
        return (std::is_x86_feature_detected!("avx2") as u8, std::is_x86_feature_detected!("bmi2") as u8);
    }
    let _ = native;
    (0, 0)
}

pub fn build_patterns(eva: &Eva) -> Result<Vec<ArtifactBuild>, String> {
    let EvaValue::List(artifacts) = eva.get("target", "artifacts") else {
        return Err("The `artifacts` field in target.eva must be a list.".into());
    };

    let mut patterns = Vec::new();

    for i in 0..artifacts.len() {
        let n = i + 1;

        let artifact = match artifacts.get(i) {
            EvaValue::String(target) => ArtifactBuild {
                target: parse_target(target),
                outputs: default_outputs(),
                libs: Vec::new(),
            },

            EvaValue::Map(map) => {
                let target = match map.get("target") {
                    EvaValue::String(t) => parse_target(t),
                    EvaValue::Nil => Build::Auto,
                    _ => return Err(format!("The `target` field in artifact {n} must be a string.")),
                };

                let outputs = match map.get("outputs") {
                    EvaValue::Nil => default_outputs(),
                    other => parse_outputs(other, n as usize)?,
                };

                let libs = match map.get("libs") {
                    EvaValue::Nil => Vec::new(),
                    other => parse_libs(other, n as usize)?,
                };

                ArtifactBuild { target, outputs, libs }
            }

            _ => return Err(format!("The {n}th artifact entry must be a string or a map.")),
        };

        patterns.push(artifact);
    }

    Ok(patterns)
}

command_fn!(build(args) {
    mcu:           String = "mcu",
    target:        String = "target",
    constexpr:     String = "constexpr",
    entry:         String = "main",
    libs:          String = "libs",
    output_format: String = "output-format",
    cpu:           String = "cpu",
    @bool morgana_bypass  = "mw",
    @bool no_cache        = "no-cache",
} => {
    let Ok(current_dir) = env::current_dir() else {
        CompilerOutputs::fatal("Can't read the current directory.");
        unreachable!();
    };

    let target_dir = current_dir.join("target");

    if !target_dir.exists() {
        if fs::create_dir_all(&target_dir).is_err() {
            CompilerOutputs::fatal_internal("Can't create target folder.");
        }
    }

    let sake = current_dir.join("Sake");

    if !sake.exists() {
        CompilerOutputs::fatal_internal(
            "Can't reach Samar Eva's addapter file: That file is needed because into it has all compilation rules you are using for your peoject."
        );
    }

    let core = current_dir.join("core");

    if !core.exists() {
        if fs::create_dir_all(&core).is_err() {
            CompilerOutputs::fatal_internal("Can't create core folder.");
        }
    }

    println!(
        "{} Starting compilation proccess.",
        "1/2".yellow().bold()
    );

    let Some(main) = entry else {
        CompilerOutputs::fatal("Unknown entry file");
        unreachable!()
    };

    let files = match Files::load(&main) {
        Ok(files) => Rc::new(files),
        Err(e) => {
            CompilerOutputs::fatal(e);
            unreachable!()
        }
    };

    // Runa has no booleans
    let floats = files.has_floats() as u8;
    let has_wide = files.has_wide();
    let pretty = files.has_pretty() as u8;

    let Some(defines) = constexpr else {
        CompilerOutputs::fatal("Unknown constexpr (defines) file");
        unreachable!()
    };

    Runa::init(defines);

    println!(
        "\u{001B}[1A{} Starting compilation proccess.",
        "2/2".yellow().bold()
    );

    let eva_f = current_dir.join("target.eva");
    let eva = &Eva::open(&eva_f.to_string_lossy());

    let mut artifacts = match build_patterns(eva) {
        Ok(x) => x,
        Err(e) => {
            CompilerOutputs::fatal(e);
            unreachable!()
        }
    };

    if let Some(target) = target {
        for artifact in &mut artifacts {
            artifact.target = parse_target(target.clone());
        }
    }

    if let Some(formats) = output_format {
        let outputs = match parse_outputs_arg(&formats) {
            Ok(x) => x,
            Err(e) => {
                CompilerOutputs::fatal(e);
                unreachable!()
            }
        };

        for artifact in &mut artifacts {
            artifact.outputs = outputs.clone();
        }
    }

    if let Some(libs) = libs {
        let libs = match parse_libs_arg(&libs) {
            Ok(x) => x,
            Err(e) => {
                CompilerOutputs::fatal(e);
                unreachable!()
            }
        };

        for artifact in &mut artifacts {
            artifact.libs = libs.clone();
        }
    }

    let larch = Larch::from_trick(trick(&args, LARCH));
    let use_libc = trick(&args, LIBC).is_some();

    let mut has_llvm = false;
    for artifact in &artifacts {
        match llvm_target(&artifact.target) {
            Ok(is) => has_llvm |= is,
            Err(e) => {
                CompilerOutputs::fatal(e);
                unreachable!()
            }
        }
    }

    if !has_llvm && (trick(&args, LARCH).is_some() || use_libc) {
        println!(
            "{} --larch and --libc are for the `llvm` target, which this build doesn't have (try `-t llvm`).",
            "!".yellow().bold()
        );
    }

    let jobs: Vec<(Build, String, Vec<Lib>)> = artifacts
        .into_iter()
        .flat_map(|artifact| {
            let ArtifactBuild { target, outputs, libs } = artifact;

            outputs.into_iter()
                .map(move |format| (target.clone(), format, libs.clone()))
        })
        .collect();

    // `-t` and `-o` make every artifact the same: build each (target, format, libs) once.
    let mut jobs = jobs;
    let mut seen = Vec::new();
    jobs.retain(|job| {
        if seen.contains(job) {
            return false;
        }
        seen.push(job.clone());
        true
    });

    println!(
        "{} Building {} artifact job(s)",
        "└─".b_grey(),
        jobs.len().to_string().b_yellow()
    );

    let executable = match env::current_exe() {
        Ok(path) => path,
        Err(_) => {
            CompilerOutputs::fatal("Can't locate compiler executable.");
            unreachable!();
        }
    };

    let total_start = Instant::now();
    let total = jobs.len();

    let output_width = jobs
        .iter()
        .map(|(_, output, _)| output.len())
        .max()
        .unwrap_or(0);

    let (tx, rx) = mpsc::channel::<(usize, BuildResult)>();

    let mut threads = Vec::new();
    let mut owners = Vec::new();

    for (index, (build, output_format, libs)) in jobs.iter().enumerate() {
        uuid::restart_names();
        let mut symbols = Symbols::new();
        symbols.push_scope();

        let is_llvm = llvm_target(build).unwrap_or(false);

        // `arch_os`: the folder in target/ and what the user reads; `extensor`: Morgana's name.
        let (extensor, arch_os) = match build {
            _ if is_llvm => (format!("llvm@{}", larch.to_string()), format!("llvm-{}", larch.to_string())),
            Build::Pattern(x) => (x.to_string(), x.to_string()),
            Build::Auto => {
                let (arch, os) = sys::get(build);
                (format!("{arch}-{os}"), format!("{arch}-{os}"))
            }
        };
        let native = match is_native(cpu.as_deref(), build, extensor.split('-').next().unwrap_or("")) {
            Ok(native) => native,
            Err(e) => {
                CompilerOutputs::fatal(e);
                unreachable!()
            }
        };
        let (avx2, bmi2) = cpu_features(native);
        let wide = (has_wide && charsert::int_limit(&extensor) >= 2048) as u8;

        // Runa: `arch` is the extensor's (llvm), `larch` the machine of llvm (on a core or a chip, the
        // arch of the core) and `chip` the microcontroller ('' elsewhere, a bare core included).
        match build {
            _ if is_llvm => {
                let libc = if larch.os == "linux" && use_libc { "gnu" } else { "none" };
                Runa::starts(format!(
                    "local arch, os, libc, larch, chip, floats, wide, pretty, avx2, bmi2 = 'llvm', '{}', '{libc}', '{}', '{}', {floats}, {wide}, {pretty}, {avx2}, {bmi2}",
                    larch.os, larch.arch, larch.chip.clone().unwrap_or_default()
                ));
            }

            Build::Pattern(x) => {
                let BuildPattern { arch, os } = x;

                Runa::starts(format!(
                    "local arch, os, libc, larch, chip, floats, wide, pretty, avx2, bmi2 = '{arch}', '{}', '{0}', '', '{}', {floats}, {wide}, {pretty}, {avx2}, {bmi2}",
                    if os.is_empty() {
                        String::from("none")
                    } else {
                        os.clone()
                    },
                    chip_of(arch, mcu.as_deref())
                ));
            }

            Build::Auto => {
                let (arch, os) = sys::get(build);

                Runa::starts(format!(
                    "local arch, os, larch, chip, floats, wide, pretty, avx2, bmi2 = '{arch}', '{}', '', '', {floats}, {wide}, {pretty}, {avx2}, {bmi2}",
                    if os.is_empty() {
                        String::from("none")
                    } else {
                        os.clone()
                    }
                ));
            }
        };

        let target_name = arch_os.clone();
        BUILD_EXTENSOR.with(|t| *t.borrow_mut() = extensor.clone());

        charsert::append(&mut symbols);

        let padded_output = format!(
            "{output_format:<output_width$}"
        );

        let owner = format!(
            "{arch_os}  {}",
            padded_output.b_cyan()
        );

        let build_target = target_dir
            .join(&arch_os)
            .join(output_format);

        if fs::create_dir_all(&build_target).is_err() {
            CompilerOutputs::fatal_internal(
                "Can't create architecture target folder."
            );
        }

        let nodes = modules::parse(files.clone(), &mut symbols);

        let code = concept_fn::program(nodes, &mut symbols);

        let temp_file = format!("out.{}.morg", uuid::gen_hex(265));
        let morgana_temp = env::temp_dir().join(temp_file);

        if fs::write(&morgana_temp, code).is_err() {
            CompilerOutputs::fatal(
                "Can't write temporary Morgana file."
            );
        }

        let owner = owner.clone();
        let extensor = extensor.clone();
        let output_format = output_format.clone();
        let worker = executable.clone();
        let build_target = build_target.clone();
        let sake = sake.clone();
        let cache = if no_cache { Default::default() } else { target_dir.join(".cache") };

        let libs_arg = libs
            .iter()
            .map(Lib::to_arg)
            .collect::<Vec<_>>()
            .join(",");

        // llvm: `;`-separated keys (llvm/asmgen.hpp, `extra_key`); the others: the board.
        let extra = if is_llvm {
            format!("libc={}", if use_libc { "auto" } else { "off" })
        } else if native {
            "cpu=native".into()
        } else if let Some(m) = &mcu {
            m.clone()
        } else if build_target.components().any(|c| c.as_os_str().to_string_lossy().starts_with("avr_")) {
            "arduino".into() // the only board of the Sake for it
        } else {
            "".into()
        };

        owners.push(owner.clone());

        println!(
            "{} {}  {}",
            "#".yellow().bold(),
            target_name.clone().b_grey().bold(),
            output_format.clone().b_cyan()
        );

        let _ = io::stdout().flush();

        let tx = tx.clone();

        threads.push(thread::spawn(move || {
            let start = Instant::now();

            let output = ProcessCommand::new(worker)
                .arg("--morgana-worker")
                .arg(&morgana_temp)
                .arg(&build_target)
                .arg(&extensor)
                .arg(&sake)
                .arg(&extra)
                .arg(&output_format)
                .arg(&libs_arg)
                .env("CARLA_CACHE", &cache)
                .output();

            let _ = fs::remove_file(&morgana_temp);

            let elapsed = start.elapsed().as_secs_f64();

            let result = match output {
                Ok(output) => {
                    let stdout = String::from_utf8_lossy(
                        &output.stdout
                    ).into_owned();
                    let cached = stdout.contains(CACHED);
                    let stdout = stdout.replace(CACHED, "").trim_start().to_string();

                    let stderr = String::from_utf8_lossy(
                        &output.stderr
                    ).into_owned();
                    let (logs, stderr) = split_logs(&stderr);

                    let status = output.status.code();
                    let success = status == Some(0) && stderr.is_empty();

                    BuildResult {
                        owner,
                        success,
                        status,
                        stdout,
                        stderr,
                        logs,
                        elapsed,
                        cached,
                    }
                }

                Err(error) => BuildResult {
                    owner,
                    success: false,
                    status: None,
                    stdout: String::new(),
                    stderr: format!(
                        "Failed to start Morgana worker: {error}"
                    ),
                    logs: Vec::new(),
                    elapsed,
                    cached: false,
                },
            };

            let _ = tx.send((index, result));
        }));
    }

    drop(tx);

    let mut completed = vec![false; total];
    let mut failed = Vec::new();
    let mut logs: Vec<(String, String)> = Vec::new();

    while let Ok((index, result)) = rx.recv() {
        completed[index] = true;

        print!("\x1b[s");
        print!("\x1b[{}A", total - index);
        print!("\r\x1b[2K");

        if result.success {
            print!(
                "{} {}  {}{}",
                "✔️".b_green(),
                result.owner,
                format!("{:.3}s", result.elapsed).blue(),
                if result.cached { " (cache)" } else { "" }
            );
        } else {
            print!(
                "{} {}  {}",
                "x".b_red(),
                result.owner,
                format!("{:.3}s", result.elapsed).blue()
            );
        }

        print!("\x1b[u");

        let _ = io::stdout().flush();

        for log in &result.logs {
            logs.push((result.owner.clone(), log.clone()));
        }

        if !result.success {
            failed.push(result);
        }
    }

    for handle in threads {
        let _ = handle.join();
    }

    for (index, owner) in owners.into_iter().enumerate() {
        if !completed[index] {
            print!("\x1b[s");
            print!("\x1b[{}A", total - index);
            print!("\r\x1b[2K");

            print!("{} {}", "x".b_red(), owner);

            print!("\x1b[u");

            let _ = io::stdout().flush();

            failed.push(BuildResult {
                owner,
                success: false,
                status: None,
                stdout: String::new(),
                stderr: "Build thread panicked.".to_string(),
                logs: Vec::new(),
                elapsed: 0.0,
                cached: false,
            });
        }
    }

    let total_elapsed = total_start.elapsed().as_secs_f64();

    println!(
        "Total compilation time: {}",
        format!("{:.3}s", total_elapsed).b_green()
    );

    for (owner, log) in &logs {
        println!("{} {}  {}", "samar".b_magenta().bold(), owner, log.clone().grey().bold());
    }

    Runa::deinit();

    if !failed.is_empty() {
        println!();

        for error in &failed {
            println!(
                "\n{}",
                ["Comptime error when build ", &error.owner]
                    .concat()
                    .yellow()
                    .bold()
            );

            if error.stdout.is_empty() && error.stderr.is_empty() {
                println!(
                    "{}",
                    "Morgana terminated without output.".grey().bold()
                );
                continue;
            }

            if error.status.unwrap_or(14) == 14
                && !error.stdout.is_empty()
            {
                println!(
                    "{}: {}",
                    "stdout".grey().bold(),
                    error.stdout
                );
            }

            if !error.stderr.is_empty() {
                println!(
                    "{}: {}",
                    "stderr".grey().bold(),
                    error.stderr
                );
            }
        }

        println!();

        CompilerOutputs::fatal("One or more builds failed.");
    }
});

pub const BUILD: Command = command! {
    name: "build",
    description: "Compile your project",
    since: FIRST_VERSION_EVER,
    example: "carla build -t xtensa_lx6 -M esp32 -o native-bin",
    flags: {
        Evaluated("constexpr", "C") => "Lua Defines file",
        Evaluated("main", "m") => "Entrypoint file",

        Evaluated("mcu", "M") => "Board name",
        Evaluated("target", "t") => "Output architecture/os",
        Evaluated("output-format", "o") => "Output formats, comma separated (overrides target.eva)",
        Evaluated("libs", "l") => "Libs as <kind>:<name>, comma separated (overrides target.eva)",
        Boolean("no-cache", "N") => "Make all of the code again, without target/.cache",
        Evaluated("cpu", "c") => "native: all that this processor has. baseline: runs in any x86_64",
    },
    function: build,
};
