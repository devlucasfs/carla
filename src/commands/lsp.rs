#[allow(unused_imports)]
use crate::{command, command_fn, lsp::server, terminal::Command};

command_fn!(lsp(args) {} => {
    server::run();
});

pub const LSP: Command = command! {
    name: "lsp",
    description: "Start the language server, for the editors (it talks by stdin and stdout)",
    since: "26.4",
    example: "",
    flags: {},
    function: lsp,
};
