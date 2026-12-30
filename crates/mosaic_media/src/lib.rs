//! Sound: decoding, mixing, playing and recording. And the pictures of videos and cameras.

#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;

#[cfg(feature = "about")]
mod about;
#[cfg(feature = "camera")]
mod camera;
mod control;
mod deck;
mod decode;
#[cfg(all(unix, not(target_vendor = "apple")))]
mod dl;
mod output;
#[cfg(any(feature = "picture", feature = "camera"))]
mod picture;
mod play;
#[cfg(feature = "record")]
mod record;
mod source;
mod threads;
#[cfg(windows)]
mod windows;

#[cfg(feature = "about")]
pub use about::About;
#[cfg(all(feature = "camera", target_os = "android"))]
pub use camera::ask_for_camera_with;
#[cfg(feature = "camera")]
pub use camera::{Blind, Camera, Lens, Seen, Shot, Sight, View};
pub use control::{Controls, Program, Shown, Wish};
pub use deck::{Deck, News, Ticket, Told};
pub use decode::{Decoder, Error, Format, Info, Input};
pub use output::{Memory, Output};
#[cfg(any(feature = "picture", feature = "camera"))]
pub use picture::Picture;
pub use play::{Frame, How, Player, Playing, Problem, Sound, State, Track};
#[cfg(all(feature = "record", target_os = "android"))]
pub use record::ask_with;
#[cfg(feature = "record")]
pub use record::{Captured, Microphone, Recording, Recordings, Refusal};
pub use source::Source;
