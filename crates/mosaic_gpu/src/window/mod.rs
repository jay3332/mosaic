//! Painting in windows.
//!
//! A [`Gpu`] is a connection to a driver, with the textures and shaders that belong to it. Making one takes a while, so
//! all windows share it as far as possible. A [`Window`] shows pictures.
//!
//! On Linux and BSD this uses EGL, for X11 and for Wayland; on Windows a copy of ANGLE next to the program, or WGL. In
//! browsers, the page has one canvas, which `web/gl.js` connects to the program. On macOS and iOS there is nothing yet.

#[cfg(any(windows, all(unix, not(target_vendor = "apple"))))]
mod egl;
#[cfg(any(windows, all(unix, not(target_vendor = "apple"))))]
mod library;
#[cfg(target_vendor = "apple")]
mod metal;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(windows)]
mod wgl;

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use mosaic_paint::{IRect, Pixmap};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::canvas::Canvas;
use crate::damage;
use crate::device::{Format, Info, Load, Target, Texture, TextureInfo};
use crate::renderer::{Renderer, Stats};
use platform::{Context, Surface};

/// Frames that are remembered, for windows whose buffers come back. They have two to four of them.
const HISTORY: usize = 4;

/// What makes contexts on this platform.
#[cfg(all(unix, not(target_vendor = "apple")))]
mod platform {
    pub(super) use super::egl::{Context, Surface};
}
#[cfg(windows)]
mod platform {
    pub(super) use super::wgl::{Context, Surface};
}
#[cfg(target_vendor = "apple")]
mod platform {
    pub(super) use super::metal::{Context, Surface};
}
#[cfg(target_arch = "wasm32")]
mod platform {
    pub(super) use super::web::{Context, Surface};
}

/// The driver was reset or updated, or something else took the graphics processor away. Everything has to be made again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lost;

impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("the graphics processor was reset")
    }
}

impl std::error::Error for Lost {}

/// Whether it is worth trying: a quick look that finds computers which certainly have no graphics processor, because loading
/// a driver that is only software takes time and memory. [`Info::software`] is what really tells.
pub fn has_processor() -> bool {
    if cfg!(any(
        windows,
        target_vendor = "apple",
        target_os = "android",
        target_arch = "wasm32"
    )) {
        return true;
    }
    // Everything with a free driver, NVIDIA's own driver, and Linux inside of Windows.
    ["/dev/dri", "/dev/nvidiactl", "/dev/dxg"]
        .iter()
        .any(|path| std::path::Path::new(path).exists())
}

struct Inner {
    /// Always there until the end.
    renderer: Option<Renderer>,
    context: Context,
    /// By [`Gpu::lose`].
    lost: bool,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let renderer = self.renderer.take();
        if !self.context.enter(None) {
            // Functions of OpenGL need a context. What it has goes away with it anyway.
            std::mem::forget(renderer);
        }
    }
}

/// A graphics processor. Clones are the same one.
#[derive(Clone)]
pub struct Gpu(Rc<RefCell<Inner>>);

impl Gpu {
    /// Connects to the driver for windows like this one.
    ///
    /// # Errors
    /// If there is no driver that is good enough, with the reason.
    ///
    /// # Safety
    /// The handles must be valid, the one of the display as long as the result is used.
    pub unsafe fn new(display: RawDisplayHandle, window: RawWindowHandle) -> Result<Self, String> {
        // SAFETY: the caller promises the same.
        Self::with(unsafe { Context::new(display, Some(window)) }?)
    }

    /// Connects to a driver for painting pictures that aren't shown.
    ///
    /// # Errors
    /// If there is no driver that is good enough, with the reason.
    pub fn offscreen() -> Result<Self, String> {
        let display = RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new());
        // SAFETY: this handle stands for the only display there is, or for none.
        Self::with(unsafe { Context::new(display, None) }?)
    }

    fn with(context: Context) -> Result<Self, String> {
        if !context.enter(None) {
            return Err("the driver needs a window".into());
        }
        // SAFETY: the context is current now, and before everything else that uses the device. Functions are looked up by
        // their names in the driver that it comes from.
        #[cfg(not(target_arch = "wasm32"))]
        let device = unsafe { crate::Gl::load(&mut |name| context.find(name)) }?;
        #[cfg(target_arch = "wasm32")]
        let device = crate::Gl::web()?;
        let renderer = Renderer::new(Box::new(device))?;
        Ok(Self(Rc::new(RefCell::new(Inner {
            renderer: Some(renderer),
            context,
            lost: false,
        }))))
    }

    /// What it is, and whether it is only software.
    pub fn info(&self) -> Info {
        let inner = self.0.borrow();
        inner
            .renderer
            .as_ref()
            .map(|r| r.info().clone())
            .unwrap_or_default()
    }

    /// Whether it can be used for windows of this display.
    pub fn is_for(&self, display: &RawDisplayHandle) -> bool {
        self.0.borrow().context.is_for(display)
    }

    /// Frees memory that will be needed again only when something is painted.
    pub fn trim(&self) {
        // Nothing happens if the context is gone.
        let _ = self.enter(None, Renderer::trim);
    }

    /// From now on everything fails as if the graphics processor had been reset, which happens rarely, for trying what a
    /// program does then.
    pub fn lose(&self) {
        self.0.borrow_mut().lost = true;
    }

    /// Makes the context current and does something with the renderer.
    ///
    /// # Errors
    /// If the context is gone.
    pub fn with_renderer<T>(&self, work: impl FnOnce(&mut Renderer) -> T) -> Result<T, Lost> {
        self.enter(None, work)
    }

    fn enter<T>(
        &self,
        surface: Option<&Surface>,
        work: impl FnOnce(&mut Renderer) -> T,
    ) -> Result<T, Lost> {
        let inner = &mut *self.0.borrow_mut();
        if inner.lost || !inner.context.enter(surface) {
            return Err(Lost);
        }
        let renderer = inner.renderer.as_mut().ok_or(Lost)?;
        if renderer.device().is_lost() {
            return Err(Lost);
        }
        Ok(work(renderer))
    }

    /// Paints a picture that isn't shown.
    ///
    /// # Errors
    /// If the context is gone.
    pub fn picture(
        &self,
        width: u32,
        height: u32,
        draw: impl FnOnce(&mut Canvas),
    ) -> Result<Pixmap, Lost> {
        self.enter(None, |renderer| {
            let info = TextureInfo::new(width.max(1), height.max(1), Format::Rgba8);
            let texture = renderer.device().texture(&info);
            let all = IRect::new(0, 0, width as i32, height as i32);
            let target = Target::Texture(texture);
            draw(&mut renderer.paint(width, height, all));
            renderer.finish(target, &[all], Load::Clear([0.0; 4]));
            let pixels = renderer.device().read(target, all);
            renderer.device().free_texture(texture);
            Pixmap::from_pixels(width, height, pixels).ok_or(Lost)
        })?
    }
}

/// A window, seen from here.
pub struct Window {
    gpu: Gpu,
    /// Before `gpu` goes away.
    surface: Surface,
    size: (u32, u32),
    /// What changed in the last frames, beginning with the last one.
    history: Vec<Vec<IRect>>,
    /// The rectangles being painted.
    parts: Vec<IRect>,
    /// The picture, for windows whose buffers don't keep theirs.
    kept: Option<(Texture, (u32, u32))>,
}

impl Window {
    /// Prepares painting in a window. Several windows can share a [`Gpu`].
    ///
    /// # Errors
    /// If this window needs a [`Gpu`] of its own, or can't be painted in at all, with the reason.
    ///
    /// # Safety
    /// The handle must be valid as long as the result is used, and nothing else may paint in the window.
    pub unsafe fn new(
        gpu: &Gpu,
        window: RawWindowHandle,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        // SAFETY: the caller promises the same.
        let surface = unsafe { gpu.0.borrow().context.surface(window, (width, height)) }?;
        Ok(Self {
            gpu: gpu.clone(),
            surface,
            size: (0, 0),
            history: Vec::new(),
            parts: Vec::new(),
            kept: None,
        })
    }

    /// The graphics processor.
    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Paints a frame and shows it.
    ///
    /// Only `changed` differs from the last frame, but `draw` may be asked for more, because the buffer may be an older
    /// one: [`Painter::clip_bounds`](mosaic_paint::Painter::clip_bounds) tells how much. After the size has changed, that
    /// is always everything. It is called again if something that blurs its backdrop would have been cut. What isn't
    /// painted is transparent. If nothing has changed, nothing happens.
    ///
    /// # Errors
    /// If the context is gone. Then this and the [`Gpu`] have to be made again.
    pub fn paint(
        &mut self,
        width: u32,
        height: u32,
        changed: &[IRect],
        draw: &mut dyn FnMut(&mut Canvas),
    ) -> Result<Stats, Lost> {
        if width == 0 || height == 0 {
            return Ok(Stats::default());
        }
        let all = IRect::new(0, 0, width as i32, height as i32);
        let resized = self.size != (width, height);
        if !resized && changed.iter().all(|r| r.intersect(&all).is_empty()) {
            return Ok(Stats::default());
        }
        // The oldest one makes room.
        let mut now = if self.history.len() == HISTORY {
            self.history.pop().unwrap_or_default()
        } else {
            Vec::new()
        };
        if resized {
            self.size = (width, height);
            self.history.clear();
            self.surface.resize(width, height);
            now.clear();
            now.push(all);
        } else {
            damage::tidy(changed, &all, &mut now);
        }
        let Self {
            gpu,
            surface,
            history,
            parts,
            kept,
            ..
        } = self;
        let shown = gpu.enter(Some(surface), |renderer| {
            let window = Target::Window(width, height);
            let mut target = window;
            if surface.has_ages() {
                parts.clear();
                match surface.age() as usize {
                    n @ 1.. if n <= history.len() + 1 => {
                        parts.extend_from_slice(&now);
                        parts.extend(history.iter().take(n - 1).flatten());
                    }
                    _ => parts.push(all),
                }
            } else {
                parts.clone_from(&now);
                let device = renderer.device();
                let texture = match kept {
                    Some((texture, size)) if *size == (width, height) => *texture,
                    _ => {
                        if let Some((old, _)) = kept.take() {
                            device.free_texture(old);
                        }
                        let info = TextureInfo::new(width, height, device.info().window);
                        let texture = device.texture(&info);
                        *kept = Some((texture, (width, height)));
                        parts.clear();
                        parts.push(all);
                        texture
                    }
                };
                target = Target::Texture(texture);
            }
            renderer.record(width, height, parts, draw);
            renderer.complete(&mut now, &all);
            if target == window {
                surface.limit(parts, height);
            }
            let stats = renderer.finish(target, parts, Load::Clear([0.0; 4]));
            if target != window {
                renderer.device().copy(target, all, window, (0, 0));
            }
            surface.show(&now, height).then_some(stats)
        });
        history.insert(0, now);
        shown?.ok_or(Lost)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some((texture, _)) = self.kept.take() {
            // Nothing is left to free if the context is gone.
            let _ = self.gpu.enter(None, |r| r.device().free_texture(texture));
        } else {
            // The surface can't go away while it is current.
            let _ = self.gpu.enter(None, |_| ());
        }
    }
}
