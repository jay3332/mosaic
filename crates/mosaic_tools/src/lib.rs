//! What the `mosaic` command, editors and coding agents do with programs.
#![forbid(unsafe_code)]

pub mod answer;
pub mod declarations;
pub mod docs;
pub mod files;
pub mod fix;
pub mod format;
pub mod icons;
pub mod outline;
pub mod position;
pub mod report;
mod search;
pub mod style;
#[cfg(test)]
mod testing;
pub mod watch;
pub mod workspace;

pub use answer::{Answer, Exit, Failure};
pub use report::{Report, View};
pub use style::{Color, Style};
pub use workspace::Workspace;
