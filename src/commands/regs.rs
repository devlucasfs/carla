use std::{fs, path::Path};

use colorize::AnsiColor;

#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command, versions::FIRST_VERSION_EVER};
use crate::{regs, utils::compiler_outputs::CompilerOutputs};

command_fn!(regs(args) {
    file:   String = "file",
    only:   String = "only" || String::new(),
    output: String = "output" || String::new(),
} => {
    let Some(file) = file else {
        return CompilerOutputs::fatal("which file? `carla regs --file STM32F103xx.svd --output src/chip.crl`");
    };
    let path = Path::new(&file);
    let text = match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => return CompilerOutputs::fatal(format!("can't read `{file}`: {e}")),
    };
    let only: Vec<String> = only.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let code = match regs::read(&text).and_then(|device| regs::code::write(&device, &name, &only)) {
        Ok(code) => code,
        Err(e) => return CompilerOutputs::fatal(format!("`{file}`: {e}")),
    };
    if output.is_empty() {
        print!("{code}");
        return;
    }
    if let Err(e) = fs::write(&output, code) {
        return CompilerOutputs::fatal(format!("can't write `{output}`: {e}"));
    }
    println!("{}", format!("{output} has the registers of {name}").green().bold());
});

pub const REGS: Command = command! {
    name: "regs",
    description: "Write the registers of a chip as Carla code, from its SVD or ATDF file",
    since: FIRST_VERSION_EVER,
    example: "carla regs --file STM32F103xx.svd --only USART1,GPIOA --output src/chip.crl",
    flags: {
        Evaluated("file", "f") => "The SVD or ATDF of the manufacturer",
        Evaluated("only", "n") => "Only these peripherals, with a comma between them",
        Evaluated("output", "o") => "Where to write it (without it, in the terminal)"
    },
    function: regs,
};
