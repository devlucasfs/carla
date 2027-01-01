use std::{cell::RefCell, collections::HashSet, path::Path};

use colorize::AnsiColor;

use crate::{
    compiler::{
        iterator::ContextIterator, nesting::Context::Common, node::Node, probe::{self, Loc}, scanner::{
            BinOP::IterConcat,
            Keywords::{Break, Concept, Const, Constexpr, Continue, Defer, Export, Extend, Extern, Fn, For, If, Let, Namespace, Repeat, Return, SetSymbol, Switch, Unfold, Unsafe, Using, Volatile, While}, Token, TokenKind::{BinaryOperator, Identifier, Keyword, Semi, Sign, Wild}, file_path,
        }, symbols::{DENIED_HERE, Symbols},
    }, utils::compiler_outputs::CompilerOutputs,
};

pub mod assign;
pub mod constexpr;
pub mod concept;
pub mod concept_fn;
pub mod conditional;
pub mod constant;
pub mod binding;
pub mod flow;
pub mod for_loop;
pub mod while_loop;
pub mod import;
pub mod incdec;
pub mod body;
pub mod declaration;
pub mod namespace;
pub mod defer;
pub mod expressions;
pub mod extend;
pub mod r#extern;
pub mod lambda;
pub mod export;
pub mod set_symbol;
pub mod switch;
pub mod types;
pub mod reg;
pub mod ret;
pub mod jump;
pub mod unfold;
pub mod using;
pub mod volatile;
pub mod bits;

macro_rules! try_pattern {
    ($iterator:expr, $errors:expr, $origin:expr, $result:expr) => {
        let backup = $iterator.position();
        match $result {
            Ok(value) => return Some(value),
            Err(err) => {
                $errors.push(($origin, err.to_string()));
                $iterator.def(backup);
            }
        }
    };
}

fn lexeme_width(line: &str, column: usize) -> usize {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut chars = line.chars().skip(column.saturating_sub(1));

    let Some(first) = chars.next() else {
        return 1;
    };

    if first == '"' {
        let rest = chars.take_while(|c| *c != '"').count();
        return rest + 2;
    }

    if is_word(first) || first == '@' {
        return 1 + chars.take_while(|c| is_word(*c)).count();
    }

    1
}

/// Shows a warning at `token`, once, if the code is of the user: nobody can change the libraries.
pub fn warn(token: &Token, message: &str) {
    thread_local! {
        /// A statement can be parsed more than once.
        static SEEN: RefCell<HashSet<Loc>> = RefCell::new(HashSet::new());
    }
    let at = Loc::from(token);
    if probe::is_library(token.file) || !SEEN.with(|s| s.borrow_mut().insert(at)) || probe::warn(at, message) {
        return;
    }

    let path = file_path(token.file);
    let (line, column) = (token.line.max(1) as usize, token.column.max(1) as usize);
    let short = std::env::current_dir().ok().and_then(|d| Path::new(path).strip_prefix(d).ok());
    let mut out = format!("{message}\n  {} {}:{line}:{column}", "-->".blue().bold(), short.unwrap_or(Path::new(path)).display());

    let source = std::fs::read_to_string(path).unwrap_or_default();
    if let Some(raw) = source.lines().nth(line - 1) {
        let indent: usize = raw.chars().take(column - 1).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        let (number, bar) = (line.to_string(), "|".blue().bold());
        out += &format!(
            "\n{} {bar} {}\n{} {bar} {}{}",
            number.clone().blue().bold(),
            raw.replace('\t', "    "),
            " ".repeat(number.len()),
            " ".repeat(indent),
            "^".repeat(lexeme_width(raw, column)).yellow().bold(),
        );
    }
    CompilerOutputs::warn(out);
}

fn render_syntax_error(path: &str, token: &Token, errors: &[(&str, String)]) -> String {
    // more than one parser can say it, some of them with something before
    let denied = errors.iter().filter(|(_, message)| message.contains(DENIED_HERE)).min_by_key(|(_, m)| m.len());
    let title = match denied {
        Some((_, message)) => message.as_str(),
        None => "unknown pattern",
    };
    let line_no = token.line.max(1) as usize;
    let col = token.column.max(1) as usize;

    let source = std::fs::read_to_string(path).ok();
    let lines: Vec<&str> = source
        .as_deref()
        .map(|s| s.lines().collect())
        .unwrap_or_default();

    let width = (line_no + 1).to_string().len();
    let pad = " ".repeat(width);
    let bar = "|".blue().bold();

    let mut out = String::new();

    let cwd = std::env::current_dir().unwrap();
    let relative_path = Path::new(path).strip_prefix(&cwd);
    let relative_str = relative_path.unwrap_or(Path::new(path)).to_str().unwrap();

    out += &format!(
        "{}: {}\n",
        "error".red().bold(),
        title.to_string().bold()
    );
    out += &format!(
        "{}{} {}:{}:{}\n",
        pad,
        "-->".blue().bold(),
        relative_str,
        line_no,
        col
    );
    out += &format!("{} {}\n", pad, bar);

    if lines.get(line_no - 1).is_some() {
        for n in line_no.saturating_sub(1).max(1)..=line_no {
            let raw = lines[n - 1];
            out += &format!(
                "{} {} {}\n",
                format!("{:>w$}", n, w = width).blue().bold(),
                bar,
                raw.replace('\t', "    ")
            );

            if n == line_no {
                // tabs viram 4 espaços na exibição, então o recuo precisa acompanhar
                let indent: usize = raw
                    .chars()
                    .take(col - 1)
                    .map(|c| if c == '\t' { 4 } else { 1 })
                    .sum();

                out += &format!(
                    "{} {} {}{} {}\n",
                    pad,
                    bar,
                    " ".repeat(indent),
                    "^".repeat(lexeme_width(raw, col)).red().bold(),
                    format!("token: {:?}", token.kind).red()
                );
            }
        }
    } else {
        out += &format!(
            "{} {} {}\n",
            pad,
            bar,
            format!("(could not read line {} of {})", line_no, path).grey()
        );
        out += &format!("{} {} token: {:?}\n", pad, bar, token.kind);
    }

    out += &format!("{} {}\n", pad, bar);
    out += &format!(
        "{} {} {} {:?} at {}:{}:{}\n",
        pad,
        "=".blue().bold(),
        "note:".bold(),
        token.kind,
        relative_str,
        line_no,
        col
    );

    if !errors.is_empty() && denied.is_none() {
        out += &format!(
            "{} {} {}\n",
            pad,
            "=".blue().bold(),
            "all parsers tried:".bold()
        );
        for (origin, msg) in errors {
            out += &format!(
                "{}   └─ {} - {}\n",
                pad,
                msg.clone().yellow(),
                format!("(By. {})", origin.to_string().italic()).grey().bold()
            );
        }
    }

    out
}

pub fn handler(
    iterator: &mut ContextIterator<'_>,
    syms: &mut Symbols,
    token: &Token,
) -> Option<Node> {
    run(iterator, syms, token, false)
}

/// What comes after the `:=` or the `=` of a declaration: there, an `if` is a value and a call is used.
pub fn initial_value(
    iterator: &mut ContextIterator<'_>,
    syms: &mut Symbols,
    token: &Token,
) -> Option<Node> {
    run(iterator, syms, token, true)
}

fn run(
    iterator: &mut ContextIterator<'_>,
    syms: &mut Symbols,
    token: &Token,
    initial: bool,
) -> Option<Node> {
    let caller = syms.modules.enter(token.file);
    probe::here(token.into());
    let node = statement(iterator, syms, token, initial);
    syms.modules.leave(caller);
    node
}

/// `unsafe!;`, at the top of a file: a `var` of it can take the name of another variable without a warning.
fn unsafe_file(syms: &mut Symbols, iterator: &mut ContextIterator<'_>) -> Result<Node, String> {
    if syms.is_local() {
        return Err("`unsafe!;` goes at the top of the file; for one function, write `fn() unsafe! { ... }`".into());
    }
    match iterator.next() {
        Some(Common(t)) if t.kind == Semi => {
            syms.mark_unsafe_file();
            Ok(Node::Nop)
        }
        _ => Err("Expected `;` after `unsafe!`".into()),
    }
}

/// The statements about files: `const`, `@import` and the `our` before them.
fn module_statement(
    iterator: &mut ContextIterator<'_>,
    syms: &mut Symbols,
    token: &Token,
) -> Option<Result<Node, String>> {
    let our = matches!(&token.kind, Identifier(id) if id == "our")
        && matches!(
            iterator.peek(),
            Some(Common(t)) if matches!(t.kind, Keyword(Const) | BinaryOperator(IterConcat))
        );
    let kind = match (our, iterator.peek()) {
        (true, Some(Common(t))) => {
            iterator.next();
            &t.kind
        }
        _ => &token.kind,
    };

    match kind {
        Keyword(Const) => Some(constant::work(syms, iterator, our)),
        BinaryOperator(IterConcat) => Some(import::inline(syms, iterator, our)),
        Identifier(id) => match id.as_str() {
            "@_start" => Some(import::start(syms)),
            "@import" => Some(Err("use `..@import(\"lib\");` or `const name := @import(\"lib\");`".into())),
            // for the target of a `constexpr`: `constexpr(runa: ...) { @error("why"); }`
            lambda::DENIED => Some(Err(lambda::denied(iterator).unwrap_or_else(|why| why))),
            "@outside" => Some(Err("an `@outside` goes at the top level of a file".into())),
            _ => None,
        },
        _ => None,
    }
}

fn statement(
    iterator: &mut ContextIterator<'_>,
    syms: &mut Symbols,
    token: &Token,
    initial: bool,
) -> Option<Node> {
    let mut errors = vec![];

    if let Some(result) = module_statement(iterator, syms, token) {
        match result {
            Ok(node) => return Some(node),
            Err(e) => {
                errors.push(("Module parser", e));
                probe::syntax(token, &errors);
                CompilerOutputs::fatal(render_syntax_error(file_path(token.file), token, &errors));
            }
        }
    }

    // `@destruct(p);` and the other statement builtins (see `compiler::builtin`)
    if let Identifier(id) = &token.kind {
        if let Some(run) = crate::compiler::builtin::stmt(id) {
            try_pattern!(iterator, errors, "Builtin statement", {
                let node = crate::compiler::builtin::run_stmt(id, run, syms, iterator);
                // the names of a `@destruct` aren't written in it
                if let Ok(Node::Conditional(conditional::Conditional { init: Some(names), .. })) = &node {
                    let all: Vec<&str> = names.retaken.iter().map(|(_, why)| why.as_str()).collect();
                    if !all.is_empty() {
                        warn(token, &all.join("\n"));
                    }
                }
                node
            });
        }
    }

    if assign::starts(&token.kind) && assign::follows(iterator) {
        try_pattern!(
            iterator,
            errors,
            "Assignment parser",
            assign::work(token, syms, iterator)
        );
    }

    if types::starts_type(token, iterator) {
        try_pattern!(
            iterator,
            errors,
            "Declaration parser",
            declaration::work(token, syms, iterator)
        );

        try_pattern!(
            iterator,
            errors,
            "Type parser",
            types::alone(token, syms, iterator)
        );
    }

    if expressions::starts_with(&token.kind) && token.kind != Keyword(If) {
        try_pattern!(
            iterator,
            errors,
            "Expressions parser",
            expressions::statement(token, syms, iterator, initial)
        );
    }

    match token.kind {
        Keyword(Export) => {
            try_pattern!(
                iterator,
                errors,
                "Exports",
                export::work(token, syms, iterator)
            );
        }

        Keyword(SetSymbol) => {
            try_pattern!(
                iterator,
                errors,
                "Set symbol parser",
                set_symbol::work(token, syms, iterator)
            );
        }

        Keyword(Namespace) => {
            try_pattern!(
                iterator,
                errors,
                "Namespace parser",
                namespace::work(token, syms, iterator)
            );
        }

        Keyword(Constexpr) => {
            try_pattern!(
                iterator,
                errors,
                "Constexpr parser",
                constexpr::work(token, syms, iterator)
            );
        }

        Keyword(Let | crate::compiler::scanner::Keywords::Var) if binding::opens(iterator) => {
            try_pattern!(
                iterator,
                errors,
                "Binding parser",
                binding::statement(syms, iterator, token.kind == Keyword(Let))
            );
        }

        Keyword(Let) => {
            try_pattern!(
                iterator,
                errors,
                "Declaration parser",
                declaration::work(token, syms, iterator)
            );
        }

        Keyword(Extend) => {
            try_pattern!(
                iterator,
                errors,
                "Extensions parser",
                extend::work(token, syms, iterator)
            );
        }

        Keyword(For) => {
            try_pattern!(
                iterator,
                errors,
                "For loop parser",
                for_loop::work(token, syms, iterator)
            );
        }

        Keyword(Volatile) => {
            try_pattern!(iterator, errors, "Volatile parser", volatile::work(syms, iterator));
        }

        Keyword(Unsafe) => {
            try_pattern!(iterator, errors, "Unsafe parser", unsafe_file(syms, iterator));
        }

        Keyword(While) => {
            try_pattern!(
                iterator,
                errors,
                "While loop parser",
                while_loop::work(token, syms, iterator)
            );
        }

        Keyword(Concept) => {
            try_pattern!(
                iterator,
                errors,
                "Concept parser",
                concept::work(token, syms, iterator)
            );
        }

        Keyword(Repeat) => {
            try_pattern!(
                iterator,
                errors,
                "Repeat loop parser",
                while_loop::repeat_work(token, syms, iterator)
            );
        }

        Keyword(Switch) => {
            try_pattern!(
                iterator,
                errors,
                "Switch parser",
                switch::work(token, syms, iterator)
            );
        }

        Keyword(Break) | Keyword(Continue) => {
            try_pattern!(
                iterator,
                errors,
                "Loop operators parser",
                jump::work(token, syms, iterator)
            );
        }

        Keyword(If) if initial => {
            try_pattern!(iterator, errors, "If parser", expressions::initial_if(syms, iterator));
        }

        Keyword(If) => {
            try_pattern!(
                iterator,
                errors,
                "If parser",
                conditional::work(token, syms, iterator)
            );
        }

        Keyword(Fn) => {
            try_pattern!(
                iterator,
                errors,
                "Function parser",
                lambda::work(token, syms, iterator)
            );
        }

        Keyword(Defer) => {
            try_pattern!(
                iterator,
                errors,
                "Defer parser",
                defer::work(token, syms, iterator)
            );
        }

        Keyword(Return) => {
            try_pattern!(
                iterator,
                errors,
                "Return parser",
                ret::work(token, syms, iterator)
            );
        }

        Wild if !initial && matches!(iterator.peek(), Some(Common(t)) if t.kind == Sign) => {
            try_pattern!(iterator, errors, "Ignored value parser", expressions::ignored(syms, iterator));
        }

        Wild => {
            try_pattern!(iterator, errors, "Return parser", ret::wild(iterator));
        }

        Keyword(Using) => {
            try_pattern!(
                iterator,
                errors,
                "Type alias parser",
                using::work(token, syms, iterator)
            );
        }

        Keyword(Extern) => {
            try_pattern!(
                iterator,
                errors,
                "Extern data parser",
                r#extern::work(token, syms, iterator)
            );
        }

        Keyword(Unfold) => {
            try_pattern!(
                iterator,
                errors,
                "Unfold data parser",
                unfold::work(token, syms, iterator)
            );
        }

        _ => {}
    };

    probe::syntax(token, &errors);
    CompilerOutputs::fatal(render_syntax_error(
        file_path(token.file),
        token,
        &errors,
    ));

    None
}
