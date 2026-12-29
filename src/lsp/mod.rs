//! The language server: `carla lsp`, for the editors.
//!
//! The compiler ends at the first error and has global state, so each check is a process of its own
//! ([`check`]): the server ([`server`]) sends it what the editor has open, and gets the errors and
//! everything that the program declares. The answers come from there ([`index`]), so while the code
//! is broken they are the ones of the last time that it could be read.

pub mod check;
pub mod docs;
mod format;
mod index;
pub mod server;
