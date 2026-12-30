//! Sound: decoding, mixing and playing.

#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;

#[cfg(feature = "about")]
mod about;
mod control;
mod deck;
mod decode;
#[cfg(all(unix, not(target_vendor = "apple")))]
mod dl;
mod output;
mod play;
mod source;
mod threads;
#[cfg(windows)]
mod windows;

#[cfg(feature = "about")]
pub use about::About;
pub use control::{Controls, Program, Shown, Wish};
pub use deck::{Deck, News, Ticket, Told};
pub use decode::{Decoder, Error, Format, Info, Input};
pub use output::{Memory, Output};
pub use play::{Frame, How, Player, Playing, Problem, Sound, State, Track};
pub use source::Source;
