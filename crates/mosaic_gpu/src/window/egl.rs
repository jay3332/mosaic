//! EGL, which connects OpenGL ES to windows on Linux, BSD and Android, and on Windows if there is a copy of ANGLE.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};

use mosaic_paint::IRect;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

#[cfg(not(windows))]
use super::Server;
use super::library::{Library, table};

type Pointer = *mut c_void;
type Int = i32;

table! {
    /// EGL's functions, with the names and types of the C headers.
    Functions {
        fn eglBindAPI(u32) -> u32;
        fn eglChooseConfig(Pointer, *const Int, *mut Pointer, Int, *mut Int) -> u32;
        fn eglCreateContext(Pointer, Pointer, Pointer, *const Int) -> Pointer;
        fn eglCreateWindowSurface(Pointer, Pointer, Pointer, *const Int) -> Pointer;
        fn eglDestroyContext(Pointer, Pointer) -> u32;
        fn eglDestroySurface(Pointer, Pointer) -> u32;
        fn eglGetConfigAttrib(Pointer, Pointer, Int, *mut Int) -> u32;
        fn eglGetDisplay(Pointer) -> Pointer;
        fn eglGetError() -> Int;
        fn eglGetProcAddress(*const c_char) -> *const c_void;
        fn eglInitialize(Pointer, *mut Int, *mut Int) -> u32;
        fn eglMakeCurrent(Pointer, Pointer, Pointer, Pointer) -> u32;
        fn eglQueryString(Pointer, Int) -> *const c_char;
        fn eglQuerySurface(Pointer, Pointer, Int, *mut Int) -> u32;
        fn eglSwapBuffers(Pointer, Pointer) -> u32;
        fn eglSwapInterval(Pointer, Int) -> u32;
    } optional {
        fn eglGetPlatformDisplay(u32, Pointer, *const isize) -> Pointer;
        fn eglGetPlatformDisplayEXT(u32, Pointer, *const Int) -> Pointer;
        fn eglSetDamageRegionKHR(Pointer, Pointer, *const Int, Int) -> u32;
        fn eglSwapBuffersWithDamageEXT(Pointer, Pointer, *const Int, Int) -> u32;
        fn eglSwapBuffersWithDamageKHR(Pointer, Pointer, *const Int, Int) -> u32;
    }
}

const TRUE: Int = 1;
const NONE: Int = 0x3038;
const ALPHA_SIZE: Int = 0x3021;
const BLUE_SIZE: Int = 0x3022;
const GREEN_SIZE: Int = 0x3023;
const RED_SIZE: Int = 0x3024;
const NATIVE_VISUAL_ID: Int = 0x302e;
const HEIGHT: Int = 0x3056;
const WIDTH: Int = 0x3057;
const SURFACE_TYPE: Int = 0x3033;
const RENDERABLE_TYPE: Int = 0x3040;
const EXTENSIONS: Int = 0x3055;
const CONTEXT_MAJOR_VERSION: Int = 0x3098;
const CONTEXT_MINOR_VERSION: Int = 0x30fb;
const CONTEXT_OPENGL_PROFILE_MASK: Int = 0x30fd;
const OPENGL_ES_API: u32 = 0x30a0;
const OPENGL_API: u32 = 0x30a2;
const CONTEXT_FLAGS: Int = 0x30fc;
const ROBUST_ACCESS_BIT: Int = 4;
const RESET_NOTIFICATION_STRATEGY: Int = 0x31bd;
const ROBUST_ACCESS_EXT: Int = 0x30bf;
const RESET_NOTIFICATION_STRATEGY_EXT: Int = 0x3138;
const LOSE_CONTEXT_ON_RESET: Int = 0x31bf;
const RESET_ON_VIDEO_MEMORY_PURGE_NV: Int = 0x334c;
const BUFFER_AGE_EXT: Int = 0x313d;
const PLATFORM_X11: u32 = 0x31d5;
const PLATFORM_WAYLAND: u32 = 0x31d8;
const PLATFORM_SURFACELESS: u32 = 0x31dd;
const WINDOW_BIT: Int = 4;
const OPENGL_BIT: Int = 8;
const OPENGL_ES3_BIT: Int = 0x40;

/// Something that can show pictures, or the absence of it.
pub(crate) struct Surface {
    egl: Functions,
    display: Pointer,
    name: Pointer,
    wayland: Option<WaylandWindow>,
    ages: bool,
}

/// A context.
pub(crate) struct Context {
    egl: Functions,
    gl: Option<Library>,
    display: Pointer,
    name: Pointer,
    /// The configuration that surfaces must have too, unless any will do.
    config: Option<Pointer>,
    /// The kind of context, for looking for other configurations.
    kind: Int,
    extensions: String,
    platform: RawDisplayHandle,
}

/// `wl_egl_window`, from a small library of Wayland.
struct WaylandWindow {
    window: Pointer,
    resize: unsafe extern "C" fn(Pointer, Int, Int, Int, Int),
    destroy: unsafe extern "C" fn(Pointer),
    size: (u32, u32),
}

impl WaylandWindow {
    /// # Safety
    /// `surface` must be a valid `wl_surface`, and stay so.
    unsafe fn new(surface: Pointer, width: u32, height: u32) -> Option<Self> {
        let library = Library::open(&[c"libwayland-egl.so.1"])?;
        let [create, resize, destroy] = [
            c"wl_egl_window_create",
            c"wl_egl_window_resize",
            c"wl_egl_window_destroy",
        ]
        .map(|name| library.find(name));
        if create.is_null() || resize.is_null() || destroy.is_null() {
            return None;
        }
        // SAFETY: these are the types of the functions with those names. The surface is valid, as the caller promises.
        unsafe {
            let create: unsafe extern "C" fn(Pointer, Int, Int) -> Pointer =
                std::mem::transmute(create);
            let window = create(surface, width.max(1) as Int, height.max(1) as Int);
            (!window.is_null()).then_some(Self {
                window,
                resize: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "C" fn(Pointer, Int, Int, Int, Int),
                >(resize),
                destroy: std::mem::transmute::<*const c_void, unsafe extern "C" fn(Pointer)>(
                    destroy,
                ),
                size: (width, height),
            })
        }
    }
}

/// Whether a list of names has one.
fn has(list: &str, name: &str) -> bool {
    list.split(' ').any(|n| n == name)
}

impl Context {
    /// Makes a context for the display of a window, or one without any window.
    ///
    /// # Safety
    /// The handles must be valid.
    pub unsafe fn new(
        platform: RawDisplayHandle,
        window: Option<RawWindowHandle>,
    ) -> Result<Self, String> {
        let (kind, native) = match platform {
            RawDisplayHandle::Xlib(h) => {
                let display = h.display.ok_or("there is no connection to the X server")?;
                (Some(PLATFORM_X11), display.as_ptr())
            }
            RawDisplayHandle::Wayland(h) => (Some(PLATFORM_WAYLAND), h.display.as_ptr()),
            _ if window.is_none() && cfg!(not(windows)) => (Some(PLATFORM_SURFACELESS), null_mut()),
            _ => (None, null_mut()),
        };
        // SAFETY: the caller promises the same.
        unsafe { Self::connect(kind, native, platform, window) }
    }

    /// Makes a context without any window, with the driver that paints in windows of this server. The driver has a connection
    /// of its own then, so this can be done on another thread than what windows do.
    #[cfg(not(windows))]
    pub fn like(server: Server) -> Result<Self, String> {
        let kind = match server {
            Server::X11 => PLATFORM_X11,
            Server::Wayland => PLATFORM_WAYLAND,
        };
        let nothing = RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new());
        // SAFETY: null stands for the server that the environment names.
        unsafe { Self::connect(Some(kind), null_mut(), nothing, None) }
    }

    /// # Safety
    /// `native` must be null or a display of that kind, and the handles must be valid.
    unsafe fn connect(
        kind: Option<u32>,
        native: Pointer,
        platform: RawDisplayHandle,
        window: Option<RawWindowHandle>,
    ) -> Result<Self, String> {
        let names: &[&CStr] = if cfg!(windows) {
            &[c"libEGL.dll"]
        } else {
            &[c"libEGL.so.1", c"libEGL.so"]
        };
        let library = Library::open(names).ok_or("EGL isn't installed")?;
        let address = library.find(c"eglGetProcAddress");
        if address.is_null() {
            return Err("eglGetProcAddress is missing".into());
        }
        // SAFETY: this is the type of the function with that name.
        let address: unsafe extern "system" fn(*const c_char) -> *const c_void =
            unsafe { std::mem::transmute(address) };
        // SAFETY: the types are those of the C headers, and both ways to find functions go by their names.
        let egl = unsafe {
            Functions::load(&mut |name| {
                let found = library.find(name);
                if found.is_null() {
                    address(name.as_ptr())
                } else {
                    found
                }
            })
        }?;
        let names: &[&CStr] = if cfg!(windows) {
            &[c"libGLESv2.dll"]
        } else {
            &[c"libGLESv2.so.2", c"libGLESv3.so", c"libGLESv2.so"]
        };
        let gl = Library::open(names);
        // SAFETY: the display belongs to that platform. Texts that EGL returns stay valid.
        let display = unsafe {
            let known = text((egl.eglQueryString)(null_mut(), EXTENSIONS));
            let wanted = match kind {
                Some(PLATFORM_X11) => ["EGL_KHR_platform_x11", "EGL_EXT_platform_x11"],
                Some(PLATFORM_WAYLAND) => ["EGL_KHR_platform_wayland", "EGL_EXT_platform_wayland"],
                _ => ["EGL_MESA_platform_surfaceless"; 2],
            };
            let kind = kind.filter(|_| wanted.iter().any(|name| has(&known, name)));
            match (
                kind,
                egl.eglGetPlatformDisplay,
                egl.eglGetPlatformDisplayEXT,
            ) {
                (Some(kind), Some(get), _) => get(kind, native, null()),
                (Some(kind), None, Some(get)) => get(kind, native, null()),
                _ => (egl.eglGetDisplay)(native),
            }
        };
        let (mut major, mut minor) = (0, 0);
        // SAFETY: `display` is what EGL returned, or null, which it recognizes. There is room for two numbers.
        let ok = unsafe { (egl.eglInitialize)(display, &raw mut major, &raw mut minor) };
        if display.is_null() || ok == 0 {
            return Err("EGL has no driver for this display".into());
        }
        // SAFETY: the display is initialized.
        let extensions = text(unsafe { (egl.eglQueryString)(display, EXTENSIONS) });

        let mut context = Self {
            egl,
            gl,
            display,
            name: null_mut(),
            config: None,
            kind: 0,
            extensions,
            platform,
        };
        let mut reason = String::new();
        for (api, kind) in [(OPENGL_ES_API, OPENGL_ES3_BIT), (OPENGL_API, OPENGL_BIT)] {
            context.kind = kind;
            // SAFETY: a number from the specification.
            if unsafe { (egl.eglBindAPI)(api) } == 0 {
                continue;
            }
            let config = match context.find_config(window.as_ref()) {
                Ok(config) => config,
                Err(why) => {
                    reason = why;
                    continue;
                }
            };
            // Without one, a context can be used for windows of all kinds.
            let any = context.has("EGL_KHR_no_config_context");
            let names = if any { null_mut() } else { config };
            context.config = (!any).then_some(config);
            context.create(names);
            if !context.name.is_null() {
                return Ok(context);
            }
        }
        if reason.is_empty() {
            reason = "the driver has neither OpenGL ES 3.0 nor OpenGL 3.3".into();
        }
        Err(reason)
    }

    fn has(&self, name: &str) -> bool {
        has(&self.extensions, name)
    }

    fn create(&mut self, config: Pointer) {
        let version = if self.kind == OPENGL_ES3_BIT {
            [CONTEXT_MAJOR_VERSION, 3, CONTEXT_MINOR_VERSION, 0, NONE, 0]
        } else {
            [
                CONTEXT_MAJOR_VERSION,
                3,
                CONTEXT_MINOR_VERSION,
                3,
                CONTEXT_OPENGL_PROFILE_MASK,
                1,
            ]
        };
        // With a note when the driver has been reset, if possible. Each kind has its own way to ask for that.
        let (known, access, how) = if self.kind == OPENGL_ES3_BIT {
            (
                self.has("EGL_EXT_create_context_robustness"),
                [ROBUST_ACCESS_EXT, TRUE],
                RESET_NOTIFICATION_STRATEGY_EXT,
            )
        } else {
            (
                self.has("EGL_KHR_create_context"),
                [CONTEXT_FLAGS, ROBUST_ACCESS_BIT],
                RESET_NOTIFICATION_STRATEGY,
            )
        };
        let robust = [
            access[0],
            access[1],
            how,
            LOSE_CONTEXT_ON_RESET,
            // NVIDIA's may forget what is in textures while the computer sleeps, and only says so if it is asked.
            RESET_ON_VIDEO_MEMORY_PURGE_NV,
            TRUE,
        ];
        let most = match self.has("EGL_NV_robustness_video_memory_purge") {
            _ if !known => 0,
            true => robust.len(),
            false => robust.len() - 2,
        };
        for more in [6, 4, 0].into_iter().filter(|n| *n <= most) {
            let mut attributes = [NONE; 16];
            let used = version.iter().take_while(|v| **v != NONE).count();
            attributes[..used].copy_from_slice(&version[..used]);
            attributes[used..used + more].copy_from_slice(&robust[..more]);
            // SAFETY: the display is initialized, the configuration one of its own or null, and the list ends with NONE.
            self.name = unsafe {
                (self.egl.eglCreateContext)(self.display, config, null_mut(), attributes.as_ptr())
            };
            if !self.name.is_null() {
                return;
            }
        }
    }

    /// Finds a configuration for a window.
    fn find_config(&self, window: Option<&RawWindowHandle>) -> Result<Pointer, String> {
        let surface = if window.is_some() { WINDOW_BIT } else { 0 };
        // The window decides whether there is an alpha channel on X11, and elsewhere it does no harm.
        let visual = match window {
            Some(RawWindowHandle::Xlib(h)) => h.visual_id as Int,
            _ => 0,
        };
        let alpha = if visual == 0 { 8 } else { 0 };
        let wanted = [
            SURFACE_TYPE,
            surface,
            RENDERABLE_TYPE,
            self.kind,
            RED_SIZE,
            8,
            GREEN_SIZE,
            8,
            BLUE_SIZE,
            8,
            ALPHA_SIZE,
            alpha,
            NONE,
        ];
        let mut configs = [null_mut(); 256];
        let mut n = 0;
        // SAFETY: the display is initialized, the list ends with NONE, and there is room for as many as announced.
        let ok = unsafe {
            (self.egl.eglChooseConfig)(
                self.display,
                wanted.as_ptr(),
                configs.as_mut_ptr(),
                configs.len() as Int,
                &raw mut n,
            )
        };
        if ok == 0 || n == 0 {
            return Err("the driver has neither OpenGL ES 3.0 nor OpenGL 3.3".into());
        }
        let get = |config, what| {
            let mut value = 0;
            // SAFETY: the configuration is one of this display, and there is room for a number.
            unsafe { (self.egl.eglGetConfigAttrib)(self.display, config, what, &raw mut value) };
            value
        };
        let configs = &configs[..n as usize];
        configs
            .iter()
            .copied()
            .find(|&c| {
                if visual != 0 {
                    return get(c, NATIVE_VISUAL_ID) == visual;
                }
                // More than 8 bits come first otherwise.
                get(c, RED_SIZE) == 8 && get(c, ALPHA_SIZE) == alpha
            })
            .ok_or_else(|| "no configuration of the driver fits the window".into())
    }

    /// Whether this context can also paint in windows of another display.
    pub fn is_for(&self, platform: &RawDisplayHandle) -> bool {
        self.platform == *platform
    }

    /// Finds a function of OpenGL, or returns null.
    pub fn find(&self, name: &CStr) -> *const c_void {
        // SAFETY: the name ends with a zero byte.
        let found = unsafe { (self.egl.eglGetProcAddress)(name.as_ptr()) };
        match self.gl {
            Some(gl) if found.is_null() => gl.find(name),
            _ => found,
        }
    }

    /// Connects a window.
    ///
    /// # Safety
    /// The handle must be valid until the surface is dropped, and belong to the display of the context.
    pub unsafe fn surface(
        &self,
        window: RawWindowHandle,
        (width, height): (u32, u32),
    ) -> Result<Surface, String> {
        let config = self.find_config(Some(&window))?;
        if self.config.is_some_and(|own| own != config) {
            return Err("the window is of another kind than others with this context".into());
        }
        let mut wayland = None;
        let native = match window {
            RawWindowHandle::Xlib(h) => std::ptr::without_provenance_mut(h.window as usize),
            RawWindowHandle::Wayland(h) => {
                // SAFETY: the caller promises that the surface is valid.
                let window = unsafe { WaylandWindow::new(h.surface.as_ptr(), width, height) };
                let window = window.ok_or("libwayland-egl isn't installed")?;
                wayland.insert(window).window
            }
            RawWindowHandle::AndroidNdk(h) => h.a_native_window.as_ptr(),
            RawWindowHandle::Win32(h) => std::ptr::without_provenance_mut(h.hwnd.get() as usize),
            _ => return Err("EGL doesn't know this kind of window".into()),
        };
        let mut surface = Surface {
            egl: self.egl,
            display: self.display,
            name: null_mut(),
            wayland,
            ages: self.has("EGL_EXT_buffer_age") || self.has("EGL_KHR_partial_update"),
        };
        if !self.has("EGL_KHR_partial_update") {
            surface.egl.eglSetDamageRegionKHR = None;
        }
        // Functions may exist without working.
        if !self.has("EGL_KHR_swap_buffers_with_damage") {
            surface.egl.eglSwapBuffersWithDamageKHR = None;
        }
        if !self.has("EGL_EXT_swap_buffers_with_damage") {
            surface.egl.eglSwapBuffersWithDamageEXT = None;
        }
        // SAFETY: display and configuration belong together, and the window is valid.
        surface.name =
            unsafe { (self.egl.eglCreateWindowSurface)(self.display, config, native, null()) };
        if surface.name.is_null() {
            return Err(format!(
                "EGL can't paint in this window ({:#x})",
                self.error()
            ));
        }
        if self.enter(Some(&surface)) {
            // Frames are paced elsewhere, so nothing has to wait here.
            // SAFETY: a context and a surface are current.
            unsafe { (self.egl.eglSwapInterval)(self.display, 0) };
        }
        Ok(surface)
    }

    fn error(&self) -> Int {
        // SAFETY: always allowed.
        unsafe { (self.egl.eglGetError)() }
    }

    /// Makes the context the one that this thread uses, with a surface or without.
    pub fn enter(&self, surface: Option<&Surface>) -> bool {
        let surface = surface.map_or(null_mut(), |s| s.name);
        // SAFETY: display, surface and context belong together.
        unsafe { (self.egl.eglMakeCurrent)(self.display, surface, surface, self.name) != 0 }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // The display stays initialized, because others in this program may use it.
        // SAFETY: the context is one of this display, and isn't used afterwards.
        unsafe {
            (self.egl.eglMakeCurrent)(self.display, null_mut(), null_mut(), null_mut());
            if !self.name.is_null() {
                (self.egl.eglDestroyContext)(self.display, self.name);
            }
        }
    }
}

impl Surface {
    /// Follows the window's size.
    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some(w) = &mut self.wayland
            && w.size != (width, height)
        {
            w.size = (width, height);
            // SAFETY: the window exists as long as this.
            unsafe { (w.resize)(w.window, width as Int, height as Int, 0, 0) };
        }
    }

    /// The size of what is painted next. X11 resizes windows before programs hear of it, and since OpenGL counts rows from
    /// the bottom, everything would be in the wrong place then.
    pub fn size(&self, expected: (u32, u32)) -> (u32, u32) {
        if self.wayland.is_some() {
            // It is what `resize` said.
            return expected;
        }
        let get = |what| {
            let mut value = 0;
            // SAFETY: the surface is one of this display and current, and there is room for a number.
            unsafe { (self.egl.eglQuerySurface)(self.display, self.name, what, &raw mut value) };
            value as u32
        };
        match (get(WIDTH), get(HEIGHT)) {
            size @ (1..=0xffff, 1..=0xffff) => size,
            _ => expected,
        }
    }

    /// Whether `age` ever returns anything.
    pub fn has_ages(&self) -> bool {
        self.ages
    }

    /// How many frames ago the buffer that will be painted next was shown. 0 if its pixels are undefined.
    pub fn age(&self) -> u32 {
        let mut age = 0;
        // SAFETY: the surface is one of this display and current, and there is room for a number.
        unsafe {
            (self.egl.eglQuerySurface)(self.display, self.name, BUFFER_AGE_EXT, &raw mut age);
        }
        age.max(0) as u32
    }

    /// Announces that only these pixels will change, which must happen before anything is painted.
    pub fn limit(&self, rects: &[IRect], height: u32) {
        if let Some(limit) = self.egl.eglSetDamageRegionKHR {
            let (rects, n) = flipped(rects, height);
            // SAFETY: the surface is one of this display and current, and there are `n` rectangles.
            unsafe { limit(self.display, self.name, rects.as_ptr().cast(), n) };
        }
    }

    /// Shows what has been painted. Only these pixels differ from what was shown before.
    pub fn show(&self, rects: &[IRect], height: u32) -> bool {
        let egl = &self.egl;
        let swap = egl
            .eglSwapBuffersWithDamageKHR
            .or(egl.eglSwapBuffersWithDamageEXT);
        // SAFETY: the surface is one of this display and current, and there are `n` rectangles.
        unsafe {
            match swap {
                Some(swap) if !rects.is_empty() => {
                    let (rects, n) = flipped(rects, height);
                    swap(self.display, self.name, rects.as_ptr().cast(), n) != 0
                }
                _ => (egl.eglSwapBuffers)(self.display, self.name) != 0,
            }
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the surface isn't used afterwards. If it is still current, it goes away later.
        unsafe {
            if !self.name.is_null() {
                (self.egl.eglDestroySurface)(self.display, self.name);
            }
            if let Some(w) = &self.wayland {
                (w.destroy)(w.window);
            }
        }
    }
}

/// At most 16 rectangles as EGL wants them: with x, y, width and height, counted from the bottom.
fn flipped(rects: &[IRect], height: u32) -> ([[Int; 4]; 16], Int) {
    let mut out = [[0; 4]; 16];
    let flip = |r: &IRect| {
        let y = height as i32 - r.bottom;
        [r.left, y, r.width() as Int, r.height() as Int]
    };
    if rects.len() > out.len() {
        let all = rects.iter().fold(IRect::EMPTY, |all, r| all.union(r));
        out[0] = flip(&all);
        return (out, 1);
    }
    for (to, r) in out.iter_mut().zip(rects) {
        *to = flip(r);
    }
    (out, rects.len() as Int)
}

/// Copies a text of EGL.
fn text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: EGL returns null or texts that end with a zero byte and stay valid.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}
