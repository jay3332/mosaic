//! Calls with every picture of the display.

use objc2::rc::Retained;
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::CADisplayLink;

/// A link on the main thread, which calls the view.
pub(crate) struct Link(Retained<CADisplayLink>);

impl Link {
    /// It is paused.
    pub(crate) fn new(link: Retained<CADisplayLink>) -> Self {
        // SAFETY: a valid link. Common modes include those in which the user scrolls something.
        unsafe {
            link.setPaused(true);
            link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
        }
        Self(link)
    }

    pub(crate) fn with(&self, act: impl FnOnce(&CADisplayLink)) {
        act(&self.0);
    }

    pub(crate) fn pause(&self, on: bool) {
        // SAFETY: a valid link.
        unsafe { self.0.setPaused(on) };
    }

    pub(crate) fn end(self) {
        // SAFETY: a valid link. It lets go of the view.
        unsafe { self.0.invalidate() };
    }
}
