//! The place of each system. `docs/design/secrets.md` says why it is this one.
//!
//! A `Place` belongs to one program. Its `ask` may wait for a person, so it is only called on the thread of a [`Vault`](crate::Vault).

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) use apple::Place;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
pub(crate) use linux::Place;
#[cfg(windows)]
pub(crate) use windows::Place;

/// Android's keys are only there for Java, so `mosaic_rt` gives a [`SealedFile`](crate::SealedFile) to the vault itself.
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    windows,
    all(unix, not(target_vendor = "apple"), not(target_os = "android"))
)))]
pub(crate) struct Place;

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    windows,
    all(unix, not(target_vendor = "apple"), not(target_os = "android"))
)))]
impl Place {
    pub fn new(_: crate::Owner) -> Self {
        Self
    }

    pub fn ask(&mut self, _: &str, _: crate::Ask) -> crate::Told {
        crate::Told::Unsupported
    }
}
