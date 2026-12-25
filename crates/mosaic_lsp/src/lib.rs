//! The language server of Mosaic.
//!
//! [`run`] speaks the Language Server Protocol over the standard input and output, which is what editors start `mosaic lsp` for. Everything
//! that it knows about a program comes from `mosaic_check`, and everything about packages and formatting from `mosaic_tools`, so an editor
//! says the same as `mosaic check` does. [`Answers`] gives the same answers to a page, which has neither threads nor a disk.
//!
//! How it works is described in the README of this crate.
#![forbid(unsafe_code)]

mod actions;
mod analysis;
mod answers;
mod capabilities;
mod closed;
mod colors;
#[cfg(test)]
#[path = "../../mosaic_syntax/tests/common/mod.rs"]
mod common;
mod completion;
mod declared;
mod definition;
mod diagnostics;
mod documents;
mod facts;
mod folding;
mod formatting;
mod fuzzy;
mod highlight;
mod hints;
mod hover;
mod library;
mod packages;
mod pictures;
mod preview;
mod protocol;
mod question;
mod references;
mod rename;
mod requests;
mod selection;
mod server;
mod signature;
mod symbols;
mod theme;
mod tokens;
mod transport;
mod uri;
mod walk;

use std::io;

pub use answers::Answers;
pub use server::serve;

/// Serves the editor that has started this program until it is done. Gives whether it has ended the server in the usual way.
pub fn run() -> io::Result<bool> {
    serve(io::BufReader::new(io::stdin()), io::stdout())
}
