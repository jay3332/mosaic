//! Browsers: the page has one canvas with a context of WebGL 2, which is always current. Its content stays from frame to
//! frame.

use mosaic_paint::IRect;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

/// The context.
pub(crate) struct Context;

/// The canvas.
pub(crate) struct Surface;

impl Context {
    /// # Safety
    /// There is nothing to know. This is unsafe because it is elsewhere.
    pub unsafe fn new(_: RawDisplayHandle, _: Option<RawWindowHandle>) -> Result<Self, String> {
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
