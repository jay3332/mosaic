//! A program that is running, and a tool that looks at it and uses it: what both say to each other, how they find each other, and who may.
//!
//! - A [`Program`] answers a [`Question`] with a [`Moment`]. The stage of `mosaic_tools` is one, and so is a connection to a program that is running.
//! - The [README](https://github.com/jay3332/mosaic/blob/main/crates/mosaic_live/README.md) says what was chosen and why.

mod place;
mod wire;
mod words;

pub use words::{
    Act, Changed, Difference, Differs, Happened, Item, Keys, Look, Lost, Moment, Named, Paint,
    Pixels, Place, Problem, Program, Question, Refused, STATES, Scrolled, Sent, Spot, Stop, Until,
    View, Wait, Window,
};
