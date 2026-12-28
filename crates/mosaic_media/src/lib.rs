//! Sound: decoding, mixing and playing.

#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;

mod control;
mod decode;
#[cfg(all(unix, not(target_vendor = "apple")))]
mod dl;
mod output;
mod play;
mod source;
mod threads;
#[cfg(windows)]
mod windows;

pub use control::{Controls, Program, Shown, Wish};
pub use decode::{Decoder, Error, Format, Info, Input};
pub use output::{Memory, Output};
pub use play::{Frame, How, Player, Playing, Problem, Sound, State, Track};
pub use source::Source;
