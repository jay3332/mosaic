//! Where the sound goes.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod linux;
mod memory;
mod nothing;
#[cfg(windows)]
mod windows;

pub use memory::Memory;

use std::time::Instant;

use crate::play::Frame;

/// Writes what is to be heard next. It is called from the thread that sounds, and never waits. `false` if nothing was written,
/// which is only for those who can wait.
pub(crate) type Fill = Box<dyn FnMut(&mut [Frame], Moment) -> bool + Send>;

/// What a device knows when it asks for more.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    /// How many frames it takes in a second.
    pub rate: u32,
    /// How many frames are heard before the first of these.
    pub latency: u32,
    /// Whether it would rather wait than hear silence when a player isn't fast enough.
    pub can_wait: bool,
}

/// An open device. It asks for frames until it is dropped.
pub(crate) trait Device: Send {
    /// How many frames it takes in a second.
    fn rate(&self) -> u32;

    /// Whether it is gone, or no longer the one that the person has chosen.
    fn is_lost(&self) -> bool {
        false
    }
}

/// Where the sound goes.
#[derive(Clone, Debug, Default)]
pub enum Output {
    /// The speaker or the headphones that the person has chosen.
    #[default]
    System,
    /// Into memory, as fast as somebody asks for it: for tests.
    Memory(Memory),
}

impl Output {
    /// The time by which sounds begin.
    pub(crate) fn now(&self) -> Instant {
        match self {
            Self::System => Instant::now(),
            Self::Memory(memory) => memory.now(),
        }
    }

    /// Opens it. Without any device, the time still passes and nothing is heard.
    pub(crate) fn open(&self, name: &str, fill: impl Fn() -> Fill) -> (Box<dyn Device>, IsReal) {
        match self {
            Self::Memory(memory) => (memory.open(fill()), IsReal::Yes),
            Self::System => {
                #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
                let device = linux::open(name, &fill);
                #[cfg(windows)]
                let device = windows::open(name, &fill);
                #[cfg(target_vendor = "apple")]
                let device = apple::open(&fill);
                #[cfg(target_os = "android")]
                let device = android::open(&fill);
                #[cfg(not(any(unix, windows)))]
                let device: Option<Box<dyn Device>> = None;
                // Only some systems show it.
                let _ = name;
                match device {
                    Some(device) => (device, IsReal::Yes),
                    None => (nothing::open(fill()), IsReal::No),
                }
            }
        }
    }
}

/// Whether a device can be heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IsReal {
    Yes,
    /// There is none at the moment, so it should be tried again.
    No,
}
