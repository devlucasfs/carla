use std::io::{IsTerminal, stdin};

use colorize::AnsiColor;

#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command};
use crate::{
    plugins::{self, help, install, rules::Manifest},
    terminal::menu::{self, Answer},
    utils::compiler_outputs::CompilerOutputs,
};

fn told(result: Result<Manifest, String>, what: &str) {
    match result {
        Ok(plugin) => {
            println!("\n{}", format!("{what} {} {}", plugin.name(), plugin.get("version")).green().bold());
            for command in &plugin.commands {
                println!("  {} {}", format!("carla {}", command.name).cyan(), command.about.clone().grey());
            }
            for trick in &plugin.tricks {
                println!("  {} {}", help::trick(trick).cyan(), trick.about.clone().grey());
            }
            println!("  {}", format!("carla {} --help", plugin.name()).grey());
        }
        Err(e) => CompilerOutputs::fatal(e),
    }
}

fn list() {
    let all = plugins::all();
    if all.is_empty() {
        println!("There are no plugins. {} gets one, and {} makes yours.", "carla plugins -i author@repository".cyan(), "carla plugins -n name".cyan());
    }
    for (folder, manifest) in all {
        match manifest {
            Ok(plugin) => help::short(&plugin),
            Err(e) => println!("{} {}: {e}", "x".red().bold(), folder.display()),
        }
    }
}

/// It's a program like any other, and runs as who calls it.
fn agreed(source: &str, yes: bool) -> bool {
    if yes || !install::is_remote(source) {
        return true;
    }
    println!("{} A plugin is a program: it can do all that you can in this machine. Only install the ones of who you trust.", "!".yellow().bold());
    if !stdin().is_terminal() {
        CompilerOutputs::fatal("There is nobody to agree with it. Use `--yes` if you trust it.");
    }
    matches!(menu::choose(&format!("Install {source}?"), &["No".into(), "Yes".into()], 0), Answer::Chosen(1))
}

command_fn!(plugins_command(args) {
    add:      String = "install",
    update:   String = "update",
    remove:   String = "remove",
    new:      String = "new",
    provider: String = "provider" || "github".into(),
    @bool pack = "pack",
    @bool yes  = "yes",
} => {
    match (add, update, remove, new, pack) {
        (None, None, None, None, false) => list(),
        (Some(source), None, None, None, false) => if agreed(&source, yes) { told(install::install(&source, &provider), "Installed") },
        (None, Some(name), None, None, false) => told(install::update(&name), "Updated"),
        (None, None, Some(name), None, false) => match install::remove(&name) {
            Ok(()) => println!("{}", format!("Removed {name}").green()),
            Err(e) => CompilerOutputs::fatal(e),
        },
        (None, None, None, Some(name), false) => match install::create(&name) {
            Ok(()) => println!("{}\n  {}\n  {}", format!("The plugin {name} was created!").green().bold(),
                format!("carla plugins -i ./{name}").cyan(), format!("carla {name}").cyan()),
            Err(e) => CompilerOutputs::fatal(e),
        },
        (None, None, None, None, true) => if let Err(e) = install::pack() { CompilerOutputs::fatal(e) },
        _ => CompilerOutputs::fatal("Only one of `--install`, `--update`, `--remove`, `--new` and `--pack` at a time."),
    }
});

pub const PLUGINS: Command = command! {
    name: "plugins",
    description: "Commands of other people for Carla, that are written in Carla",
    since: "27.0",
    example: "carla plugins -i author@repository",
    flags: {
        Evaluated("install", "i") => "author@repository, or a folder of this machine",
        Evaluated("update", "u") => "Get the one that is installed again, from the same place",
        Evaluated("remove", "r") => "Remove one",
        Evaluated("new", "n") => "Make a plugin of your own, that already works",
        Evaluated("provider", "p") => "Where the repository is: github, codeberg or bitbucket",
        Boolean("pack", "k") => "For who publishes one: compile it to lib-binaries, for this machine",
        Boolean("yes", "y") => "Don't ask if you trust it",
    },
    function: plugins_command,
};
