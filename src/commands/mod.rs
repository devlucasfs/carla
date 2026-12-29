use crate::terminal::Command;

pub mod build;
pub mod version;
pub mod upload;
pub mod help;
pub mod init;
pub mod pkg;
pub mod lsp;
pub mod regs;

pub const COMMANDS: &[Command] = &[
    version::VERSION, help::HELP,

    build::BUILD,
    upload::UPLOAD,

    init::INIT, pkg::PKG, regs::REGS,

    lsp::LSP,
];
