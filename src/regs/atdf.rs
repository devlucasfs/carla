//! ATDF, the files of Microchip for AVR: `<modules>` says what the registers are, and `<peripherals>` which ones
//! the chip has. The offset of a register is already its address in the data memory.

use std::collections::HashSet;

use super::{Access, Device, Field, Item, Peripheral, Register, number, xml::Element};

/// The file doesn't say how a bit is written, only the datasheet: these are of the classic ATmega and ATtiny.
fn by_the_datasheet(register: &str, field: &str) -> Option<Access> {
    // `USART0` has a `UCSR0A` with a `TXC0`: without the numbers they are the same in all
    let plain = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let (reg, bit) = (plain(register), plain(field));
    Some(match (reg.as_str(), bit.as_str()) {
        // a 1 cleans the flag
        ("TIFR" | "EIFR" | "PCIFR" | "GIFR", _) => Access::W1c,
        ("UCSRA", "TXC") | ("TWCR", "TWINT") | ("ADCSRA", "ADIF") | ("ACSR", "ACI") | ("WDTCSR", "WDIF") => Access::W1c,
        // a 1 turns over the bit of the PORT
        (pin, _) if pin.len() == 4 && pin.starts_with("PIN") => Access::W1c,
        ("UCSRA", "RXC" | "UDRE" | "FE" | "DOR" | "UPE") | ("UCSRB", "RXB") => Access::Ro,
        ("TWCR", "TWWC") | ("TWSR", "TWS") | ("ACSR", "ACO") | ("SPSR", "SPIF" | "WCOL") => Access::Ro,
        ("ASSR", busy) if busy.ends_with("UB") => Access::Ro,
        _ => return None,
    })
}

fn about(e: &Element) -> String {
    e.attribute("caption").unwrap_or_default().to_string()
}

fn field(e: &Element, register: &str, groups: &[&Element], out: &mut Vec<Field>) {
    let (Some(name), Some(mask)) = (e.attribute("name"), e.attribute("mask").and_then(number)) else { return };
    if mask == 0 {
        return;
    }
    let (lo, width) = (mask.trailing_zeros(), mask.count_ones());
    let mut values: Vec<(String, u64)> = vec![];
    let group = e.attribute("values").and_then(|v| groups.iter().find(|g| g.attribute("name") == Some(v)));
    for v in group.iter().flat_map(|g| g.all("value")) {
        let Some(value) = v.attribute("value").and_then(number) else { continue };
        let name = v.attribute("name").unwrap_or_default();
        // most are only `VAL_0x01`, and what it is, in the caption
        let caption = about(v).to_ascii_uppercase();
        let short = !caption.is_empty() && caption.len() <= 48;
        values.push((if name.starts_with("VAL_") && short { caption } else { name.to_string() }, value));
    }
    let access = by_the_datasheet(register, name).unwrap_or(Access::Rw);
    let one = |name: String, lo, width, values| Field { name, about: about(e), lo, width, access, values };
    if mask >> lo == (1u64 << (width - 1) << 1).wrapping_sub(1) {
        out.push(one(name.to_string(), lo, width, values));
        return;
    }
    // bits that aren't together (`WDP` is 5 and 2..0): each piece is a field, the lowest first
    let (mut left, mut n) = (mask, 0);
    while left != 0 {
        let lo = left.trailing_zeros();
        let width = (!(left >> lo)).trailing_zeros();
        out.push(one(format!("{name}_{n}"), lo, width, vec![]));
        left &= !((((1u128 << width) - 1) << lo) as u64);
        n += 1;
    }
}

pub fn read(root: &Element) -> Result<Device, String> {
    let chip = root.first("devices").and_then(|d| d.first("device")).ok_or("it has no `<device>`")?;
    let modules: Vec<&Element> = root.first("modules").map(|m| m.all("module").collect()).unwrap_or_default();
    let mut device = Device { name: chip.attribute("name").unwrap_or("chip").to_string(), ..Default::default() };

    for used in chip.first("peripherals").iter().flat_map(|p| p.all("module")) {
        let Some(module) = modules.iter().find(|m| m.attribute("name") == used.attribute("name")) else { continue };
        let values: Vec<&Element> = module.all("value-group").collect();
        for instance in used.all("instance") {
            for place in instance.all("register-group").filter(|g| g.attribute("address-space") == Some("data")) {
                let wanted = place.attribute("name-in-module");
                let Some(group) = module.all("register-group").find(|g| g.attribute("name") == wanted) else { continue };
                let from = place.attribute("offset").and_then(number).unwrap_or(0);
                let mut registers = vec![];
                let mut seen = HashSet::new();
                for r in group.all("register") {
                    let (Some(name), Some(offset), Some(size)) = (
                        r.attribute("name"),
                        r.attribute("offset").and_then(number),
                        r.attribute("size").and_then(number),
                    ) else {
                        continue;
                    };
                    if !seen.insert(name) {
                        continue;
                    }
                    let mut fields = vec![];
                    for f in r.all("bitfield") {
                        field(f, name, &values, &mut fields);
                    }
                    let access = match r.attribute("rw") {
                        Some("R") => Access::Ro,
                        Some("W") => Access::Wo,
                        _ => Access::Rw,
                    };
                    registers.push(Register {
                        name: name.to_string(),
                        about: about(r),
                        offset: from + offset,
                        bits: size as u32 * 8,
                        access,
                        reset: r.attribute("initval").and_then(number).unwrap_or(0),
                        fields,
                        many: None,
                    });
                }
                let Some(base) = registers.iter().map(|r| r.offset).min() else { continue };
                registers.iter_mut().for_each(|r| r.offset -= base);
                device.peripherals.push(Peripheral {
                    name: place.attribute("name").unwrap_or("REGISTERS").to_string(),
                    about: about(instance),
                    base,
                    items: registers.into_iter().map(Item::Register).collect(),
                    like: None,
                });
            }
        }
    }
    match device.peripherals.is_empty() {
        true => Err("it has no peripherals in the data memory".into()),
        false => Ok(device),
    }
}
