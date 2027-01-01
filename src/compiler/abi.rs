use crate::compiler::{
    patterns::types::{CarlaType, Variadic},
    symbols::{Signature, Symbols},
};

/// What every name made here starts with.
pub const PREFIX: &str = "__carla_abi_";
pub const EXTENSION_PREFIX: &str = "__carla_abi_extension";
pub const NAMESPACE_PREFIX: &str = "__carla_abi_ns";
pub const OVERLOAD_MARK: &str = "__ov";

impl CarlaType {
    /// `Foo[4]**` -> `Foo_A4_PP`, `|int, int|` -> `T_int_int_E`, `|_|*` -> `Wild_P`
    pub fn abi_name(&self) -> String {
        let mut out = if !self.tuple.is_empty() {
            let inner: Vec<String> = self.tuple.iter().map(|t| t.abi_name()).collect();
            format!("T_{}_E", inner.join("_"))
        } else if let Some(pointer) = self.pointer_inside() {
            pointer.abi_name()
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

/// `a.b.print` -> `__carla_abi_ns_1a1b_print`.
///
/// Each segment is prefixed with its length, so `a.bc` (`1a2bc`) and `ab.c` (`2ab1c`) never
/// collide, and an identifier can't start with a digit, so the parse back is unambiguous.
pub fn namespace_symbol(path: &[String], id: &str) -> String {
    let mut out = format!("{NAMESPACE_PREFIX}_");
    for seg in path {
        out.push_str(&seg.len().to_string());
        out.push_str(seg);
    }
    out.push('_');
    out.push_str(id);
    out
}

/// The inverse of `namespace_symbol`, for error messages: `__carla_abi_ns_1a1b_print` -> `a.b.print`.
/// The namespace of a file has a name that nobody wrote, so it isn't there. Any other name comes back unchanged.
pub fn display_name(symbol: &str) -> String {
    let Some(rest) = symbol.strip_prefix(NAMESPACE_PREFIX).and_then(|r| r.strip_prefix('_')) else {
        return symbol.to_string();
    };

    let bytes = rest.as_bytes();
    let mut i = 0;
    let mut parts: Vec<&str> = vec![];

    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let Ok(len) = rest[start..i].parse::<usize>() else {
            return symbol.to_string();
        };
        let Some(seg) = rest.get(i..i + len) else {
            return symbol.to_string();
        };
        let of_a_file = seg.len() == 33 && seg.starts_with('n') && seg[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if !of_a_file {
            parts.push(seg);
        }
        i += len;
    }

    match rest.get(i..).and_then(|r| r.strip_prefix('_')) {
        Some(id) if i > 0 => {
            parts.push(id);
            parts.join(".")
        }
        _ => symbol.to_string(),
    }
}

/// The name a declaration is registered under:
///   * inside `extend T { .. }`  -> the extension symbol of `T` (namespaces don't change it:
///     an extension belongs to its type, and `value.f()` must find it from anywhere);
///   * when another file has the same name in the same place -> the one that `Modules` gave it;
///   * inside `namespace a { .. }` -> `namespace_symbol(["a"], id)`;
///   * anywhere else             -> `id` itself.
pub fn sym_name_by_abi(syms: &Symbols, id: &str) -> String {
    let moved = || syms.modules.moved(syms.namespace_path(), id).filter(|_| !syms.is_local());
    match syms.extending() {
        Some(ty) => extension_symbol(ty, id),
        None if moved().is_some() => moved().cloned().unwrap_or_default(),
        None if !syms.namespace_path().is_empty() => namespace_symbol(syms.namespace_path(), id),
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
