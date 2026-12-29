//! A `Device` as Carla code.

use std::collections::{HashMap, HashSet};

use super::{Access, Device, Field, Item, Peripheral, Register, clean, unique};

fn mode(access: Access) -> &'static str {
    match access {
        Access::Rw => "",
        Access::Ro => "ro ",
        Access::Wo => "wo ",
        Access::W1c => "w1c ",
    }
}

fn note(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    // Norn would open a macro or a text
    let text: String = words.join(" ").chars().map(|c| if matches!(c, '"' | '`' | '@' | '$' | '\\') { '\'' } else { c }).collect();
    let short: String = text.chars().take(90).collect();
    match short.is_empty() {
        true => String::new(),
        false => format!("      -- {short}{}", if short.len() < text.len() { "..." } else { "" }),
    }
}

#[derive(Default)]
struct Writer {
    out: String,
    types: HashSet<String>,
    /// The enums that are already there, by what they have inside.
    enums: HashMap<(String, String), String>,
}

impl Writer {
    fn name(&mut self, name: String) -> String {
        unique(name, &mut self.types)
    }

    fn enumeration(&mut self, field: &Field, of: &str, short: &str) -> Option<String> {
        let most = if field.width >= 64 { u64::MAX } else { (1 << field.width) - 1 };
        let (mut names, mut values) = (HashSet::new(), HashSet::new());
        let mut list = vec![];
        for (name, value) in &field.values {
            if *value <= most && values.insert(*value) {
                list.push(format!("{} = {value}", unique(clean(name), &mut names)));
            }
        }
        // one name alone, or a name for each number, says nothing that the number doesn't
        if list.len() < 2 || list.len() > 64 {
            return None;
        }
        let room = field.width.next_power_of_two().max(8);
        let size = if field.width > 8 { format!("[{room}]") } else { String::new() };
        let body = format!("enum{size} {{ {} }}", list.join(", "));
        let key = (short.to_string(), body.clone());
        if let Some(name) = self.enums.get(&key) {
            return Some(name.clone());
        }
        let name = self.name(format!("{of}_{short}"));
        self.out += &format!("using {name} = {body};\n");
        self.enums.insert(key, name.clone());
        Some(name)
    }

    /// The type of a register: an integer, if nobody says what its bits are.
    fn register(&mut self, r: &Register, of: &str) -> String {
        let number = format!("uint{}", r.bits);
        if r.fields.is_empty() || r.fields.iter().any(|f| f.width == r.bits) {
            return number;
        }
        let own = format!("{of}_{}", clean(&r.name));
        let mut fields: Vec<&Field> = r.fields.iter().filter(|f| f.lo + f.width <= r.bits).collect();
        fields.sort_by_key(|f| f.lo);
        let mut used = HashSet::new();
        let mut lines = vec![];
        let mut end = 0;
        for f in fields {
            let short = unique(clean(&f.name), &mut used);
            let bits = if f.width == 1 { f.lo.to_string() } else { format!("{}..={}", f.lo, f.lo + f.width - 1) };
            // two readings of the same bits: the first one stays
            if f.lo < end {
                lines.push(format!("    -- {bits}: {short} is over the one before{}\n", note(&f.about)));
                continue;
            }
            end = f.lo + f.width;
            let ty = self.enumeration(f, &own, &short).map(|n| format!(" {n}")).unwrap_or_default();
            let reset = r.reset >> f.lo & if f.width >= 64 { u64::MAX } else { (1 << f.width) - 1 };
            let reset = match (reset, ty.is_empty()) {
                (0, _) => String::new(),
                _ if matches!(f.access, Access::Ro | Access::W1c) => String::new(),
                (v, true) if f.width > 1 => format!(" = {v}"),
                (_, true) => " = true".to_string(),
                (v, false) => format!(" = {v} as{ty}"),
            };
            lines.push(format!("    {bits}: {}{short}{ty}{reset},{}\n", mode(f.access), note(&f.about)));
        }
        if end == 0 {
            return number;
        }
        let name = self.name(own);
        self.out += &format!("using {name} = reg[{}] {{\n{}}};\n", r.bits, lines.concat());
        name
    }

    /// `reg { ... }`, with the types that it needs before it.
    fn block(&mut self, items: &[Item], of: &str) -> Option<String> {
        let mut items: Vec<&Item> = items.iter().collect();
        items.sort_by_key(|i| i.offset());
        let mut used = HashSet::new();
        let mut lines = String::new();
        let list = |ty: &str, many: Option<(u64, u64)>| match many {
            Some((n, step)) => format!(".[{ty}; {n}] step {step:#x}"),
            None => ty.to_string(),
        };
        for item in items {
            match item {
                Item::Register(r) => {
                    let name = unique(clean(&r.name), &mut used);
                    if !matches!(r.bits, 8 | 16 | 32 | 64) {
                        lines += &format!("    -- {:#x}: {name} has {} bits\n", r.offset, r.bits);
                        continue;
                    }
                    let ty = self.register(r, of);
                    let access = if r.access == Access::W1c { "" } else { mode(r.access) };
                    lines += &format!("    {:#x}: {access}{name} {},{}\n", r.offset, list(&ty, r.many), note(&r.about));
                }
                Item::Block { name, about, offset, items, many } => {
                    let name = unique(clean(name), &mut used);
                    if let Some(ty) = self.block(items, &format!("{of}_{name}")) {
                        lines += &format!("    {offset:#x}: {name} {},{}\n", list(&ty, *many), note(about));
                    }
                }
            }
        }
        if !lines.contains(": ") || lines.lines().all(|l| l.trim_start().starts_with("--")) {
            return None;
        }
        let name = self.name(format!("{of}_REGS"));
        self.out += &format!("using {name} = reg {{\n{lines}}};\n");
        Some(name)
    }
}

/// `only`: the peripherals that are wanted, or none for all of them.
pub fn write(device: &Device, file: &str, only: &[String]) -> Result<String, String> {
    let by_name: HashMap<&str, &Peripheral> = device.peripherals.iter().map(|p| (p.name.as_str(), p)).collect();
    if let Some(unknown) = only.iter().find(|n| !by_name.contains_key(n.as_str())) {
        let all: Vec<&str> = device.peripherals.iter().map(|p| p.name.as_str()).collect();
        return Err(format!("{} has no `{unknown}`: it has {}", device.name, all.join(", ")));
    }
    let mut w = Writer::default();
    // the constants have the names of the manual: no type can take them
    w.types.extend(device.peripherals.iter().map(|p| clean(&p.name)));
    let mut made: HashMap<String, Option<String>> = HashMap::new();
    let mut constants = String::new();
    for p in device.peripherals.iter().filter(|p| only.is_empty() || only.contains(&p.name)) {
        let mut source = p;
        while let Some(like) = source.like.as_deref().and_then(|n| by_name.get(n)).filter(|l| l.name != p.name) {
            source = like;
        }
        if !made.contains_key(&source.name) {
            w.out += "\n";
            let ty = w.block(&source.items, &clean(&source.name));
            made.insert(source.name.clone(), ty);
        }
        if let Some(Some(ty)) = made.get(&source.name) {
            let about = if p.about.is_empty() { &source.about } else { &p.about };
            constants += &format!("our const {} := reg[mem, {:#x}, {ty}];{}\n", clean(&p.name), p.base, note(about));
        }
    }
    if constants.is_empty() {
        return Err("there are no registers to write".into());
    }
    Ok(format!("-- The registers of the {}, made by `carla regs` from {file}. The names are the ones of the manual.\n{}\n{constants}", device.name, w.out))
}
