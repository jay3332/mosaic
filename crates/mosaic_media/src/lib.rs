//! Sound: decoding, mixing and playing.

mod decode;
mod output;
mod play;
mod source;
#[cfg(windows)]
mod windows;

pub use decode::{Decoder, Error, Format, Info, Input};
pub use output::{Memory, Output};
pub use play::{Frame, How, Player, Problem, Sound, State, Track};
pub use source::Source;
