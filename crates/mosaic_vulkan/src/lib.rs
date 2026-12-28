//! Graphics cards through Vulkan, for `mosaic_gpu` and `mosaic_compute`: what painting and kernels have in common.
//!
//! [`Card::all`] finds the cards. The library of Vulkan is only loaded then, so a program also starts where there is none. A [`Device`] is a way to
//! use a card: it has memory, collects commands and starts them. Those that do the same with a card share what is open: [`Shared`]. What is made of
//! them is the matter of others, with the functions in [`vk`].
//!
//! ```no_run
//! use mosaic_vulkan::{Card, Device, Place, vk};
//!
//! let cards = Card::all().unwrap();
//! let card = cards.iter().find(|card| !card.is_software).unwrap();
//! let mut device = Device::open(card, vk::QUEUE_COMPUTE_BIT).unwrap();
//! let list = device.buffer(1000, Place::Card).unwrap();
//! let commands = device.commands().unwrap();
//! // SAFETY: the commands are being collected, and the list is as long as this.
//! unsafe { (device.vk.vkCmdFillBuffer)(commands, list.handle, 0, 1000, 7) };
//! let number = device.submit().unwrap();
//! device.wait(number).unwrap();
//! device.free(list);
//! ```
//!
//! With the feature `check`, which tests turn on, the validation layer of Vulkan looks at every call if it is installed, and a device that goes away
//! ends the test if the layer has said something. The module `check` does that.

// Browsers have nothing of this.
#![cfg(any(unix, windows))]

mod card;
#[cfg(feature = "check")]
pub mod check;
mod device;
mod library;
mod memory;
mod shared;
pub mod vk;

use std::fmt;

pub use card::Card;
pub use device::Device;
pub use memory::{Buffer, Part, Place};
pub use shared::Shared;

/// Why something didn't work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The card was reset, or doesn't answer. Nothing of this device works any more, but a new one may.
    Lost(String),
    /// Only this doesn't work.
    Refused(String),
}

impl Error {
    /// What a result of Vulkan means.
    ///
    /// # Errors
    /// If it is below zero.
    pub fn check(result: i32) -> Result<i32, Self> {
        match result {
            0.. => Ok(result),
            vk::ERROR_DEVICE_LOST => Err(Self::Lost("the graphics card was reset".into())),
            vk::ERROR_OUT_OF_DEVICE_MEMORY
            | vk::ERROR_OUT_OF_HOST_MEMORY
            | vk::ERROR_TOO_MANY_OBJECTS => {
                Err(Self::Refused("the graphics card has no more memory".into()))
            }
            _ => Err(Self::Refused(format!("Vulkan has the error {result}"))),
        }
    }
}

/// What the validation layer has said since the last time. Nothing without the feature `check`.
pub fn messages() -> Vec<String> {
    #[cfg(feature = "check")]
    return check::messages();
    #[cfg(not(feature = "check"))]
    Vec::new()
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (Self::Lost(text) | Self::Refused(text)) = self;
        f.write_str(text)
    }
}

impl std::error::Error for Error {}
