pub struct CompilerOutputs;

use std::process;

use colorize::*;

use crate::compiler::probe;

impl CompilerOutputs {
    pub fn log<T: ToString>(text: T) {
        println!("{}: {}", "[Carla LOG]".green().bold(), text.to_string());
    }

    /// The program still compiles.
    pub fn warn<T: ToString>(text: T) {
        println!("{}: {}", "[Carla WARN]".yellow().bold(), text.to_string());
    }

    pub fn fatal<T: ToString>(text: T) {
        probe::fail(&text.to_string());
        println!("{}: {}", "[Carla FAIL]".red().bold(), text.to_string());
        process::exit(14);
    }

    pub fn fatal_internal<T: ToString>(text: T) {
        probe::fail(&text.to_string());
        println!(
            "{}: {} {}",
            "[Carla FAIL]".red().bold(),
            "internal error!".yellow().bold(),
            text.to_string()
        );
        process::exit(14);
    }
}
