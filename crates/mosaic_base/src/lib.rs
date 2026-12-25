//! Spans, symbols, sources and diagnostics shared by every Mosaic crate.
#![forbid(unsafe_code)]

pub mod base64;
pub mod decompose;
pub mod diagnostic;
pub mod index;
pub mod json;
pub mod render;
pub mod source;
pub mod symbol;
pub mod table;

pub use decompose::decompose;
pub use diagnostic::{Diagnostic, Edit, Fix, FixStatus, Label, Severity};
pub use index::{BitSet, Idx, IndexVec};
pub use source::{FileId, LineCol, SourceFile, SourceMap, Span, Text};
pub use symbol::Symbol;
pub use table::{SharedMap, Table};
