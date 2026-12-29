//! `carla regs`: the registers of a chip as Carla code, from the file of its manufacturer: SVD (ARM, RISC-V, ESP32...)
//! or ATDF (AVR and the others of Microchip).
//!
//! Both become the same `Device`, that `code::write` writes. The names are the ones of the manual.

use std::collections::HashSet;

pub mod atdf;
pub mod code;
pub mod svd;
pub mod xml;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Access {
    Rw,
    Ro,
    Wo,
    W1c,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub about: String,
    pub lo: u32,
    pub width: u32,
    pub access: Access,
    /// The names that its values have.
    pub values: Vec<(String, u64)>,
}

#[derive(Debug, Clone)]
pub struct Register {
    pub name: String,
    pub about: String,
    pub offset: u64,
    pub bits: u32,
    pub access: Access,
    pub reset: u64,
    pub fields: Vec<Field>,
    /// How many, and the bytes from one to the next.
    pub many: Option<(u64, u64)>,
}

#[derive(Debug, Clone)]
pub enum Item {
    Register(Register),
    /// Some registers that are repeated together.
    Block { name: String, about: String, offset: u64, items: Vec<Item>, many: Option<(u64, u64)> },
}

impl Item {
    pub fn offset(&self) -> u64 {
        match self {
            Item::Register(r) => r.offset,
            Item::Block { offset, .. } => *offset,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Peripheral {
    pub name: String,
    pub about: String,
    pub base: u64,
    pub items: Vec<Item>,
    /// It has the registers of this other one.
    pub like: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Device {
    pub name: String,
    pub peripherals: Vec<Peripheral>,
}

/// `0x1F`, `31`, `#11111` and `0b11111`.
pub fn number(text: &str) -> Option<u64> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).ok();
    }
    if let Some(bits) = lower.strip_prefix('#').or(lower.strip_prefix("0b")) {
        return u64::from_str_radix(&bits.replace('x', "0"), 2).ok();
    }
    t.parse().ok()
}

/// A name that Carla takes: what isn't a letter, a number or `_` becomes `_`.
pub fn clean(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let mut out = out.trim_end_matches('_').to_string();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    if crate::lsp::docs::KEYWORDS.contains(&out.as_str()) || matches!(out.as_str(), "ro" | "wo" | "rw" | "w1c" | "nullptr" | "sizeof") {
        out.push('_');
    }
    out
}

/// The same name for the second time gets a number.
pub fn unique(name: String, used: &mut HashSet<String>) -> String {
    let mut now = name.clone();
    let mut n = 2;
    while !used.insert(now.clone()) {
        now = format!("{name}_{n}");
        n += 1;
    }
    now
}

pub fn read(text: &str) -> Result<Device, String> {
    let root = xml::parse(text)?;
    match root.name.as_str() {
        "device" => svd::read(&root),
        "avr-tools-device-file" => atdf::read(&root),
        other => Err(format!("it isn't an SVD nor an ATDF: it starts with `<{other}>`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str, only: &[&str]) -> String {
        let only: Vec<String> = only.iter().map(|s| s.to_string()).collect();
        code::write(&read(text).unwrap(), "x", &only).unwrap()
    }

    #[test]
    fn svd() {
        let text = r#"<?xml version="1.0"?><device><name>X1</name><size>0x20</size><resetValue>0x4</resetValue><peripherals>
          <peripheral><name>DMA</name><baseAddress>0x40000000</baseAddress><description>Moves "things" &amp; more</description><registers>
            <register><name>SR</name><addressOffset>0</addressOffset><fields>
              <field><name>DONE</name><bitOffset>0</bitOffset><bitWidth>1</bitWidth><modifiedWriteValues>oneToClear</modifiedWriteValues></field>
              <field><name>MODE</name><lsb>1</lsb><msb>2</msb><enumeratedValues>
                <enumeratedValue><name>off</name><value>0</value></enumeratedValue><enumeratedValue><name>2x</name><value>#10</value></enumeratedValue>
              </enumeratedValues></field>
              <field><name>BUSY</name><bitRange>[31:31]</bitRange><access>read-only</access></field>
              <field><name>ALSO</name><bitRange>[2:2]</bitRange></field>
            </fields></register>
            <register><dim>2</dim><dimIncrement>4</dimIncrement><dimIndex>A,B</dimIndex><name>KEY%s</name><addressOffset>4</addressOffset><access>write-only</access></register>
            <cluster><dim>3</dim><dimIncrement>0x10</dimIncrement><name>CH[%s]</name><addressOffset>0x20</addressOffset>
              <register><name>fn</name><addressOffset>0</addressOffset><size>16</size></register></cluster>
          </registers></peripheral>
          <peripheral derivedFrom="DMA"><name>DMA2</name><baseAddress>0x40001000</baseAddress></peripheral>
        </peripherals></device>"#;
        let all = code(text, &[]);
        for line in [
            "using DMA_SR_MODE = enum { off = 0, _2x = 2 };",
            "    0: w1c DONE,",
            "    1..=2: MODE DMA_SR_MODE = 2 as DMA_SR_MODE,",
            "    -- 2: ALSO is over the one before",
            "    31: ro BUSY,",
            "    0x4: wo KEYA uint32,",
            "    0x8: wo KEYB uint32,",
            "    0x0: fn_ uint16,",
            "    0x20: CH .[DMA_CH_REGS; 3] step 0x10,",
            "our const DMA := reg[mem, 0x40000000, DMA_REGS];      -- Moves 'things' & more",
            "our const DMA2 := reg[mem, 0x40001000, DMA_REGS];",
        ] {
            assert!(all.contains(line), "no `{line}` in\n{all}");
        }
        assert!(!code(text, &["DMA2"]).contains("our const DMA :="));
        let device = read(text).unwrap();
        assert!(code::write(&device, "x", &["UART".to_string()]).unwrap_err().contains("DMA, DMA2"));
    }

    #[test]
    fn atdf() {
        let text = r#"<avr-tools-device-file><devices><device name="T1"><peripherals><module name="USART"><instance name="U0" caption="Serial">
            <register-group name="U0" name-in-module="U0" offset="0" address-space="data"/></instance></module></peripherals></device></devices>
          <modules><module name="USART"><register-group name="U0">
            <register name="UCSR0A" offset="0xC0" size="1"><bitfield name="TXC0" mask="0x40"/><bitfield name="UDRE0" mask="0x20"/><bitfield name="WDP" mask="0x07"/></register>
            <register name="UCSR0C" offset="0xC2" size="1"><bitfield name="UPM0" mask="0x30" values="P"/><bitfield name="SPLIT" mask="0x81"/></register>
            <register name="UBRR0" offset="0xC4" size="2"/></register-group>
            <value-group name="P"><value name="VAL_0x00" caption="Disabled" value="0"/><value name="VAL_0x02" caption="Even, on" value="2"/></value-group>
          </module></modules></avr-tools-device-file>"#;
        let all = code(text, &[]);
        for line in [
            "    5: ro UDRE0,",
            "    6: w1c TXC0,",
            "using U0_UCSR0C_UPM0 = enum { DISABLED = 0, EVEN_ON = 2 };",
            "    0: SPLIT_0,",
            "    7: SPLIT_1,",
            "    0x4: UBRR0 uint16,",
            "our const U0 := reg[mem, 0xc0, U0_REGS];      -- Serial",
        ] {
            assert!(all.contains(line), "no `{line}` in\n{all}");
        }
    }

    #[test]
    fn broken() {
        for text in ["", "<a>", "<a></b>", "<a b></a>", "<html></html>", "<device></device>", "<a", "<!-- x"] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
