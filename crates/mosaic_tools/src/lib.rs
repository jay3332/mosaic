//! What the `mosaic` program does, as a library: the program itself, the language server and the server for agents all use this,
//! so they always agree.
//!
//! - A [`Workspace`] is a package that is open and checked in memory, with what editors have changed in it.
//! - Every command gives an [`Answer`]: plain data with a form for people, one for programs, and the number that a program ends
//!   with. When there is none, it gives a [`Failure`], which says what to do.
//! - A [`stage`] shows a component or a whole app without a window, for everything that looks at programs or uses them. [`live`] is what it
//!   has in common with a program in a window.
//! - Text for people is written with a [`Style`], which knows whether there are colors and how much fits in a line.

#![forbid(unsafe_code)]

pub mod answer;
pub mod audit;
#[cfg(not(target_family = "wasm"))]
pub mod bind;
#[cfg(not(target_family = "wasm"))]
pub mod build;
pub mod declarations;
pub mod dependencies;
// It needs `git`, and a folder for what that gives.
#[cfg(not(target_family = "wasm"))]
pub mod diff;
pub mod docs;
// It looks for programs that are installed, and a browser has none.
#[cfg(not(target_family = "wasm"))]
pub mod doctor;
pub mod explain;
pub mod files;
pub mod fix;
pub mod fonts;
pub mod format;
pub mod icons;
pub mod languages;
pub mod live;
pub mod new;
pub mod outline;
pub mod packages;
pub mod position;
pub mod profile;
pub mod prove;
#[cfg(not(target_family = "wasm"))]
pub mod publish;
pub mod report;
// It writes into a terminal, starts programs and waits for files, and a browser has none of them.
#[cfg(not(target_family = "wasm"))]
pub mod run;
mod search;
// Compression comes with `mosaic_bundle`. In the browser, the playground has its own.
#[cfg(not(target_family = "wasm"))]
pub mod share;
pub mod stage;
pub mod states;
pub mod style;
pub mod test;
#[cfg(test)]
mod testing;
pub mod watch;
pub mod why;
pub mod workspace;

pub use answer::{Answer, Exit, Failure};
pub use mosaic_check::{Project, package::Loader};
pub use report::{Report, View};
pub use style::{Color, Style};
pub use workspace::Workspace;
