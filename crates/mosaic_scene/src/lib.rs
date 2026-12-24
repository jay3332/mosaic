//! The retained tree behind every Mosaic interface that isn't a web page.
//!
//! A program creates nodes with styles, sets values and listens to events. The scene does everything that needs no
//! program code: styles, layout, text, painting, transitions, hover and press, focus, scrolling, editing and
//! selecting text, and the accessibility tree. `docs/design/runtime.md` says exactly how.

mod event;
mod str;
mod style;
mod value;

pub use event::*;
pub use str::{STATIC, Str, StrHeader};
pub use style::*;
pub use value::*;
