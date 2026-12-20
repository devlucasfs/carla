use super::Args;
use crate::{
    compiler::{
        abi,
        patterns::{
            expressions::{self, Expr},
            types::{Base, CarlaType, Note},
        },
        symbols::{Symbol::{BType, TypeAlias}, Symbols},
    },
    morgana::MorganaType::{Float, Integer, UInteger},
};

/// `@json(value)` / `@json(pointer)`: the value as JSON, in a new `heap_string` (free it with
/// `.deinit()`). Needs `@import("json")`, which has the runtime half (the writer).
///
/// ```carla
/// using Person = |string `json:"name"`, byte `id:"age"`, int `json:"-"`|;
/// let s := @json(p);          -- {"name":"Lucas","age":14}
/// ```
///
/// * a tuple whose members have `json` or `id` notes is an object. The key is the `json` note,
///   or else the `id` one; `json:"-"` leaves the member out;
/// * a tuple without those notes, or an array, is a JSON array;
/// * `bool`, integers, `string` / `heap_string` and `c_strz` (nil -> `null`) are the leaves.
///
/// The type is walked here, at compile time: the program only has a chain of writer calls, with
/// the offsets and the (already escaped) keys as literals. The value is evaluated once.
pub fn run(args: &Args, syms: &mut Symbols) -> Result<Expr, String> {
    args.expect(1, "@json(value)")?;
    let value = args.value(0, syms)?;
    let mut ty = value.ty();

    // `@json(self)`: what a typed pointer points to
    let base = if ty.levels == 1 && (ty.base.is_some() || !ty.tuple.is_empty()) {
        ty.levels = 0;
        value
    } else {
        expressions::address_value(value)?
    };

    let chain = call("json_begin", vec![expressions::generic_ptr_value(base, syms)?], syms)?;
    let mut out = Writer { chain, text: String::new(), syms };
    out.value(&ty, 0, &ty.to_string())?;
    out.flush()?;

    let Writer { chain, syms, .. } = out;
    call("json_end", vec![chain], syms)
}

/// The writer functions extend `generic_ptr`, so they are found however `json` was imported.
fn call(name: &str, args: Vec<Expr>, syms: &Symbols) -> Result<Expr, String> {
    expressions::extension_call("generic_ptr", name, args, syms)
        .ok_or_else(|| "the JSON writer isn't in scope, use `@import(\"json\")`".to_string())
}

struct Writer<'s> {
    /// Each call takes the writer returned by the previous one: `end(int(text(begin(p), ..), ..))`.
    chain: Expr,
    /// Literal text not emitted yet, so neighbours become a single call.
    text: String,
    syms: &'s Symbols,
}

impl Writer<'_> {
    fn push(&mut self, name: &str, mut args: Vec<Expr>) -> Result<(), String> {
        let chain = std::mem::replace(&mut self.chain, Expr::Nil);
        args.insert(0, chain);
        self.chain = call(name, args, self.syms)?;
        Ok(())
    }

    fn flush(&mut self) -> Result<(), String> {
        if self.text.is_empty() {
            return Ok(());
        }
        // string literals hold one char per byte (see the scanner)
        let bytes: String = std::mem::take(&mut self.text).bytes().map(char::from).collect();
        let text = expressions::cstr_value(bytes, self.syms)?;
        self.push("json_text", vec![text])
    }

    /// A value read at runtime, at `offset` bytes from the start of the root value.
    fn leaf(&mut self, name: &str, offset: i128, size: Option<i128>) -> Result<(), String> {
        self.flush()?;
        let mut args = vec![expressions::ulong_value(offset, self.syms)?];
        if let Some(size) = size {
            args.push(expressions::ulong_value(size, self.syms)?);
        }
        self.push(name, args)
    }

    /// `path` is only used in the error messages.
    fn value(&mut self, ty: &CarlaType, offset: i128, path: &str) -> Result<(), String> {
        let unsupported = |why: &str| {
            Err(format!(
                "`{path}` is a `{}`, {why} (leave it out with the note `json:\"-\"`)",
                ty.to_string()
            ))
        };

        if ty.levels > 0 {
            return unsupported("and pointers can't be serialized");
        }

        if let Some(len) = ty.dim.first() {
            if *len < 0 {
                return unsupported("and an array needs a known size");
            }
            let mut elem = ty.clone();
            elem.dim.remove(0);
            let (stride, _) = expressions::type_layout(&elem)?;
            return self.array((0..*len).map(|i| (&elem, offset + i * stride)), path);
        }

        if !ty.tuple.is_empty() {
            return self.tuple(ty, offset, path);
        }

        let Some(Base { id, symbol }) = &ty.base else {
            return unsupported("which has no JSON form");
        };

        // the std types can be inside a namespace (`io.string`)
        match abi::display_name(id).rsplit('.').next() {
            Some("string" | "heap_string") => return self.leaf("json_string", offset, None),
            Some("c_strz") => return self.leaf("json_cstr", offset, None),
            Some("bool") => return self.leaf("json_bool", offset, None),
            _ => {}
        }

        match symbol {
            TypeAlias(inner) => self.value(inner, offset, path),
            BType(Integer(_) | UInteger(_)) => {
                let (size, _) = expressions::type_layout(ty)?;
                let signed = matches!(symbol, BType(Integer(_)));
                let name = match (size > 8, signed) {
                    (false, true) => "json_int",
                    (false, false) => "json_uint",
                    (true, true) => "json_wide_int",
                    (true, false) => "json_wide_uint",
                };
                self.leaf(name, offset, Some(size))
            }
            BType(Float(_)) => {
                let (size, _) = expressions::type_layout(ty)?;
                self.leaf(if size > 8 { "json_wide_float" } else { "json_float" }, offset, Some(size))
            }
            _ => unsupported("which has no JSON form"),
        }
    }

    fn array<'t>(
        &mut self,
        items: impl Iterator<Item = (&'t CarlaType, i128)>,
        path: &str,
    ) -> Result<(), String> {
        self.text.push('[');
        for (i, (ty, offset)) in items.enumerate() {
            if i > 0 {
                self.text.push(',');
            }
            self.value(ty, offset, &format!("{path}[{i}]"))?;
        }
        self.text.push(']');
        Ok(())
    }

    fn tuple(&mut self, ty: &CarlaType, offset: i128, path: &str) -> Result<(), String> {
        let offsets = expressions::tuple_offsets(&ty.tuple)?;
        let items = ty.tuple.iter().zip(offsets.iter().map(|o| offset + o));

        let names: Vec<Option<&str>> = (0..ty.tuple.len())
            .map(|i| ty.notes.get(i).and_then(Option::as_ref).and_then(key))
            .collect();

        if names.iter().all(Option::is_none) {
            return self.array(items, path);
        }

        let mut seen: Vec<&str> = vec![];
        self.text.push('{');

        for (i, ((item, at), name)) in items.zip(names).enumerate() {
            let Some(name) = name else {
                return Err(format!(
                    "member {i} of `{path}` has no name: give it a `json:\"...\"` or `id:\"...\"` note"
                ));
            };
            if name == "-" {
                continue;
            }
            if name.is_empty() || name.contains(',') {
                return Err(format!(
                    "member {i} of `{path}`: `{name}` isn't a valid key (it can't be empty, and \
                     options like `,omitempty` don't exist)"
                ));
            }
            if seen.contains(&name) {
                return Err(format!("two members of `{path}` have the key `{name}`"));
            }
            if !seen.is_empty() {
                self.text.push(',');
            }
            seen.push(name);

            self.text.push_str(&quote(name));
            self.text.push(':');
            self.value(item, at, &format!("{path}.{name}"))?;
        }

        self.text.push('}');
        Ok(())
    }
}

/// The key of a member: its `json` note, or else its `id` one.
fn key(note: &Note) -> Option<&str> {
    note.get("json").or_else(|| note.get("id"))
}

fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
