use std::ffi::{CString, c_char};

use crate::{
    commands, compiler::{patterns::types::CarlaType, wide, symbols::{Symbol::{BType, TypeAlias}, Symbols}}, morgana::MorganaType::{Float, Integer, Ptr, UInteger, Void},
};

unsafe extern "C" {
    fn __morgana_arch_sz(
        extensor: *mut c_char
    ) -> usize;

    /// Bits of the biggest integer that the target can operate.
    fn __morgana_int_limit(
        extensor: *mut c_char
    ) -> usize;
}

/// Bits of the biggest integer that `target` can operate.
pub fn int_limit(target: &str) -> i32 {
    let extensor = CString::new(target).unwrap();
    unsafe { __morgana_int_limit(extensor.as_ptr() as *mut c_char) as i32 }
}

/// The wide types are only the ones that the target of this build can operate. A wide float needs
/// integers of twice its size.
fn append_wide(symbols: &mut Symbols) {
    let limit = int_limit(&commands::build::BUILD_EXTENSOR.with(|t| t.borrow().clone()));

    for bits in wide::INT_SIZES.into_iter().filter(|bits| *bits <= limit) {
        symbols.push(&format!("int{bits}"), BType(Integer(bits)));
        symbols.push(&format!("uint{bits}"), BType(UInteger(bits)));
    }
    for bits in wide::FLOAT_SIZES.into_iter().filter(|bits| bits * 2 <= limit) {
        symbols.push(&format!("float{bits}"), BType(Float(bits)));
    }
}

/// Why the type `name` doesn't exist, if it is a wide one.
pub fn missing_wide(name: &str) -> Option<String> {
    let bits: i32 = name.trim_start_matches(char::is_alphabetic).parse().ok()?;
    let known = match name.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "int" | "uint" => wide::INT_SIZES.contains(&bits),
        "float" => wide::FLOAT_SIZES.contains(&bits),
        _ => false,
    };
    let target = commands::build::BUILD_EXTENSOR.with(|t| t.borrow().clone());
    known.then(|| format!("`{name}` doesn't exist in `{target}`: the target can't operate integers that big"))
}

/// Bits of the target's `int`, `uint` and pointers (Morgana's `index_sz` of the extensor).
pub fn word_bits() -> i32 {
    let target = commands::build::BUILD_EXTENSOR.with(|t| t.borrow().clone());
    let extensor = CString::new(target.as_str()).unwrap();
    unsafe { __morgana_arch_sz(extensor.as_ptr() as *mut c_char) as i32 * 8 }
}

pub fn append(symbols: &mut Symbols) {
    symbols.push_scope();

    let sz = unsafe {
        let target = commands::build::BUILD_EXTENSOR.with(|t| t.borrow().clone());
        let extensor = CString::new(target.as_str()).unwrap();
        __morgana_arch_sz(extensor.as_ptr() as *mut c_char) * 8
    };

    symbols.push("int", BType(Integer(sz as i32)));
    symbols.push("uint", BType(UInteger(sz as i32)));

    symbols.push("void", BType(Void));

    symbols.push("generic_ptr", BType(Ptr));
    symbols.push("fn_ref", BType(Ptr));

    symbols.push("char", BType(UInteger(8)));
    symbols.push("bool", BType(Integer(8)));
    symbols.push("int8", BType(Integer(8)));
    symbols.push("uint8", BType(UInteger(8)));
    symbols.push("byte", BType(Integer(8)));
    symbols.push("ibyte", BType(Integer(8)));
    symbols.push("ubyte", BType(UInteger(8)));

    symbols.push("int16", BType(Integer(16)));
    symbols.push("uint16", BType(UInteger(16)));
    symbols.push("short", BType(Integer(16)));
    symbols.push("ishort", BType(Integer(16)));
    symbols.push("ushort", BType(UInteger(16)));

    symbols.push("int32", BType(Integer(32)));
    symbols.push("uint32", BType(UInteger(32)));
    symbols.push("word", BType(Integer(32)));
    symbols.push("iword", BType(Integer(32)));
    symbols.push("uword", BType(UInteger(32)));

    symbols.push("int64", BType(Integer(64)));
    symbols.push("uint64", BType(UInteger(64)));
    symbols.push("long", BType(Integer(64)));
    symbols.push("ilong", BType(Integer(64)));
    symbols.push("ulong", BType(UInteger(64)));

    symbols.push("float16", BType(Float(16)));
    symbols.push("half", BType(Float(16)));
    symbols.push("float32", BType(Float(32)));
    symbols.push("float", BType(Float(32)));
    symbols.push("float64", BType(Float(64)));
    symbols.push("double", BType(Float(64)));

    append_wide(symbols);

    // default aliasses
    let mut copy = symbols.clone();
    symbols.push("c_strz", TypeAlias(
        Box::from(CarlaType::from("byte*", &mut copy))
    ));
}
