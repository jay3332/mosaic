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
