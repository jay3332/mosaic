//! What the system decodes: AAC on all of them, and much more on most. Such a decoder isn't part of the program, so it costs
//! nothing, and whoever made the system has paid for its patents.

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod gstreamer;

use super::{Error, Input, Stream};

/// Asks the system for a decoder.
pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    return gstreamer::open(input);
    #[allow(unreachable_code)]
    {
        drop(input);
        Err(Error::Unknown)
    }
}

/// The frame at a time in nanoseconds.
fn frame_at(nanoseconds: u64, rate: u32) -> u64 {
    let frame = (u128::from(nanoseconds) * u128::from(rate) + 500_000_000) / 1_000_000_000;
    u64::try_from(frame).unwrap_or(u64::MAX)
}

/// When a frame begins, in nanoseconds.
fn time_of(frame: u64, rate: u32) -> u64 {
    let time = (u128::from(frame) * 1_000_000_000).div_ceil(u128::from(rate));
    u64::try_from(time).unwrap_or(u64::MAX)
}
