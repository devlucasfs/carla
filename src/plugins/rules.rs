//! What a plugin says about itself: who made it (`!!CONFIG`), and its commands, flags and tricks (`add_flag`...). It is made
//! by the code of the plugin, when it's loaded, and kept in `plugin.eva` when it's installed: `carla help` only reads that.
use std::path::Path;

use crate::utils::eva_text::{Document, Value};

/// The members of `plugin_config`, in `plugin.crl`, in the same order. The first `NEEDED` can't be nil.
pub const CONFIG: [&str; 9] = ["name", "reason", "version", "author", "license", "site", "contact", "needs", "notes"];
pub const NEEDED: usize = 4;

/// A flag, an argument, or the value of a trick.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rule {
    pub name: String,
    pub letter: String,
    pub about: String,
    /// What is shown in the place of its value. None: it's there or it isn't.
    pub takes: Option<String>,
    pub needed: bool,
    pub otherwise: Option<String>,
    pub one_of: Vec<String>,
    pub number: Option<(i64, i64)>,
    pub file: bool,
}

impl Rule {
    /// One that is needed has one: if not, everybody would write the same thing in every command.
    pub fn has_value(&self) -> bool {
        self.needed || self.takes.is_some() || self.otherwise.is_some() || self.number.is_some() || self.file || !self.one_of.is_empty()
    }

    /// `<file>`, `<1-10>`, `<red|green>`
    pub fn label(&self) -> String {
        match self {
            Rule { takes: Some(text), .. } => text.clone(),
            Rule { one_of, .. } if !one_of.is_empty() => format!("<{}>", one_of.join("|")),
            Rule { number: Some((i64::MIN, i64::MAX)), .. } => "<number>".into(),
            Rule { number: Some((low, i64::MAX)), .. } => format!("<{low} or more>"),
            Rule { number: Some((low, high)), .. } => format!("<{low}-{high}>"),
            Rule { file: true, .. } => "<file>".into(),
            _ => "<value>".into(),
        }
    }

    fn check(&self, shown: &str, value: &str) -> Result<(), String> {
        if !self.one_of.is_empty() && !self.one_of.iter().any(|o| o == value) {
            return Err(format!("{shown} is one of {}, and not `{value}`{}", self.one_of.join(", "), like(value, self.one_of.iter().map(String::as_str))));
        }
        if let Some((low, high)) = self.number {
            match value.parse::<i64>() {
                Err(_) => return Err(format!("{shown} is a number, and not `{value}`")),
                Ok(n) if n < low || n > high => return Err(format!("{shown} goes {}, and not `{value}`", match (low, high) {
                    (i64::MIN, high) => format!("up to {high}"),
                    (low, i64::MAX) => format!("from {low}"),
                    (low, high) => format!("from {low} to {high}"),
                })),
                Ok(_) => {}
            }
        }
        if self.file && !Path::new(value).is_file() {
            return Err(format!("{shown}: there is no file `{value}`"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Command {
    pub name: String,
    pub about: String,
    pub example: String,
    pub flags: Vec<Rule>,
    pub args: Vec<Rule>,
}

/// Another program of the plugin, that it can start by its name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub name: String,
    pub main: String,
    pub libs: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Manifest {
    /// As in `CONFIG`; "" is the nil of the plugin.
    pub config: [String; CONFIG.len()],
    pub commands: Vec<Command>,
    pub tricks: Vec<Rule>,
    pub programs: Vec<Program>,
}

impl Manifest {
    pub fn get(&self, field: &str) -> &str {
        CONFIG.iter().position(|f| *f == field).map_or("", |i| &self.config[i])
    }

    pub fn name(&self) -> &str {
        &self.config[0]
    }
}

// ------------------------------------------------------------------------------- what was written in the command

/// What a command got, after the rules.
#[derive(Debug, Default, PartialEq)]
pub struct Given {
    pub flags: Vec<(String, String)>,
    pub args: Vec<String>,
    pub help: bool,
}

/// ". Is it `--port`?", when one of them is almost the same.
fn like<'a>(what: &str, all: impl Iterator<Item = &'a str>) -> String {
    let far = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.chars().enumerate() {
            let mut before = std::mem::replace(&mut row[0], i + 1);
            for (j, y) in b.iter().enumerate() {
                let here = (before + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
                before = std::mem::replace(&mut row[j + 1], here);
            }
        }
        row[b.len()]
    };
    all.map(|one| (far(what, one), one)).filter(|(n, one)| *n <= 2 && *n < one.chars().count()).min()
        .map_or(String::new(), |(_, one)| format!(". Is it `{one}`?"))
}

pub fn read(command: &Command, argv: &[String]) -> Result<Given, String> {
    let mut given = Given::default();
    let mut only_args = false;
    let mut it = argv.iter();
    let put = |given: &mut Given, rule: &Rule, shown: &str, value: String| {
        rule.check(shown, &value)?;
        // the last one is the one that counts
        given.flags.retain(|(n, _)| *n != rule.name);
        given.flags.push((rule.name.clone(), value));
        Ok::<_, String>(())
    };
    while let Some(arg) = it.next() {
        if only_args || arg == "-" || !arg.starts_with('-') || arg[1..].starts_with(|c: char| c.is_ascii_digit()) {
            given.args.push(arg.clone());
        } else if arg == "--" {
            only_args = true;
        } else if let Some(name) = arg.strip_prefix("--") {
            let (name, own) = name.split_once('=').map_or((name, None), |(n, v)| (n, Some(v.to_string())));
            let shown = format!("`--{name}`");
            let Some(rule) = command.flags.iter().find(|r| r.name == name) else {
                if name == "help" { given.help = true; continue }
                return Err(format!("there is no flag {shown}{}", like(&format!("--{name}"), command.flags.iter().map(|r| format!("--{}", r.name)).collect::<Vec<_>>().iter().map(String::as_str))));
            };
            let value = match (rule.has_value(), own) {
                (true, Some(value)) => value,
                (true, None) => it.next().cloned().ok_or_else(|| format!("{shown} needs a value: {}", rule.label()))?,
                (false, None) => "true".into(),
                (false, Some(_)) => return Err(format!("{shown} doesn't take a value")),
            };
            put(&mut given, rule, &shown, value)?;
        } else {
            let letters = &arg[1..];
            for (i, letter) in letters.char_indices() {
                let shown = format!("`-{letter}`");
                let Some(rule) = command.flags.iter().find(|r| !r.letter.is_empty() && r.letter == letter.to_string()) else {
                    if letter == 'h' { given.help = true; continue }
                    return Err(format!("there is no flag {shown}"));
                };
                if !rule.has_value() {
                    put(&mut given, rule, &shown, "true".into())?;
                    continue;
                }
                let rest = &letters[i + letter.len_utf8()..];
                let rest = rest.strip_prefix('=').unwrap_or(rest);
                let value = if rest.is_empty() { it.next().cloned().ok_or_else(|| format!("{shown} needs a value: {}", rule.label()))? } else { rest.into() };
                put(&mut given, rule, &shown, value)?;
                break;
            }
        }
    }
    if given.help {
        return Ok(given);
    }
    for rule in &command.flags {
        if given.flags.iter().any(|(n, _)| *n == rule.name) { continue }
        if let Some(value) = &rule.otherwise {
            given.flags.push((rule.name.clone(), value.clone()));
        } else if rule.needed {
            return Err(format!("`--{} {}` is missing: {}", rule.name, rule.label(), rule.about));
        }
    }
    for (i, rule) in command.args.iter().enumerate() {
        match given.args.get(i) {
            Some(value) => rule.check(&format!("<{}>", rule.name), value)?,
            None => match &rule.otherwise {
                Some(value) => given.args.push(value.clone()),
                None if rule.needed => return Err(format!("<{}> is missing: {}", rule.name, rule.about)),
                // what comes after this one keeps its place
                None => break,
            },
        }
    }
    // without a rule, they are the business of the plugin
    if !command.args.is_empty() && given.args.len() > command.args.len() {
        return Err(format!("nobody asked for `{}`", given.args[command.args.len()]));
    }
    Ok(given)
}

/// The value of a trick, or what is wrong with it.
pub fn trick_value(rule: &Rule, value: Option<&str>) -> Result<Option<String>, String> {
    let shown = format!("`--{}`", rule.name);
    match (rule.has_value(), value) {
        (false, Some(_)) => Err(format!("{shown} doesn't take a value")),
        (false, None) => Ok(None),
        (true, Some(value)) => rule.check(&shown, value).map(|_| Some(value.into())),
        (true, None) => match &rule.otherwise {
            Some(value) => Ok(Some(value.clone())),
            None if rule.needed => Err(format!("{shown} needs a value: `--{}:{}`", rule.name, rule.label())),
            None => Ok(None),
        },
    }
}

// ------------------------------------------------------------------------------- plugin.eva

const SECTION: &str = "plugin";

fn map(items: Vec<(&str, Value)>) -> Value {
    let there = |v: &Value| !matches!(v, Value::Nil) && v.as_str() != Some("") && v.as_list().is_none_or(|l| !l.is_empty());
    Value::Map(items.into_iter().filter(|(_, v)| there(v)).map(|(n, v)| (n.into(), v)).collect())
}

/// Eva has no way to write a `"` inside of a text.
fn text(text: &str) -> Value {
    text.replace('"', "'").into()
}

fn write_rule(rule: &Rule) -> Value {
    map(vec![
        ("name", text(&rule.name)),
        ("letter", text(&rule.letter)),
        ("about", text(&rule.about)),
        ("takes", if rule.has_value() { text(&rule.label()) } else { Value::Nil }),
        ("needed", if rule.needed { true.into() } else { Value::Nil }),
        ("otherwise", rule.otherwise.as_deref().map_or(Value::Nil, text)),
    ])
}

fn write_rules(rules: &[Rule]) -> Value {
    Value::List(rules.iter().map(write_rule).collect())
}

fn read_text(value: &Value, name: &str) -> String {
    value.get(name).and_then(Value::as_str).unwrap_or_default().into()
}

fn read_rules(value: Option<&Value>) -> Vec<Rule> {
    value.and_then(Value::as_list).unwrap_or_default().iter().map(|v| Rule {
        name: read_text(v, "name"),
        letter: read_text(v, "letter"),
        about: read_text(v, "about"),
        takes: v.get("takes").and_then(Value::as_str).map(str::to_string),
        needed: v.get("needed") == Some(&Value::Bool(true)),
        otherwise: v.get("otherwise").and_then(Value::as_str).map(str::to_string),
        ..Default::default()
    }).collect()
}

impl Manifest {
    pub fn to_eva(&self) -> Result<String, String> {
        let mut eva = Document::parse("' Made by `carla plugins` from the code of the plugin: a change here goes away in the next update.\n").map_err(|e| e.to_string())?;
        for (name, value) in CONFIG.iter().zip(&self.config).filter(|(_, v)| !v.is_empty()) {
            eva.set(SECTION, name, &text(value))?;
        }
        let commands = self.commands.iter().map(|c| map(vec![("name", text(&c.name)), ("about", text(&c.about)), ("example", text(&c.example)), ("flags", write_rules(&c.flags)), ("args", write_rules(&c.args))]));
        let programs = self.programs.iter().map(|p| map(vec![("name", text(&p.name)), ("main", text(&p.main)), ("libs", text(&p.libs))]));
        for (name, list) in [("commands", commands.collect()), ("tricks", self.tricks.iter().map(write_rule).collect()), ("programs", programs.collect::<Vec<_>>())] {
            if !list.is_empty() {
                eva.set(SECTION, name, &Value::List(list))?;
            }
        }
        Ok(eva.text().into())
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let eva = Document::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let list = |name| eva.get(SECTION, name).and_then(|v| v.as_list().map(<[Value]>::to_vec)).unwrap_or_default();
        Ok(Manifest {
            config: CONFIG.map(|name| eva.get(SECTION, name).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()),
            commands: list("commands").iter().map(|c| Command {
                name: read_text(c, "name"), about: read_text(c, "about"), example: read_text(c, "example"),
                flags: read_rules(c.get("flags")), args: read_rules(c.get("args")),
            }).collect(),
            tricks: read_rules(Some(&Value::List(list("tricks")))),
            programs: list("programs").iter().map(|p| Program { name: read_text(p, "name"), main: read_text(p, "main"), libs: read_text(p, "libs") }).collect(),
        })
    }
}

/// `26.8+patch-4` -> 26, 8, 4
pub fn version_numbers(version: &str) -> Vec<u64> {
    version.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, letter: &str) -> Rule {
        Rule { name: name.into(), letter: letter.into(), about: format!("about {name}"), ..Default::default() }
    }

    fn command() -> Command {
        Command {
            name: "x".into(),
            flags: vec![
                rule("loud", "l"), rule("quick", "q"),
                Rule { number: Some((1, 10)), otherwise: Some("3".into()), ..rule("times", "t") },
                Rule { one_of: vec!["red".into(), "green".into()], ..rule("color", "c") },
            ],
            args: vec![Rule { needed: true, ..rule("who", "") }, Rule { otherwise: Some("now".into()), ..rule("when", "") }],
            ..Default::default()
        }
    }

    fn given(line: &str) -> Result<Given, String> {
        read(&command(), &line.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn the_ways_to_write_it() {
        let same = given("ana --loud --times 5 --color red").unwrap();
        for line in ["ana -l -t 5 -c red", "-lt5 ana -cred", "--times=5 --color=red -l ana", "-t=5 -c green -c red ana --loud", "-l -t 5 -c red -- ana"] {
            let mut other = given(line).unwrap();
            other.flags.sort(); let mut flags = same.flags.clone(); flags.sort();
            assert_eq!((&other.args, &other.flags), (&same.args, &flags), "{line}");
        }
        assert_eq!(same.args, ["ana", "now"]);
        assert_eq!(given("-5").unwrap().args[0], "-5");
        assert_eq!(given("a").unwrap().flags, [("times".to_string(), "3".to_string())]);
        assert!(given("-h").unwrap().help && given("--help").unwrap().help && given("-ql --help").unwrap().help);
    }

    #[test]
    fn what_is_wrong_is_said() {
        for (line, want) in [
            ("", "<who> is missing"), ("a --tims 4", "Is it `--times`?"), ("a -z", "`-z`"), ("a -t", "needs a value: <1-10>"), ("a -t 11", "from 1 to 10"), ("a -t x", "is a number"),
            ("a -c gren", "Is it `green`?"), ("a --loud=1", "doesn't take a value"), ("a b c", "nobody asked for `c`"),
        ] {
            let error = given(line).expect_err(line);
            assert!(error.contains(want), "{line}: {error}");
        }
    }

    #[test]
    fn it_goes_to_the_disk_and_comes_back() {
        let mut manifest = Manifest { commands: vec![command()], tricks: vec![rule("phone", "")], programs: vec![Program { name: "p".into(), main: "p.crl".into(), libs: "".into() }], ..Default::default() };
        manifest.config = ["x", "says \"hi\"", "1.0", "ana", "", "", "", "", ""].map(String::from);
        let path = std::env::temp_dir().join(format!("carla-manifest-{}.eva", std::process::id()));
        std::fs::write(&path, manifest.to_eva().unwrap()).unwrap();
        let back = Manifest::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(back.get("reason"), "says 'hi'");
        assert_eq!((&back.programs, &back.tricks, back.commands[0].args.len()), (&manifest.programs, &manifest.tricks, 2));
        // what is shown is the same, and the rules themselves stay in the plugin
        let shown = |m: &Manifest| m.commands[0].flags.iter().map(|r| (r.name.clone(), r.letter.clone(), r.has_value().then(|| r.label()), r.otherwise.clone())).collect::<Vec<_>>();
        assert_eq!(shown(&back), shown(&manifest));
    }

    #[test]
    fn versions() {
        assert!(version_numbers("26.8+patch-4") < version_numbers("26.8+patch-10") && version_numbers("26.8+patch-10") < version_numbers("26.9"));
    }
}
