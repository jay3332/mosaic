//! Spans, symbols, sources and diagnostics shared by every Mosaic crate.
#![forbid(unsafe_code)]

pub mod diagnostic;
pub mod index;
pub mod json;
pub mod render;
pub mod source;
pub mod symbol;

pub use diagnostic::{Diagnostic, Edit, Fix, FixStatus, Label, Severity};
pub use index::{BitSet, Idx, IndexVec};
pub use source::{FileId, LineCol, SourceFile, SourceMap, Span};
pub use symbol::Symbol;
