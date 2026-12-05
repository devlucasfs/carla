use crate::compiler::{
    patterns::types::{CarlaType, Variadic},
    symbols::{Signature, Symbols},
};

pub const EXTENSION_PREFIX: &str = "__carla_abi_extension";
pub const OVERLOAD_MARK: &str = "__ov";

impl CarlaType {
    /// `Foo[4]**` -> `Foo_A4_PP`, `|int, int|` -> `T_int_int_E`, `|_|*` -> `Wild_P`
    pub fn abi_name(&self) -> String {
        let mut out = if !self.tuple.is_empty() {
            let inner: Vec<String> = self.tuple.iter().map(|t| t.abi_name()).collect();
            format!("T_{}_E", inner.join("_"))
        } else if let Some(base) = &self.base {
            base.id.clone()
        } else {
            "Wild".to_string()
        };

        for d in &self.dim {
            let l = if *d == -1 { "N" } else { &d.to_string() };
            out.push_str(&format!("_A{}", l));
        }
        for _ in 0..self.levels {
            out.push_str("_P");
        }
        out
    }
}

pub fn extension_symbol(ty: &CarlaType, id: &str) -> String {
    format!("{EXTENSION_PREFIX}_{}_{id}", ty.abi_name())
}

pub fn sym_name_by_abi(syms: &Symbols, id: &str) -> String {
    match syms.extending() {
        Some(ty) => extension_symbol(ty, id),
        None => id.to_string(),
    }
}

pub fn signature_key(sig: &Signature) -> String {
    let mut parts: Vec<String> = sig.fixed.iter().map(|t| t.abi_name()).collect();

    match &sig.variadic {
        Some(Variadic::Typed(t)) => parts.push(format!("Vt_{}", t.abi_name())),
        Some(Variadic::Any) => parts.push("Va".to_string()),
        None => {}
    }

    if parts.is_empty() {
        "void".to_string()
    } else {
        parts.join("__")
    }
}

pub fn overload_symbol(base: &str, sig: &Signature) -> String {
    format!("{base}{OVERLOAD_MARK}_{}", signature_key(sig))
}
