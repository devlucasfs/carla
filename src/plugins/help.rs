//! The help of the plugins, from what they said with `!!CONFIG`, `add_command`, `add_flag`...
use colorize::AnsiColor;

use super::rules::{Command, Manifest, Rule};

fn title(text: &str) {
    println!("\n{}", text.to_string().yellow().bold());
}

/// Two columns: the first one in color, and as wide as the widest.
fn table(lines: Vec<(String, String)>) {
    let width = lines.iter().map(|(a, _)| a.chars().count()).max().unwrap_or(0);
    for (name, about) in lines {
        println!("  {}{}  {about}", name.clone().green(), " ".repeat(width - name.chars().count()));
    }
}

fn about(rule: &Rule) -> String {
    let more = match (&rule.otherwise, rule.needed) {
        (Some(value), _) if !value.is_empty() => format!(" (without it: {value})"),
        (None, true) => " (needed)".into(),
        _ => String::new(),
    };
    format!("{}{}", rule.about, more.grey())
}

fn flag(rule: &Rule) -> (String, String) {
    let letter = if rule.letter.is_empty() { "    ".into() } else { format!("-{}, ", rule.letter) };
    let value = if rule.has_value() { format!(" {}", rule.label()) } else { String::new() };
    (format!("{letter}--{}{value}", rule.name), about(rule))
}

pub fn trick(rule: &Rule) -> String {
    if rule.has_value() { format!("--{}:{}", rule.name, rule.label()) } else { format!("--{}", rule.name) }
}

pub fn usage(command: &Command) -> String {
    let mut line = format!("carla {}", command.name);
    for arg in &command.args {
        line += &if arg.needed { format!(" <{}>", arg.name) } else { format!(" [{}]", arg.name) };
    }
    if !command.flags.is_empty() {
        line += " [flags]";
    }
    line
}

/// `hello 1.0, by Ana (MIT)`, and what it is for.
pub fn header(plugin: &Manifest) {
    header_at(plugin, "");
}

fn header_at(plugin: &Manifest, before: &str) {
    let license = plugin.get("license");
    println!("{before}{} {}{}", plugin.name().to_string().cyan().bold(), plugin.get("version").to_string().bold(),
        format!(", by {}{}", plugin.get("author"), if license.is_empty() { String::new() } else { format!(" ({license})") }).grey());
    println!("{before}{}", plugin.get("reason"));
}

fn footer(plugin: &Manifest) {
    let more: Vec<_> = [("site", "Site"), ("contact", "Contact"), ("needs", "Needs Carla"), ("notes", "Notes")].iter()
        .filter(|(field, _)| !plugin.get(field).is_empty())
        .map(|(field, shown)| (shown.to_string(), plugin.get(field).to_string()))
        .collect();
    if !more.is_empty() {
        title("ABOUT");
        table(more);
    }
}

fn parts(command: &Command) {
    if !command.args.is_empty() {
        title("ARGUMENTS");
        table(command.args.iter().map(|a| (format!("<{}>", a.name), format!("{}{}", about(a), if a.has_value() && a.label() != "<value>" { format!(" {}", a.label()).grey() } else { String::new() }))).collect());
    }
    title("FLAGS");
    table(command.flags.iter().map(flag).chain([("-h, --help".to_string(), "Show this".to_string())]).collect());
}

fn tricks(plugin: &Manifest) {
    if !plugin.tricks.is_empty() {
        title("TRICKS (in any command of carla)");
        table(plugin.tricks.iter().map(|t| (trick(t), about(t))).collect());
    }
}

/// `carla <command> --help`
pub fn command(plugin: &Manifest, command: &Command) {
    header(plugin);
    if plugin.commands.len() > 1 {
        println!("\n{}", command.about);
    }
    title("USAGE");
    println!("  {}", usage(command));
    parts(command);
    tricks(plugin);
    if !command.example.is_empty() {
        title("EXAMPLE");
        println!("  {}", command.example.clone().cyan());
    }
    footer(plugin);
}

/// `carla <plugin> --help`, when it has more than one command: all of them.
pub fn plugin(plugin: &Manifest) {
    header(plugin);
    if !plugin.commands.is_empty() {
        title("COMMANDS");
        for command in &plugin.commands {
            println!("  {}  {}", usage(command).green(), command.about);
            for (name, about) in command.flags.iter().map(flag) {
                println!("      {name}  {}", about.grey());
            }
        }
        println!("\n  {}", "carla <command> --help shows more of each one".grey());
    }
    tricks(plugin);
    footer(plugin);
}

/// In `carla help`: what it is, and the lines to call it.
pub fn short(plugin: &Manifest) {
    header_at(plugin, "  ");
    for command in &plugin.commands {
        println!("    {} {}", usage(command).red(), command.about.clone().grey());
        if !command.example.is_empty() {
            println!("      {} eg. {}", "└─".grey().bold(), command.example.clone().yellow());
        }
    }
    for rule in &plugin.tricks {
        println!("    {} {}", trick(rule).green(), rule.about.clone().grey());
    }
    for field in ["site", "contact"] {
        if !plugin.get(field).is_empty() {
            println!("    {}", plugin.get(field).to_string().grey());
        }
    }
    println!();
}
