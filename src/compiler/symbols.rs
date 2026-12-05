use std::{backtrace::Backtrace, collections::HashMap};

use crate::{
    compiler::patterns::{
        lambda::Arg,
        types::{CarlaType, Variadic},
    },
    morgana::MorganaType,
    utils::compiler_outputs::CompilerOutputs,
};

type Stack<T> = Vec<T>;

#[derive(Debug, Clone, PartialEq)]
pub enum Symbol {
    BType(MorganaType),
    TypeAlias(Box<CarlaType>),
    Variable(Option<Box<CarlaType>>, bool, bool),
    ExternFunction(Box<CarlaType>, Vec<Arg>),
    UnfoldFunction(Box<CarlaType>, Vec<Arg>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Signature {
    pub fixed: Vec<CarlaType>,
    pub variadic: Option<Variadic>,
}

impl Signature {
    /// `dyn_len`: `args[0]` is the implicit `ulong N` and is skipped.
    pub fn new(args: &[Arg], dyn_len: bool) -> Self {
        let args = if dyn_len {
            args.get(1..).unwrap_or(&[])
        } else {
            args
        };

        let mut sig = Signature::default();
        for arg in args {
            if arg.variadic.is_some() {
                sig.variadic = arg.variadic.clone();
                continue;
            }

            for _ in &arg.ids {
                sig.fixed.push(arg.ty.as_ref().clone());
            }
        }
        sig
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Overload {
    pub symbol: String,
    pub ret: CarlaType,
    pub sig: Signature,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Symbols {
    stack: Stack<Vec<(String, Symbol)>>,
    extending: Option<CarlaType>,
    loops: usize,
    overloads: HashMap<String, Vec<Overload>>,
    exporting: bool,
}

impl Symbols {
    pub fn new() -> Self {
        Self {
            stack: vec![],
            ..Default::default()
        }
    }

    pub fn extending(&self) -> Option<&CarlaType> {
        self.extending.as_ref()
    }

    pub fn enter_extension(&mut self, ty: CarlaType) {
        self.extending = Some(ty);
    }

    pub fn get_extended(&self) -> Option<CarlaType> {
        self.extending.clone()
    }

    pub fn temporary<T>(
        &mut self,
        vars: &[(String, CarlaType)],
        f: impl FnOnce(&mut Symbols) -> T,
    ) -> T {
        self.push_scope();
        for (name, ty) in vars {
            self.push(
                name,
                Symbol::Variable(Some(Box::new(ty.clone())), true, false),
            );
        }
        let out = f(self);
        self.pop_scope();
        out
    }

    pub fn mark_export(&mut self) {
        self.exporting = true;
    }

    pub fn exporting(&self) -> bool {
        self.exporting
    }

    pub fn clear_export(&mut self) {
        self.exporting = false;
    }

    pub fn overloads_of(&self, base: &str) -> Vec<Overload> {
        self.overloads
            .get(base)
            .map(|all| {
                all.iter()
                    .filter(|o| self.lookup(&o.symbol).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn add_overload(&mut self, base: &str, overload: Overload) {
        self.overloads
            .entry(base.to_string())
            .or_default()
            .push(overload);
    }

    pub fn remove_overload(&mut self, base: &str, symbol: &str) {
        if let Some(all) = self.overloads.get_mut(base) {
            all.retain(|o| o.symbol != symbol);
        }
    }

    pub fn enter_loop(&mut self) {
        self.loops += 1;
    }

    pub fn leave_loop(&mut self) {
        self.loops = self.loops.saturating_sub(1);
    }

    pub fn in_loop(&self) -> bool {
        self.loops > 0
    }

    pub fn leave_extension(&mut self) {
        self.extending = None;
    }

    pub fn push_scope(&mut self) {
        self.stack.push(vec![]);
    }

    pub fn pop_scope(&mut self) {
        self.stack.pop();
    }

    pub fn lookup<T: ToString>(&self, id: T) -> Option<&Symbol> {
        let id = id.to_string();
        for scope in self.stack.iter().rev() {
            for (name, symbol) in scope {
                if name == &id {
                    return Some(symbol);
                }
            }
        }
        None
    }

    pub fn push<T: ToString>(&mut self, id: T, sym: Symbol) {
        let Some(top) = self.stack.last_mut() else {
            eprintln!("Stack trace:\n{}", Backtrace::force_capture());

            CompilerOutputs::fatal_internal(format!(
                "Can't reach the symbol stack top ({})",
                id.to_string()
            ));

            unreachable!()
        };

        top.push((id.to_string(), sym));
    }

    pub fn erase<T: ToString>(&mut self, id: T) {
        let id = id.to_string();

        for scope in self.stack.iter_mut().rev() {
            if let Some(pos) = scope.iter().position(|(name, _)| *name == id) {
                scope.remove(pos);
                return;
            }
        }
    }
}
