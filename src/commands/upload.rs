//! `carla upload`: writes what `carla build` made in a microcontroller.
//!
//! Nothing here is a list of chips: any name is good. The family of the chip, that its name says, only
//! chooses which tools are tried, and a chip of no known family takes the ones that work with any probe.
//!
//! Who writes it isn't chosen here either: each tool is a namespace of the Sake, `flash::<tool>`, with
//! a `runner upload`. The first one that is installed is used. `--tool` takes another, and a project can
//! have its own in its Sake; the one that has the name of the chip, `flash::<chip>`, comes before all.

use std::{
    env,
    ffi::{CString, c_char, c_void},
    fs,
    path::{Path, PathBuf},
    process,
};

use colorize::AnsiColor;

use crate::utils::{compiler_outputs::CompilerOutputs, uuid};
#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command, terminal::parser::{LARCH, trick}, versions::FIRST_VERSION_EVER};

unsafe extern "C" {
    fn __samar_load(file: *mut c_char) -> *mut c_void;
    fn __samar_push_arg(state: *mut c_void, name: *mut c_char, value: *mut c_char);
    fn __samar_call_runner(state: *mut c_void, runner: *mut c_char);
}

/// What a tool writes
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    Elf,
    Hex,
    Bin,
    /// The build of the ESP-IDF
    Idf,
}

struct Tool {
    /// `flash::<name>` in the Sake
    name: &'static str,
    /// It's there when one of these is in the PATH
    programs: &'static [&'static str],
    /// It talks by a serial port
    serial: bool,
    needs: Needs,
}

const fn tool(name: &'static str, programs: &'static [&'static str], serial: bool, needs: Needs) -> Tool {
    Tool { name, programs, serial, needs }
}

const AVRDUDE: Tool = tool("avrdude", &["avrdude"], true, Needs::Hex);
const ESPTOOL: Tool = tool("esptool", &["esptool", "esptool.py"], true, Needs::Idf);
const ESPFLASH: Tool = tool("espflash", &["espflash"], true, Needs::Idf);
/// With any probe, and for any chip that they know
const PROBE_RS: Tool = tool("probe_rs", &["probe-rs"], false, Needs::Elf);
const OPENOCD: Tool = tool("openocd", &["openocd"], false, Needs::Elf);
const PYOCD: Tool = tool("pyocd", &["pyocd"], false, Needs::Elf);
/// The STM32. The last two need no probe: they talk to the bootloader that the chip has from the factory.
const ST_FLASH: Tool = tool("st_flash", &["st-flash"], false, Needs::Bin);
const DFU_UTIL: Tool = tool("dfu_util", &["dfu-util"], false, Needs::Bin);
const STM32FLASH: Tool = tool("stm32flash", &["stm32flash"], true, Needs::Bin);

struct Chip {
    /// In lower case, as in `flash::<name>`
    name: String,
    tools: Vec<Tool>,
    baudrate: &'static str,
    /// How the makers of the tools call it, and its family in OpenOCD
    part: String,
    family: String,
    /// Where a .bin goes, when it's known
    address: &'static str,
}

impl Chip {
    /// All that is known of a chip comes from its name, which is written as the maker does or not.
    fn named(written: &str) -> Chip {
        let name = written.to_ascii_lowercase();
        let chip = |tools, baudrate, part: String, family: String, address| Chip {
            name: name.clone(),
            tools,
            baudrate,
            part,
            family,
            address,
        };

        if name.starts_with("atmega") || name.starts_with("attiny") || name.starts_with("atxmega") || name.starts_with("avr") {
            return chip(vec![AVRDUDE], "115200", name.clone(), "avr".into(), "");
        }
        if name.starts_with("esp32") || name.starts_with("esp8266") {
            return chip(vec![ESPTOOL, ESPFLASH], "460800", name.clone(), name.clone(), "");
        }
        if let Some(line) = name.strip_prefix("stm32").filter(|l| l.len() >= 2 && l.is_ascii()) {
            // the F1 have no USB in their bootloader, but for these two
            let usb = !line.starts_with("f1") || line.starts_with("f105") || line.starts_with("f107");
            let mut tools = vec![PROBE_RS, OPENOCD, PYOCD, ST_FLASH];
            if usb {
                tools.push(DFU_UTIL);
            }
            tools.push(STM32FLASH);
            // the ones that Morgana builds for have the memory of these
            let part = match name.as_str() {
                "stm32f103" => "STM32F103C8".into(),
                "stm32f205" => "STM32F205RG".into(),
                "stm32f405" => "STM32F405RG".into(),
                _ => name.to_ascii_uppercase(),
            };
            // OpenOCD's stm32l0.cfg and stm32l1.cfg have no `x`
            let x = if matches!(&line[..2], "l0" | "l1") { "" } else { "x" };
            return chip(tools, "115200", part, format!("stm32{}{x}", &line[..2]), "0x08000000");
        }
        // nrf52840_xxAA is of nrf52.cfg; most of the others have a file with their name
        let family = match name.get(..5) {
            Some(nrf @ ("nrf51" | "nrf52")) => nrf.to_string(),
            _ => name.clone(),
        };
        chip(vec![PROBE_RS, OPENOCD, PYOCD], "115200", written.to_string(), family, "")
    }

    /// The name that its own tool has in the Sake
    fn own_tool(&self) -> String {
        self.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
    }
}

/// The ones that the list shows without `-m`: one of each family
const EXAMPLES: &[(&str, &str)] =
    &[("AVR", "atmega328p"), ("ESP32", "esp32"), ("STM32", "stm32f405"), ("any other chip", "other")];

/// The program, in each form that there is of it ("" when there isn't)
#[derive(Default)]
struct Program {
    elf: String,
    hex: String,
    bin: String,
    idf: String,
}

impl Program {
    fn has(&self, what: Needs) -> bool {
        !match what {
            Needs::Elf => &self.elf,
            Needs::Hex => &self.hex,
            Needs::Bin => &self.bin,
            Needs::Idf => &self.idf,
        }
        .is_empty()
    }

    fn is_empty(&self) -> bool {
        ![Needs::Elf, Needs::Hex, Needs::Bin, Needs::Idf].iter().any(|n| self.has(*n))
    }

    /// What `carla build` left in a folder
    fn built(folder: &Path) -> Program {
        let first = |names: &[&str]| {
            let found = names.iter().map(|n| folder.join(n)).find(|p| p.is_file());
            found.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let idf = folder.join("carla-idf/build");
        Program {
            elf: first(&["avr.elf", "firmware.elf", "carla-idf/build/carla-idf.elf", "carla-idf/build/carla.elf"]),
            hex: first(&["avr.hex", "firmware.hex"]),
            bin: first(&["firmware.bin", "flash.bin"]),
            idf: if idf.join("flash_args").is_file() { idf.to_string_lossy().into_owned() } else { String::new() },
        }
    }

    /// `--file`: a program that was linked out of here, or the `build` of an ESP-IDF project
    fn given(file: &str) -> Program {
        let Ok(path) = fs::canonicalize(file) else { fail(format!("there is no {file}")) };
        let text = path.to_string_lossy().into_owned();
        if path.is_dir() {
            if !path.join("flash_args").is_file() {
                fail(format!("{file} is a folder, and not the `build` of an ESP-IDF project: it has no `flash_args`"));
            }
            let elf = fs::read_dir(&path).into_iter().flatten().flatten().map(|e| e.path());
            let elf = elf.filter(|p| p.extension().is_some_and(|x| x == "elf")).min();
            return Program {
                idf: text,
                elf: elf.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
                ..Program::default()
            };
        }
        match path.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).as_deref() {
            Some("hex" | "ihex") => Program { hex: text, ..Program::default() },
            Some("bin") => Program { bin: text, ..Program::default() },
            _ => Program { elf: text, ..Program::default() },
        }
    }
}

fn fail(text: impl ToString) -> ! {
    CompilerOutputs::fatal(text);
    unreachable!()
}

fn installed(program: &str) -> bool {
    let names = if cfg!(windows) {
        vec![format!("{program}.exe"), format!("{program}.bat"), format!("{program}.cmd")]
    } else {
        vec![program.to_string()]
    };
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| names.iter().any(|n| dir.join(n).is_file())))
}

/// The serial ports that a board can be in. The ones of the USB, and not the ones that a PC has inside.
fn serial_ports() -> Vec<String> {
    if cfg!(windows) {
        let out = process::Command::new("reg").args(["query", r"HKLM\HARDWARE\DEVICEMAP\SERIALCOMM"]).output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        return text.split_whitespace().filter(|w| w.starts_with("COM")).map(String::from).collect();
    }
    let names: &[&str] = match env::consts::OS {
        "linux" | "android" => &["ttyUSB", "ttyACM"],
        "macos" => &["cu.usb", "cu.wchusb", "cu.SLAB"],
        "netbsd" => &["dtyU"],
        _ => &["cuaU", "ttyU"],
    };
    let mut ports: Vec<String> = fs::read_dir("/dev")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| names.iter().any(|p| n.starts_with(p)))
        .map(|n| format!("/dev/{n}"))
        .collect();
    ports.sort();
    ports
}

/// What the board says of itself, in Linux: `usb-Arduino__www.arduino.cc__0043_7523...`
fn port_label(port: &str) -> Option<String> {
    let real = fs::canonicalize(port).ok()?;
    fs::read_dir("/dev/serial/by-id")
        .ok()?
        .flatten()
        .find(|e| fs::canonicalize(e.path()).is_ok_and(|p| p == real))
        .map(|e| e.file_name().to_string_lossy().into_owned())
}

fn describe_ports(ports: &[String]) -> String {
    ports
        .iter()
        .map(|p| match port_label(p) {
            Some(label) => format!("\n  {p}  {}", label.grey()),
            None => format!("\n  {p}"),
        })
        .collect()
}

/// The chip that a folder of target/ is for, or `None` when it's the one of a PC.
fn chip_of(name: &str, folder: &Path) -> Option<String> {
    if let Some(chip) = name.strip_prefix("llvm-") {
        // `<arch>-<os>` is a PC
        return (!chip.contains('-')).then(|| chip.to_string());
    }
    if let Some(chip) = name.strip_prefix("avr_") {
        return Some(chip.into());
    }
    if !name.starts_with("xtensa") {
        return None;
    }
    // the ESP-IDF knows which one it was built for
    let config = fs::read_to_string(folder.join("carla-idf/sdkconfig")).unwrap_or_default();
    config
        .lines()
        .find_map(|l| l.strip_prefix("CONFIG_IDF_TARGET="))
        .map(|v| v.trim_matches('"').to_string())
        .or(Some("esp32".into()))
}

/// `-m`: a chip, or the name of a board
fn asked_chip(name: &str) -> String {
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric()) || !name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.+".contains(c)) {
        fail(format!("`{name}` isn't the name of a chip"));
    }
    if name == "arduino" { "atmega328p".into() } else { name.into() }
}

/// The folder with the program, and its chip.
fn built(target: Option<String>) -> (PathBuf, String) {
    let all = env::current_dir().unwrap_or_default().join("target");
    let of = |name: &str| {
        let folder = all.join(name).join("native-bin");
        let chip = folder.is_dir().then(|| chip_of(name, &folder)).flatten();
        chip.map(|chip| (folder, chip))
    };
    if let Some(name) = target {
        return of(&name).unwrap_or_else(|| {
            fail(format!("there is nothing to upload in target/{name}: build it first, with `native-bin`"))
        });
    }

    let mut found: Vec<(String, (PathBuf, String))> = fs::read_dir(&all)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            of(&name).map(|x| (name, x))
        })
        .collect();
    match found.len() {
        0 => fail("there is nothing to upload: no microcontroller in target/. Build it first, e.g. `carla build -t avr_atmega328p`"),
        1 => found.remove(0).1,
        _ => {
            found.sort();
            let names: Vec<_> = found.iter().map(|(n, _)| format!("\n  -t {n}")).collect();
            fail(format!("there are programs of more than one microcontroller in target/. Which one?{}", names.concat()))
        }
    }
}

/// The names of `flash::<tool>` that the Sake of the project has written in it.
fn own_tools(sake: &Path) -> Vec<String> {
    let text = fs::read_to_string(sake).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let l = l.strip_prefix("override ").unwrap_or(l).trim_start();
            let name: String = l.strip_prefix("flash::")?.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

fn list(chip: Option<String>, own: &[String]) {
    let chips: Vec<(String, Chip)> = match chip {
        Some(name) => vec![(name.clone(), Chip::named(&name))],
        None => EXAMPLES.iter().map(|(title, name)| (title.to_string(), Chip::named(name))).collect(),
    };
    for (title, chip) in &chips {
        println!("{}", title.clone().bold());
        for t in &chip.tools {
            let mark = if t.programs.iter().any(|p| installed(p)) { "installed".green() } else { "not installed".grey() };
            println!("  --tool {:<11} {mark}", t.name);
        }
    }
    if !own.is_empty() {
        println!("{}", "of this project (Sake)".bold());
        own.iter().for_each(|t| println!("  --tool {t}"));
    }
    let ports = serial_ports();
    let found = if ports.is_empty() { "\n  none".to_string() } else { describe_ports(&ports) };
    println!("{}{found}", "serial ports".bold());
}

/// The port that was asked for, or the only one that there is.
fn port(asked: Option<String>) -> String {
    let port = asked.unwrap_or_else(|| {
        let mut ports = serial_ports();
        match ports.len() {
            0 => fail("no board was found in a serial port. Is its cable plugged in, and is it one with data? With `-d`, you say the port"),
            1 => ports.remove(0),
            _ => fail(format!("there is more than one serial port. Which one, with `-d`?{}", describe_ports(&ports))),
        }
    });
    if !Path::new(&port).exists() && !cfg!(windows) {
        fail(format!("there is no {port}"));
    }
    // asked to the system, without opening it: that resets some boards
    #[cfg(unix)]
    {
        let path = CString::new(port.as_str()).unwrap_or_default();
        if unsafe { libc::access(path.as_ptr(), libc::R_OK | libc::W_OK) } != 0 {
            fail(format!(
                "you can't open {port}: your user isn't in the group of the serial ports. In most Linux it's `sudo usermod -aG \
                 dialout $USER` (`uucp` in Arch), and then log in again"
            ));
        }
    }
    port
}

command_fn!(upload(args) {
    target:     String = "target",
    baudrate:   String = "baudrate",
    device:     String = "device",
    mcu:        String = "mcu",
    tool:       String = "tool",
    programmer: String = "programmer",
    file:       String = "file",
    @bool only_list = "list",
} => {
    let sake = env::current_dir().unwrap_or_default().join("Sake");
    let own = own_tools(&sake);

    // `-t llvm --larch:stm32f103`, as in the build
    let target = match (target.as_deref(), trick(&args, LARCH)) {
        (Some("llvm") | None, Some(larch)) => Some(format!("llvm-{larch}")),
        _ => target,
    };
    let asked = mcu.as_deref().map(asked_chip);
    if only_list {
        list(asked, &own);
        return;
    }
    if !sake.exists() {
        fail("there is no Sake here: `carla upload` runs in the folder of the project");
    }

    let (program, chip) = match file {
        Some(file) => {
            let Some(name) = asked else {
                fail("with `--file`, `-m` says which chip it's for, e.g. `-m stm32g431cb`");
            };
            (Program::given(&file), Chip::named(&name))
        }
        None => {
            let (folder, name) = built(target);
            let program = Program::built(&folder);
            if program.is_empty() {
                fail(format!("there is no program in {}: build it again", folder.display()));
            }
            // `-m stm32f103cb` is a stm32f103, and says more of it
            let name = match asked {
                Some(full) if full.to_ascii_lowercase().starts_with(&name) && name.starts_with("stm32") => full,
                Some(other) if !other.eq_ignore_ascii_case(&name) => {
                    fail(format!("what is built is for the {name}, not for the {other}"))
                }
                _ => name,
            };
            (program, Chip::named(&name))
        }
    };

    let there = |t: &Tool| t.programs.iter().any(|p| installed(p));
    let tool = tool.map(|t| t.replace('-', "_")).or_else(|| Some(chip.own_tool()).filter(|t| own.contains(t)));
    let (tool, serial) = match &tool {
        Some(name) => match chip.tools.iter().find(|t| t.name == name) {
            // one that the project changed with `override` can take another file
            Some(t) if program.has(t.needs) || own.contains(name) => (t.name.to_string(), t.serial),
            Some(t) => fail(format!("{} writes {}, and there isn't one", t.programs[0], match t.needs {
                Needs::Elf => "a .elf",
                Needs::Hex => "a .hex",
                Needs::Bin => "a .bin",
                Needs::Idf => "the build of an ESP-IDF project",
            })),
            None if own.contains(name) => (name.clone(), false),
            None if name == "copy" && program.has(Needs::Bin) => (name.clone(), false),
            None if name == "copy" => fail("`copy` takes a .bin, and there isn't one"),
            None => {
                let mut names: Vec<_> = chip.tools.iter().map(|t| t.name.to_string()).collect();
                names.extend(own);
                fail(format!(
                    "`{name}` doesn't write in the {}. It can be {}, or one that the Sake of the project has as `flash::{name}`",
                    chip.name,
                    names.join(", ")
                ));
            }
        },
        None => match chip.tools.iter().find(|t| program.has(t.needs) && there(t)) {
            Some(t) => (t.name.to_string(), t.serial),
            None => {
                let names: Vec<_> = chip.tools.iter().filter(|t| program.has(t.needs)).map(|t| t.programs[0]).collect();
                let own = format!("the Sake of the project can have its own way, as `flash::{}`", chip.own_tool());
                if names.is_empty() {
                    fail(format!("no tool writes this kind of file in the {}, but {own}", chip.name));
                }
                fail(format!(
                    "no program that writes in the {} is installed. Any of these does it: {}. Or {own}",
                    chip.name,
                    names.join(", ")
                ));
            }
        },
    };

    // a programmer of USB (`usbasp`) in the place of the bootloader has no serial port
    let by_bootloader = programmer.as_deref().is_none_or(|p| matches!(p, "arduino" | "urclock"));
    let device = match device {
        None if tool == "avrdude" && !by_bootloader => "usb".to_string(),
        asked if serial => port(asked),
        asked => asked.unwrap_or_default(),
    };
    let programmer = programmer.unwrap_or_else(|| if tool == "avrdude" { "arduino" } else { "stlink" }.into());

    let failed = env::temp_dir().join(format!("carla-upload.{}", uuid::gen_hex(64)));
    let baudrate = baudrate.unwrap_or_else(|| chip.baudrate.into());
    let values: Vec<(&str, String)> = vec![
        ("elf", program.elf),
        ("hex", program.hex),
        ("bin", program.bin),
        ("idf", program.idf),
        ("address", chip.address.into()),
        ("chip", chip.name.clone()),
        ("part", chip.part),
        ("family", chip.family),
        ("device", device.clone()),
        ("baudrate", baudrate),
        ("programmer", programmer),
        ("failed", failed.to_string_lossy().into_owned()),
    ];
    let at = if device.is_empty() { String::new() } else { format!(" ({device})") };
    println!("{} {} with {}{at}", "└─".b_grey(), chip.name.clone().b_yellow(), tool.clone().b_cyan());

    let text = |s: &str| CString::new(s).unwrap_or_default().into_raw();
    unsafe {
        let state = __samar_load(text(&sake.to_string_lossy()));
        for (name, value) in &values {
            __samar_push_arg(state, text(name), text(value));
        }
        __samar_call_runner(state, text(&format!("flash::{tool}::upload")));
    }

    // Samar doesn't look at the status of the commands: the runner makes this file when one fails
    if failed.exists() {
        _ = fs::remove_file(&failed);
        fail(format!("{tool} couldn't write the program"));
    }
    println!("{}", "The program is in the board.".green().bold());
});

pub const UPLOAD: Command = command! {
    name: "upload",
    description: "Write your program in a microcontroller, with the tool that you have",
    since: FIRST_VERSION_EVER,
    example: "carla upload --tool openocd --programmer cmsis-dap",
    flags: {
        Evaluated("target", "t") => "Which one of target/, when there is more than one",
        Evaluated("tool", "T") => "Who writes it: avrdude, esptool, espflash, probe-rs, openocd, pyocd, st-flash, stm32flash, dfu-util, copy, or one of the Sake",
        Evaluated("programmer", "p") => "The probe or programmer: usbasp, stlink, cmsis-dap, jlink...",
        Evaluated("device", "d") => "The serial port (without it, the only one there is), or where `copy` writes",
        Evaluated("baudrate", "b") => "Speed of the serial port",
        Evaluated("mcu", "m") => "The chip, as its maker writes it, or `arduino`: any one is good",
        Evaluated("file", "f") => "A program that wasn't built here (.elf, .hex, .bin, or the `build` of an ESP-IDF project); needs `-m`",
        Boolean("list", "l") => "The tools for each chip, and the serial ports"
    },
    function: upload,
};
