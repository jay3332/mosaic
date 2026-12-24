//! macOS and iOS: nothing yet.
//!
//! OpenGL is deprecated there, so what is missing is a [`Device`](crate::Device) for Metal: a `CAMetalLayer` for each
//! window, `MTLRenderPipelineState` for pipelines, and [`Shader`](crate::device::Shader) with a third language. Then
//! [`Context`] keeps the `MTLDevice` with its queue, and [`Surface`] the layer, whose drawables take turns: frames are
//! painted on a texture that stays, like in windows that forget their picture. Until then programs use the software
//! renderer.

use std::ffi::{CStr, c_void};

use mosaic_paint::IRect;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

/// There are none of these.
pub(crate) enum Context {}

/// There are none of these.
pub(crate) enum Surface {}

const REASON: &str = "there is no renderer for Metal yet";

impl Context {
    pub unsafe fn new(_: RawDisplayHandle, _: Option<RawWindowHandle>) -> Result<Self, String> {
        Err(REASON.into())
    }

    pub fn is_for(&self, _: &RawDisplayHandle) -> bool {
        match *self {}
    }

    pub fn find(&self, _: &CStr) -> *const c_void {
        match *self {}
    }

    pub unsafe fn surface(&self, _: RawWindowHandle, _: (u32, u32)) -> Result<Surface, String> {
        match *self {}
    }

    pub fn enter(&self, _: Option<&Surface>) -> bool {
        match *self {}
    }
}

impl Surface {
    pub fn resize(&mut self, _: u32, _: u32) {
        match *self {}
    }

    pub fn size(&self, _: (u32, u32)) -> (u32, u32) {
        match *self {}
    }

    pub fn has_ages(&self) -> bool {
        match *self {}
    }

    pub fn age(&self) -> u32 {
        match *self {}
    }

    pub fn limit(&self, _: &[IRect], _: u32) {
        match *self {}
    }

    pub fn show(&self, _: &[IRect], _: u32) -> bool {
        match *self {}
    }
}
