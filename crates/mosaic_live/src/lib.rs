//! A program that is running, and a tool that looks at it and uses it: what both say to each other, how they find each other, and who may.
//!
//! - A [`Program`] answers a [`Question`] with a [`Moment`]. The stage of `mosaic_tools` is one, and so is a connection to a program that is running.
//! - The [README](https://github.com/jay3332/mosaic/blob/main/crates/mosaic_live/README.md) says what was chosen and why.

mod connection;
mod door;
mod numbers;
mod patience;
mod place;
#[cfg(all(test, any(unix, windows)))]
mod tests;
mod wire;
mod words;

pub use connection::{Apps, Connection, apps};
pub use door::{Asked, Door};
pub use patience::PATIENCE;
pub use place::{Places, VARIABLE};
pub use words::{
    Act, Cell, CellKind, Changed, Difference, Differs, Handed, Happened, Held, Hello, Instance,
    Item, Keys, Logged, Look, Lost, Moment, Named, Open, Paint, Pixels, Place, Problem, Program,
    Question, Refused, STATES, Scrolled, Sent, Spot, Stop, Until, View, WORDS, Wait, Waited,
    Window,
};
