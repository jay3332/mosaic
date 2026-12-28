//! Lexer, parser, syntax tree and formatter for Mosaic.
//!
//! [`parse`] turns a file into an [`ast::Module`], its tokens and comments, and diagnostics. It never fails and
//! never panics: broken input gives a partial tree and says what is wrong.
#![forbid(unsafe_code)]

pub mod ast;
pub mod codes;
mod compose;
pub mod format;
pub mod lexer;
mod parser;
pub mod token;
pub mod tree;

pub use format::{format, format_parsed, format_range};
pub use lexer::{decode, lex};
pub use parser::{
    MAX_DEPTH, Parsed, block_as_argument, handler_like_property, parse, parse_expr, parse_type,
};
