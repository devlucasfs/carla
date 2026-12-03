use std::ffi::{CString, c_char};

use crate::{
    commands, compiler::{patterns::types::CarlaType, symbols::{Symbol::{BType, TypeAlias}, Symbols}}, morgana::MorganaType::{Integer, Ptr, UInteger, Void},
};

unsafe extern "C" {
    fn __morgana_arch_sz(
        extensor: *mut c_char
    ) -> usize;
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

    // default aliasses
    let mut copy = symbols.clone();
    symbols.push("c_strz", TypeAlias(
        Box::from(CarlaType::from("byte*", &mut copy))
    ));
}
