//! Pictures of videos and cameras.
//!
//! A system gives brightness and color, and [`convert`] makes the pixels of them. A [`reel::Reel`] shows the pictures of a video in time.

#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(target_vendor = "apple")]
#[cfg_attr(not(feature = "picture"), allow(dead_code))]
pub(crate) mod apple;
pub(crate) mod convert;
#[cfg(feature = "picture")]
pub(crate) mod reel;

use std::time::Duration;

use crate::decode::Error;
use convert::Planes;

/// The most pixels of a picture: a file can't ask for any amount of memory.
#[cfg(feature = "picture")]
pub(crate) const MOST_PIXELS: usize = 4096 * 2304;

/// A picture as painters have it: red in the lowest byte of each pixel, then green, blue and 255, row by row from the top.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Picture {
    /// Pixels in a row.
    pub width: u32,
    /// How many rows there are.
    pub height: u32,
    /// All of them.
    pub pixels: Vec<u32>,
}

/// A decoder of the system for the pictures of a video.
#[cfg_attr(not(feature = "picture"), allow(dead_code))]
pub(crate) trait Frames: Send {
    /// How long the video is, if that is known.
    fn length(&self) -> Option<Duration>;

    /// By how many quarters its pictures have to be turned to the right.
    fn quarters(&self) -> u8 {
        0
    }

    /// Shows the next picture, with the time at which it is to be seen. `false` at the end.
    fn next(&mut self, see: &mut dyn FnMut(Duration, &Planes<'_>)) -> Result<bool, Error>;

    /// Goes on with the picture that is seen at this time, or with one before it.
    fn seek(&mut self, to: Duration) -> Result<(), Error>;
}

/// Asks the system for a decoder.
#[cfg(feature = "picture")]
pub(crate) fn open(input: Box<dyn crate::Input>) -> Result<Box<dyn Frames>, Error> {
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    return crate::decode::system::gstreamer::pictures::open(input);
    #[cfg(windows)]
    return crate::decode::system::windows::pictures::open(input);
    #[cfg(target_vendor = "apple")]
    return apple::open(input);
    #[cfg(target_os = "android")]
    return crate::decode::system::android::pictures::open(input);
    #[allow(unreachable_code)]
    {
        drop(input);
        Err(Error::Unsupported)
    }
}
