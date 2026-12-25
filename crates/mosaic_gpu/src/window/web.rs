//! Browsers: the page has one canvas with a context of WebGL 2, which is always current. Its content stays from frame to
//! frame.

use std::sync::atomic::{AtomicBool, Ordering};

use mosaic_paint::IRect;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

static IS_USED: AtomicBool = AtomicBool::new(false);

/// The context. There is only one at a time, because whoever paints remembers what is bound, and wouldn't hear of others.
pub(crate) struct Context;

/// The canvas.
pub(crate) struct Surface;

impl Context {
    /// # Safety
    /// There is nothing to know. This is unsafe because it is elsewhere.
    pub unsafe fn new(_: RawDisplayHandle, _: Option<RawWindowHandle>) -> Result<Self, String> {
        if IS_USED.swap(true, Ordering::Relaxed) {
            return Err("the canvas is painted by another one".into());
        }
        Ok(Self)
    }

    pub fn is_for(&self, _: &RawDisplayHandle) -> bool {
        true
    }

    /// # Safety
    /// As with `new`.
    pub unsafe fn surface(
        &self,
        _: RawWindowHandle,
        (width, height): (u32, u32),
    ) -> Result<Surface, String> {
        crate::gl::resize_canvas(width, height);
        Ok(Surface)
    }

    pub fn enter(&self, _: Option<&Surface>) -> bool {
        true
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        IS_USED.store(false, Ordering::Relaxed);
    }
}

impl Surface {
    pub fn resize(&mut self, width: u32, height: u32) {
        crate::gl::resize_canvas(width, height);
    }

    pub fn size(&self, expected: (u32, u32)) -> (u32, u32) {
        expected
    }

    pub fn has_ages(&self) -> bool {
        true
    }

    pub fn age(&self) -> u32 {
        1
    }

    pub fn limit(&self, _: &[IRect], _: u32) {}

    pub fn show(&self, _: &[IRect], _: u32) -> bool {
        // Browsers show it when the program returns.
        true
    }
}
