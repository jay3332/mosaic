//! Linux and other systems with the same sound servers.
//!
//! PulseAudio is asked first, also where PipeWire takes its place: some systems run PipeWire only for screens and cameras,
//! and then a sound that is given to it is never heard. PipeWire itself comes next, and ALSA for systems without a server.

mod alsa;
mod dl;
mod pipewire;
mod pulse;

use super::{Device, Fill};

/// Opens the first of them that works.
pub(super) fn open(name: &str, fill: impl Fn() -> Fill) -> Option<Box<dyn Device>> {
    pulse::open(name, &fill)
        .or_else(|| pipewire::open(name, &fill))
        .or_else(|| alsa::open(&fill))
}
