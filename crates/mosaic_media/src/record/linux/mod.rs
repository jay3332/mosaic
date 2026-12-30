//! Linux and other systems with the same sound servers, asked in the same order as for output. Nobody asks the person there: a program that has the
//! server has the microphone.

mod alsa;
mod pipewire;
mod pulse;

use super::{Device, Refusal, Take};

/// A server that is there has the last word: what it doesn't know, the next one doesn't have either.
pub(super) fn open(name: &str, take: Take) -> Result<Box<dyn Device>, Refusal> {
    let take = match pulse::open(name, take) {
        Ok(opened) => return opened,
        Err(take) => take,
    };
    let take = match pipewire::open(name, take) {
        Ok(opened) => return opened,
        Err(take) => take,
    };
    alsa::open(take)
}
