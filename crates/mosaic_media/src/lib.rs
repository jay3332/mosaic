//! Sound: decoding, mixing and playing.

mod control;
mod decode;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod linux;
mod output;
mod play;
mod source;
#[cfg(windows)]
mod windows;

pub use control::{Controls, Program, Shown, Wish};
pub use decode::{Decoder, Error, Format, Info, Input};
pub use output::{Memory, Output};
pub use play::{Frame, How, Player, Problem, Sound, State, Track};
pub use source::Source;
