//! Where the device is, as `std/core/location.mos` asks for it.

use mosaic_abi::{NoLocation, Place};
use mosaic_scene::Str;

/// Something about the place of the device that takes time. The answer is [`Located`].
#[derive(Clone, PartialEq, Debug)]
pub enum LocationCall {
    /// Asks the person if nobody has yet. The answer is [`Located::Allowed`] or [`Located::Not`].
    Allowed {
        /// More than a few kilometers are needed.
        exact: bool,
        /// Why the program wants it, on systems that don't say it themselves.
        reason: Str,
    },
    /// Waits for a place that was measured after a moment. Nothing is measured while no window can be seen. The answer is [`Located::At`] or [`Located::Not`].
    Measured {
        /// More than a few kilometers are needed.
        exact: bool,
        /// In ms since 1970.
        since: f64,
    },
}

/// What the system says about it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Located {
    /// The program may know it.
    Allowed,
    /// Here it is.
    At(Place),
    /// There will be nothing.
    Not(NoLocation),
}
