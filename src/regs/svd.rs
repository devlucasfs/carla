//! CMSIS-SVD: https://arm-software.github.io/CMSIS_5/SVD/html/svd_Format_pg.html

use super::{Access, Device, Field, Item, Peripheral, Register, number, xml::Element};

/// What a register takes from what is around it when it doesn't say.
#[derive(Clone, Copy)]
struct Defaults {
    bits: u32,
    access: Access,
    reset: u64,
}

impl Defaults {
    fn with(self, e: &Element) -> Self {
        Defaults {
            bits: e.value("size").and_then(number).map_or(self.bits, |n| n as u32),
            access: access(e).unwrap_or(self.access),
            reset: e.value("resetValue").and_then(number).unwrap_or(self.reset),
        }
    }
}

fn access(e: &Element) -> Option<Access> {
    Some(match e.value("access")? {
        "read-only" => Access::Ro,
        "write-only" | "writeOnce" => Access::Wo,
        _ => Access::Rw,
    })
}

/// A 1 does something and a 0 nothing: for all of them, a write about another field needs a 0 there.
fn by_ones(e: &Element) -> bool {
    matches!(e.value("modifiedWriteValues"), Some("oneToClear" | "oneToSet" | "oneToToggle" | "clear"))
}

fn about(e: &Element) -> String {
    e.value("description").or(e.value("displayName")).unwrap_or_default().to_string()
}

fn base_of<'a>(e: &Element, all: &[&'a Element]) -> Option<&'a Element> {
    let name = e.attribute("derivedFrom")?;
    let last = name.rsplit('.').next()?;
    all.iter().copied().find(|o| o.value("name") == Some(last))
}

/// `dim`: how many, the bytes (or bits) between two, and what goes in the place of `%s`.
fn repeated(e: &Element) -> Option<(u64, u64, Vec<String>)> {
    let n = e.value("dim").and_then(number)?;
    let step = e.value("dimIncrement").and_then(number)?;
    let index = e.value("dimIndex").unwrap_or_default();
    let names: Vec<String> = match index.split_once('-') {
        Some((a, b)) if index.matches('-').count() == 1 && !index.contains(',') => match (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
            (Ok(a), Ok(b)) if a <= b => (a..=b).map(|i| i.to_string()).collect(),
            _ => match (a.trim().as_bytes(), b.trim().as_bytes()) {
                ([a], [b]) if a <= b => (*a..=*b).map(|c| (c as char).to_string()).collect(),
                _ => vec![],
            },
        },
        _ => index.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
    };
    let names = if names.len() == n as usize { names } else { (0..n).map(|i| i.to_string()).collect() };
    Some((n, step, names))
}

/// One element for each name of a `dim`, unless its name is `X[%s]`: that is a list.
fn expand(e: &Element, name: &str, offset: u64, mut add: impl FnMut(String, u64, Option<(u64, u64)>)) {
    match repeated(e) {
        None => add(name.to_string(), offset, None),
        Some((n, step, _)) if name.contains("[%s]") => add(name.replace("[%s]", ""), offset, Some((n, step))),
        Some((_, step, names)) => {
            for (i, index) in names.iter().enumerate() {
                let name = if name.contains("%s") { name.replace("%s", index) } else { format!("{name}{index}") };
                add(name, offset + i as u64 * step, None);
            }
        }
    }
}

fn field(e: &Element, siblings: &[&Element], register: Access, out: &mut Vec<Field>) {
    let base = base_of(e, siblings);
    let get = |name: &str| e.value(name).or(base.and_then(|b| b.value(name)));
    let Some(name) = get("name") else { return };
    let place = if let Some(range) = get("bitRange") {
        let range = range.trim_matches(|c| c == '[' || c == ']');
        range.split_once(':').and_then(|(hi, lo)| Some((number(lo)?, number(hi)?)))
    } else if let Some(lo) = get("lsb").and_then(number) {
        get("msb").and_then(number).map(|hi| (lo, hi))
    } else {
        get("bitOffset").and_then(number).map(|lo| (lo, lo + get("bitWidth").and_then(number).unwrap_or(1).max(1) - 1))
    };
    let Some((lo, hi)) = place.filter(|(lo, hi)| lo <= hi && *hi < 64) else { return };

    let mut mode = access(e).or(base.and_then(access)).unwrap_or(register);
    if mode != Access::Ro && (by_ones(e) || base.is_some_and(by_ones)) {
        mode = Access::W1c;
    }
    let mut values = vec![];
    let sets: Vec<&Element> = e.all("enumeratedValues").chain(base.iter().flat_map(|b| b.all("enumeratedValues"))).collect();
    // the names for writing are the ones that are written in the code
    let set = sets.iter().find(|s| s.value("usage") == Some("write")).or(sets.first());
    for v in set.iter().flat_map(|s| s.all("enumeratedValue")) {
        if let (Some(name), Some(value)) = (v.value("name"), v.value("value").and_then(number)) {
            values.push((name.to_string(), value));
        }
    }
    let text = if about(e).is_empty() { base.map(about).unwrap_or_default() } else { about(e) };
    expand(e, name, lo, |name, lo, _| {
        out.push(Field {
            name: name.replace("%s", ""),
            about: text.clone(),
            lo: lo as u32,
            width: (hi - place.map_or(0, |p| p.0) + 1) as u32,
            access: mode,
            values: values.clone(),
        });
    });
}

fn register(e: &Element, siblings: &[&Element], defaults: Defaults, out: &mut Vec<Item>) {
    let base = base_of(e, siblings);
    let Some(name) = e.value("name").or(base.and_then(|b| b.value("name"))) else { return };
    let mut own = defaults;
    if let Some(base) = base {
        own = own.with(base);
    }
    let own = own.with(e);
    let parts: Vec<&Element> = e
        .first("fields")
        .or(base.and_then(|b| b.first("fields")))
        .map(|f| f.all("field").collect())
        .unwrap_or_default();
    let mut fields = vec![];
    // a register that says it is cleaned with ones says it for all of its bits
    for f in &parts {
        field(f, &parts, own.access, &mut fields);
    }
    if by_ones(e) {
        fields.iter_mut().filter(|f| f.access != Access::Ro).for_each(|f| f.access = Access::W1c);
    }
    let offset = e.value("addressOffset").and_then(number).unwrap_or(0);
    let text = if about(e).is_empty() { base.map(about).unwrap_or_default() } else { about(e) };
    expand(e, name, offset, |name, offset, many| {
        out.push(Item::Register(Register {
            name,
            about: text.clone(),
            offset,
            bits: own.bits,
            access: own.access,
            reset: own.reset,
            fields: fields.clone(),
            many,
        }));
    });
}

fn items(e: &Element, defaults: Defaults) -> Vec<Item> {
    let mut out = vec![];
    let siblings: Vec<&Element> = e.children.iter().filter(|c| matches!(c.name.as_str(), "register" | "cluster")).collect();
    for part in &siblings {
        if part.name == "register" {
            register(part, &siblings, defaults, &mut out);
            continue;
        }
        let base = base_of(part, &siblings);
        let Some(name) = part.value("name") else { continue };
        let inside = match base {
            Some(base) if part.first("register").is_none() && part.first("cluster").is_none() => items(base, defaults.with(base)),
            _ => items(part, defaults.with(part)),
        };
        let offset = part.value("addressOffset").and_then(number).unwrap_or(0);
        expand(part, name, offset, |name, offset, many| {
            out.push(Item::Block { name, about: about(part), offset, items: inside.clone(), many });
        });
    }
    out
}

pub fn read(root: &Element) -> Result<Device, String> {
    let all: Vec<&Element> = root.first("peripherals").map(|p| p.all("peripheral").collect()).unwrap_or_default();
    let defaults = Defaults { bits: 32, access: Access::Rw, reset: 0 }.with(root);
    let mut device = Device { name: root.value("name").unwrap_or("chip").to_string(), ..Default::default() };
    for e in &all {
        let (Some(name), Some(base)) = (e.value("name"), e.value("baseAddress").and_then(number)) else {
            continue;
        };
        let own = e.first("registers").map(|r| items(r, defaults.with(e)));
        device.peripherals.push(Peripheral {
            name: name.to_string(),
            about: about(e),
            base,
            like: e.attribute("derivedFrom").filter(|_| own.is_none()).map(str::to_string),
            items: own.unwrap_or_default(),
        });
    }
    match device.peripherals.is_empty() {
        true => Err("it has no peripherals".into()),
        false => Ok(device),
    }
}
