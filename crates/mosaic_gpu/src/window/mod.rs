//! Painting in windows.
//!
//! A [`Gpu`] is a connection to a driver, with the textures and shaders that belong to it. Making one takes a while, so
//! all windows share it as far as possible. A [`Window`] shows pictures.
//!
//! On Linux and BSD this uses EGL, for X11 and for Wayland; on Windows a copy of ANGLE next to the program, or WGL. In
//! browsers, the page has one canvas, which `web/gl.js` connects to the program. On macOS and iOS it is Metal.
//!
//! With the feature `vulkan` and `MOSAIC_RENDERER=vulkan` in the environment, pictures that aren't shown are painted with Vulkan. If that doesn't
//! work, everything goes on as without it.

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
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::AtomicBool;

use mosaic_paint::{IRect, Pixmap};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::canvas::Canvas;
use crate::damage;
use crate::device::{Device, Format, Info, Load, Pass, Target, Texture, TextureInfo};
use crate::renderer::{Renderer, Stats};
use platform::{Context, Surface};

/// Frames that are remembered, for windows whose buffers come back. They have two to four of them.
const HISTORY: usize = 4;

#[cfg(target_vendor = "apple")]
pub(crate) use metal::Screen;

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

/// The driver was reset or updated, something else took the graphics processor away, or it had no memory left. Everything has
/// to be made again.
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
    #[cfg(target_vendor = "apple")]
    return metal::exists();
    #[cfg(not(target_vendor = "apple"))]
    if cfg!(any(windows, target_os = "android", target_arch = "wasm32")) {
        return true;
    }
    // Everything with a free driver, NVIDIA's own driver, and Linux inside of Windows.
    #[cfg(not(target_vendor = "apple"))]
    ["/dev/dri", "/dev/nvidiactl", "/dev/dxg"]
        .iter()
        .any(|path| std::path::Path::new(path).exists())
}

struct Inner {
    /// Always there until the end.
    renderer: Option<Renderer>,
    /// What has to be current while something is painted. Vulkan has nothing of that kind.
    context: Option<Context>,
    /// By [`Gpu::lose`].
    lost: bool,
}

impl Inner {
    /// Makes the context current, for a window or without one. Returns whether that worked.
    fn enter(&self, surface: Option<&Surface>) -> bool {
        match &self.context {
            Some(context) => context.enter(surface),
            None => surface.is_none(),
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let renderer = self.renderer.take();
        if !self.enter(None)
            && let Some(renderer) = renderer
        {
            renderer.abandon();
        }
    }
}

/// Compiled programs that contexts of OpenGL give each other.
#[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
type Shared = Rc<RefCell<crate::gl::Programs>>;
#[cfg(any(target_arch = "wasm32", target_vendor = "apple"))]
type Shared = ();

/// What shows the windows of a program, where there may be both. On a computer with two graphics processors, windows of each
/// may have another driver.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Server {
    /// The X server that `DISPLAY` names.
    X11,
    /// The compositor for Wayland that `WAYLAND_DISPLAY` names.
    Wayland,
}

/// Everything that takes long before the first picture, so that no window has to wait for it: the driver is loaded, and
/// all shaders are compiled. It can be made on any thread, and is used by [`Gpu::prepared`].
///
/// With Metal that is the graphics processor itself. With OpenGL it is a list of compiled programs, because a context
/// belongs to a display; what the driver has loaded and remembered stays in the process.
#[cfg(not(target_arch = "wasm32"))]
pub struct Prepared {
    info: Info,
    #[cfg(target_vendor = "apple")]
    inner: Inner,
    #[cfg(not(target_vendor = "apple"))]
    programs: crate::gl::Programs,
}

// SAFETY: objects of Metal that aren't encoders can be used on all threads, one after the other, and no encoder is open. All
// counted references to what is inside of `inner` are in there too, so they change threads together.
#[cfg(target_vendor = "apple")]
unsafe impl Send for Prepared {}

#[cfg(not(target_arch = "wasm32"))]
impl Prepared {
    /// Does it, which takes from a few milliseconds to a second. If `stop` becomes true meanwhile, it ends early with an
    /// error, after the shader that is being compiled.
    ///
    /// It is done for the driver that paints in windows of this server. With nothing it is one that needs no server, which is
    /// right for pictures, and where windows have no choice.
    ///
    /// For a processor that software only emulates, shaders are compiled if `emulated` is true. Otherwise the result just
    /// says that it is one.
    ///
    /// # Errors
    /// If there is no driver that is good enough, with the reason.
    pub fn new(server: Option<Server>, emulated: bool, stop: &AtomicBool) -> Result<Self, String> {
        #[cfg(target_vendor = "apple")]
        {
            // There is only one, which isn't emulated.
            let _ = (server, emulated);
            let gpu = Gpu::offscreen()?;
            let info = gpu.info();
            gpu.with_renderer(|renderer| renderer.prepare(stop))
                .map_err(|lost| lost.to_string())??;
            let inner = Rc::try_unwrap(gpu.0).map_err(|_| "it is in use")?;
            let inner = inner.into_inner();
            Ok(Self { info, inner })
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            let programs = Shared::default();
            programs.borrow_mut().collects = true;
            let display = RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new());
            let context = match server.map(Context::like) {
                Some(Ok(context)) => context,
                // SAFETY: this handle stands for the only display there is, or for none.
                _ => unsafe { Context::new(display, None) }?,
            };
            let gpu = Gpu::with(context, &programs, |device| device)?;
            let info = gpu.info();
            if emulated || !info.software {
                gpu.with_renderer(|renderer| renderer.prepare(stop))
                    .map_err(|lost| lost.to_string())??;
            }
            drop(gpu);
            let programs = programs.take();
            Ok(Self { info, programs })
        }
    }

    /// What was found.
    pub fn info(&self) -> &Info {
        &self.info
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
        Self::with(
            unsafe { Context::new(display, Some(window)) }?,
            &Shared::default(),
            |device| device,
        )
    }

    /// Like [`new`](Self::new), without what was done before.
    ///
    /// # Errors
    /// If there is no driver that is good enough for this window, with the reason.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    #[cfg(not(target_arch = "wasm32"))]
    pub unsafe fn prepared(
        prepared: Prepared,
        display: RawDisplayHandle,
        window: RawWindowHandle,
    ) -> Result<Self, String> {
        // SAFETY: the caller promises the same.
        unsafe { Self::after(prepared, display, Some(window)) }
    }

    /// Like [`offscreen`](Self::offscreen), without what was done before: for tests.
    ///
    /// # Errors
    /// If there is no driver that is good enough, with the reason.
    #[cfg(not(target_arch = "wasm32"))]
    #[doc(hidden)]
    pub fn offscreen_prepared(prepared: Prepared) -> Result<Self, String> {
        let display = RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new());
        // SAFETY: this handle stands for the only display there is, or for none.
        unsafe { Self::after(prepared, display, None) }
    }

    #[cfg(not(target_arch = "wasm32"))]
    unsafe fn after(
        prepared: Prepared,
        display: RawDisplayHandle,
        window: Option<RawWindowHandle>,
    ) -> Result<Self, String> {
        #[cfg(target_vendor = "apple")]
        {
            // One is as good as another for all windows.
            let _ = (display, window);
            Ok(Self(Rc::new(RefCell::new(prepared.inner))))
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            let programs = Rc::new(RefCell::new(prepared.programs));
            programs.borrow_mut().collects = false;
            // SAFETY: the caller promises the same.
            let context = unsafe { Context::new(display, window) }?;
            Self::with(context, &programs, |device| device)
        }
    }

    /// Connects to a driver for painting pictures that aren't shown.
    ///
    /// # Errors
    /// If there is no driver that is good enough, with the reason.
    pub fn offscreen() -> Result<Self, String> {
        Self::offscreen_through(|device| device)
    }

    /// Like `offscreen`, with something between the renderer and the device: for tests, which look at the calls.
    #[doc(hidden)]
    pub fn offscreen_through(
        wrap: impl FnOnce(Box<dyn Device>) -> Box<dyn Device>,
    ) -> Result<Self, String> {
        #[cfg(all(
            feature = "vulkan",
            not(any(target_arch = "wasm32", target_vendor = "apple"))
        ))]
        if std::env::var_os("MOSAIC_RENDERER").is_some_and(|name| name == "vulkan")
            && let Ok(device) = crate::vulkan::Vulkan::open()
        {
            return Self::without_context(device, wrap);
        }
        let display = RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new());
        // SAFETY: this handle stands for the only display there is, or for none.
        Self::with(
            unsafe { Context::new(display, None) }?,
            &Shared::default(),
            wrap,
        )
    }

    fn with(
        context: Context,
        programs: &Shared,
        wrap: impl FnOnce(Box<dyn Device>) -> Box<dyn Device>,
    ) -> Result<Self, String> {
        if !context.enter(None) {
            return Err("the driver needs a window".into());
        }
        // SAFETY: the context is current now, and before everything else that uses the device. Functions are looked up by
        // their names in the driver that it comes from.
        #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
        let mut device = unsafe { crate::Gl::load(&mut |name| context.find(name)) }?;
        #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
        device.share(programs.clone());
        #[cfg(any(target_arch = "wasm32", target_vendor = "apple"))]
        let () = programs;
        #[cfg(target_arch = "wasm32")]
        let device = crate::Gl::web()?;
        #[cfg(target_vendor = "apple")]
        let device = context.metal()?;
        let renderer = Renderer::new(wrap(Box::new(device)))?;
        Ok(Self(Rc::new(RefCell::new(Inner {
            renderer: Some(renderer),
            context: Some(context),
            lost: false,
        }))))
    }

    /// Like `offscreen_through` with Vulkan, but without another way if that doesn't work.
    #[cfg(all(
        feature = "vulkan",
        not(any(target_arch = "wasm32", target_vendor = "apple"))
    ))]
    #[doc(hidden)]
    pub fn vulkan_through(
        wrap: impl FnOnce(Box<dyn Device>) -> Box<dyn Device>,
    ) -> Result<Self, String> {
        Self::without_context(crate::vulkan::Vulkan::open()?, wrap)
    }

    #[cfg(all(
        feature = "vulkan",
        not(any(target_arch = "wasm32", target_vendor = "apple"))
    ))]
    fn without_context(
        device: crate::vulkan::Vulkan,
        wrap: impl FnOnce(Box<dyn Device>) -> Box<dyn Device>,
    ) -> Result<Self, String> {
        let renderer = Renderer::new(wrap(Box::new(device)))?;
        Ok(Self(Rc::new(RefCell::new(Inner {
            renderer: Some(renderer),
            context: None,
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
        let context = &self.0.borrow().context;
        context.as_ref().is_some_and(|it| it.is_for(display))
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

    /// Makes the context of OpenGL current for other code that uses it, such as kernels of `mosaic_compute`, and returns `false` if it is gone,
    /// or if this isn't OpenGL. Everything that is bound has to be bound again afterwards. This isn't possible while something is painted.
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    pub fn make_current(&self) -> bool {
        self.0.borrow().context.is_some() && self.enter(None, |_| ()).is_ok()
    }

    /// Finds a function of OpenGL that belongs to the context, or returns null.
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    pub fn find(&self, name: &std::ffi::CStr) -> *const std::ffi::c_void {
        let context = &self.0.borrow().context;
        context
            .as_ref()
            .map_or(std::ptr::null(), |it| it.find(name))
    }

    fn enter<T>(
        &self,
        surface: Option<&Surface>,
        work: impl FnOnce(&mut Renderer) -> T,
    ) -> Result<T, Lost> {
        let inner = &mut *self.0.borrow_mut();
        if inner.lost || !inner.enter(surface) {
            return Err(Lost);
        }
        let renderer = inner.renderer.as_mut().ok_or(Lost)?;
        if renderer.device().is_lost() {
            return Err(Lost);
        }
        let result = work(renderer);
        // If it happened meanwhile, nobody knows what was painted, and there may be no next time that would tell.
        if renderer.device().is_lost() {
            return Err(Lost);
        }
        Ok(result)
    }

    /// Paints a picture that isn't shown. Beyond [`Info::max_texture`](crate::Info::max_texture) it is empty.
    ///
    /// # Errors
    /// If the context is gone, or if the picture would have more pixels than a [`Pixmap`] can.
    pub fn picture(
        &self,
        width: u32,
        height: u32,
        draw: impl FnOnce(&mut Canvas),
    ) -> Result<Pixmap, Lost> {
        if u64::from(width) * u64::from(height) > i32::MAX as u64 {
            return Err(Lost);
        }
        self.enter(None, |renderer| {
            let most = renderer.info().max_texture;
            let (w, h) = (width.min(most), height.min(most));
            let info = TextureInfo::new(w.max(1), h.max(1), Format::Rgba8);
            let texture = renderer.device().texture(&info);
            let all = IRect::new(0, 0, w as i32, h as i32);
            let target = Target::Texture(texture);
            draw(&mut renderer.paint(width, height, all));
            renderer.finish(target, &[all], Load::Clear([0.0; 4]));
            let mut pixels = renderer.device().read(target, all);
            renderer.device().free_texture(texture);
            if (w, h) != (width, height) {
                let mut larger = Vec::with_capacity(width as usize * height as usize);
                for row in pixels.chunks_exact(w.max(1) as usize) {
                    larger.extend_from_slice(row);
                    larger.resize(larger.len() + (width - w) as usize, 0);
                }
                larger.resize(width as usize * height as usize, 0);
                pixels = larger;
            }
            Pixmap::from_pixels(width, height, pixels).ok_or(Lost)
        })?
    }
}

/// A window, seen from here.
pub struct Window {
    /// The first, so that it goes away before the context and the connection to the display.
    surface: Surface,
    gpu: Gpu,
    /// Of the last picture.
    size: (u32, u32),
    /// Of the window then, which may have been resized without the program knowing yet.
    real: (u32, u32),
    /// What changed in the last frames, beginning with the last one.
    history: Vec<Vec<IRect>>,
    /// The rectangles being painted.
    parts: Vec<IRect>,
    /// The picture, for windows whose buffers don't keep theirs.
    kept: Option<(Texture, (u32, u32))>,
    /// Whether the last picture is only there, and not in the window.
    behind: bool,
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
        let surface = match &gpu.0.borrow().context {
            // SAFETY: the caller promises the same.
            Some(context) => unsafe { context.surface(window, (width, height)) }?,
            None => return Err("windows need another graphics processor".into()),
        };
        Ok(Self {
            gpu: gpu.clone(),
            surface,
            size: (0, 0),
            real: (0, 0),
            history: Vec::new(),
            parts: Vec::new(),
            kept: None,
            behind: false,
        })
    }

    /// Whether the last frame couldn't be shown because the display still uses all those before it. Then
    /// [`paint`](Self::paint) has to be called again soon, even if nothing changes.
    pub fn is_behind(&self) -> bool {
        self.behind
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
    /// painted is transparent. If nothing has changed, nothing happens. Some windows can't have more pixels than
    /// [`Info::max_texture`](crate::Info::max_texture) in a row or column; the rest of them stays empty.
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
            // Nobody will tell again what changes until there is something to see.
            self.size = (0, 0);
            return Ok(Stats::default());
        }
        let (width, height) = if self.surface.has_ages() {
            (width, height)
        } else {
            // The picture is a texture.
            let gpu = self.gpu.0.borrow();
            let most = gpu.renderer.as_ref().ok_or(Lost)?.info().max_texture;
            (width.min(most), height.min(most))
        };
        let all = IRect::new(0, 0, width as i32, height as i32);
        let resized = self.size != (width, height);
        #[cfg(target_vendor = "apple")]
        let resized = resized || self.surface.is_rescaled();
        if !resized && !self.behind && changed.iter().all(|r| r.intersect(&all).is_empty()) {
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
            real,
            ..
        } = self;
        let shown = gpu.enter(Some(surface), |renderer| {
            let before = std::mem::replace(real, surface.size((width, height)));
            let window = Target::Window(real.0, real.1);
            let whole = IRect::new(0, 0, real.0 as i32, real.1 as i32);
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
            let moved = *real != before || *real != (width, height);
            if moved {
                parts.clear();
                parts.push(all);
                now.clear();
                now.push(whole);
            }
            if parts.is_empty() {
                // Only the last picture is missing, of which there is a copy.
                let area = all.intersect(&whole);
                renderer.device().copy(target, area, window, (0, 0));
                #[cfg(target_vendor = "apple")]
                renderer.device().submit();
                return surface.show(&[whole], real.1).then(Stats::default);
            }
            renderer.record(width, height, parts, draw);
            if !moved {
                renderer.complete(&mut now, &all);
                if target == window {
                    surface.limit(parts, height);
                }
            } else if *real != (width, height) {
                // Nothing is known about the pixels next to the picture. The next one will have the right size.
                let device = renderer.device();
                device.begin(&Pass {
                    target: Some(window),
                    depth: None,
                    resolve: None,
                    load: Load::Clear([0.0; 4]),
                    area: whole,
                });
                device.end();
            }
            let stats = renderer.finish(target, parts, Load::Clear([0.0; 4]));
            if target != window {
                let area = all.intersect(&whole);
                renderer.device().copy(target, area, window, (0, 0));
            }
            // What shows windows with Metal is a command like all others.
            #[cfg(target_vendor = "apple")]
            renderer.device().submit();
            surface.show(&now, real.1).then_some(stats)
        });
        #[cfg(target_vendor = "apple")]
        {
            self.behind = surface.has_missed();
        }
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

#[cfg(all(test, not(any(target_arch = "wasm32", target_vendor = "apple"))))]
mod tests {
    use super::*;
    use crate::left_out::left_out;

    /// Painting the same wouldn't show it, because a context compiles again what it can't take.
    #[test]
    fn another_context_takes_all_compiled_programs() {
        let stop = AtomicBool::new(false);
        let prepared = match Prepared::new(None, true, &stop) {
            Ok(prepared) => prepared,
            Err(reason) => return left_out(reason),
        };
        // Pipelines share some.
        let count = prepared.programs.compiled.take();
        assert!(count > 0);
        if prepared.programs.len() == 0 {
            return left_out("this driver doesn't give compiled programs away");
        }
        assert_eq!(prepared.programs.len(), count);
        let programs = Rc::new(RefCell::new(prepared.programs));
        programs.borrow_mut().collects = false;
        let display = RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new());
        // SAFETY: this handle stands for the only display there is, or for none.
        let context = unsafe { Context::new(display, None) }.unwrap();
        let gpu = Gpu::with(context, &programs, |device| device).unwrap();
        gpu.with_renderer(|renderer| renderer.prepare(&stop))
            .unwrap()
            .unwrap();
        assert_eq!(programs.borrow().compiled.get(), 0);
    }
}
