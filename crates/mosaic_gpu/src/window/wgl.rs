//! Windows: a copy of ANGLE next to the program if there is one, which goes through Direct3D, or the driver's OpenGL.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};

use mosaic_paint::IRect;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use super::Server;
use super::egl;
use super::library::{Library, table};

type Pointer = *mut c_void;

table! {
    /// Functions of `gdi32.dll`, `user32.dll` and `opengl32.dll`.
    Functions {
        fn ChoosePixelFormat(Pointer, *const PixelFormat) -> i32;
        fn CreateWindowExA(u32, *const c_char, *const c_char, u32, i32, i32, i32, i32, Pointer, Pointer, Pointer, Pointer) -> Pointer;
        fn DestroyWindow(Pointer) -> i32;
        fn GetDC(Pointer) -> Pointer;
        fn GetPixelFormat(Pointer) -> i32;
        fn ReleaseDC(Pointer, Pointer) -> i32;
        fn SetPixelFormat(Pointer, i32, *const PixelFormat) -> i32;
        fn SwapBuffers(Pointer) -> i32;
        fn wglCreateContext(Pointer) -> Pointer;
        fn wglDeleteContext(Pointer) -> i32;
        fn wglGetProcAddress(*const c_char) -> *const c_void;
        fn wglMakeCurrent(Pointer, Pointer) -> i32;
    } optional {
    }
}

/// `PIXELFORMATDESCRIPTOR`.
#[repr(C)]
struct PixelFormat {
    size: u16,
    version: u16,
    flags: u32,
    kind: u8,
    color_bits: u8,
    colors: [u8; 6],
    alpha_bits: u8,
    alpha_shift: u8,
    accumulation: [u8; 5],
    depth_bits: u8,
    stencil_bits: u8,
    others: [u8; 3],
    masks: [u32; 3],
}

/// 32 bits per pixel in two buffers, without anything else. All windows get this one, so that they can share a context.
static FORMAT: PixelFormat = PixelFormat {
    size: size_of::<PixelFormat>() as u16,
    version: 1,
    // DOUBLEBUFFER, DRAW_TO_WINDOW, SUPPORT_OPENGL and SUPPORT_COMPOSITION.
    flags: 1 | 4 | 0x20 | 0x8000,
    kind: 0,
    color_bits: 32,
    colors: [0; 6],
    alpha_bits: 8,
    alpha_shift: 0,
    accumulation: [0; 5],
    depth_bits: 0,
    stencil_bits: 0,
    others: [0; 3],
    masks: [0; 3],
};

const CONTEXT_MAJOR_VERSION: i32 = 0x2091;
const CONTEXT_MINOR_VERSION: i32 = 0x2092;
const CONTEXT_FLAGS: i32 = 0x2094;
const CONTEXT_ROBUST_ACCESS_BIT: i32 = 4;
const CONTEXT_RESET_NOTIFICATION_STRATEGY: i32 = 0x8256;
const LOSE_CONTEXT_ON_RESET: i32 = 0x8252;
const CONTEXT_PROFILE_MASK: i32 = 0x9126;
const CONTEXT_CORE_PROFILE_BIT: i32 = 1;

/// A context of one of the two kinds.
pub(crate) enum Context {
    Angle(egl::Context),
    Driver(Driver),
}

/// A window that is painted in with one of the two.
pub(crate) enum Surface {
    Angle(egl::Surface),
    Driver(Dc),
}

/// A context of the driver.
pub(crate) struct Driver {
    gl: Library,
    name: Pointer,
    /// Never seen. Without a window there is no context.
    hidden: Dc,
}

/// A window with its device context.
pub(crate) struct Dc {
    f: Functions,
    window: Pointer,
    name: Pointer,
    /// Whether the window goes away with this.
    own: bool,
}

impl Dc {
    /// # Safety
    /// The window must be valid as long as this exists.
    unsafe fn new(f: Functions, window: Pointer, own: bool) -> Result<Self, String> {
        // SAFETY: the caller promises that the window is valid.
        let dc = Self {
            f,
            window,
            name: unsafe { (f.GetDC)(window) },
            own,
        };
        // SAFETY: the device context is that of the window, and `FORMAT` is what its size says.
        let ok = unsafe {
            let wanted = (f.ChoosePixelFormat)(dc.name, &raw const FORMAT);
            let has = (f.GetPixelFormat)(dc.name);
            // It can be set only once.
            wanted != 0
                && (has == wanted
                    || has == 0 && (f.SetPixelFormat)(dc.name, wanted, &raw const FORMAT) != 0)
        };
        ok.then_some(dc)
            .ok_or_else(|| "OpenGL can't paint in this window".into())
    }
}

impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: both are valid and not used afterwards.
        unsafe {
            (self.f.ReleaseDC)(self.window, self.name);
            if self.own {
                (self.f.DestroyWindow)(self.window);
            }
        }
    }
}

/// Some drivers return a small number instead of null for a function that they don't have.
fn known(found: *const c_void) -> *const c_void {
    if matches!(found as isize, -1..=3) {
        null()
    } else {
        found
    }
}

impl Driver {
    fn new() -> Result<Self, String> {
        let open = |name| Library::system(name).ok_or("OpenGL isn't installed");
        let gl = open(c"opengl32.dll")?;
        let (gdi, user) = (open(c"gdi32.dll")?, open(c"user32.dll")?);
        // SAFETY: the types are those of the C headers.
        let f = unsafe {
            Functions::load(&mut |name| {
                [gl, gdi, user]
                    .iter()
                    .map(|library| library.find(name))
                    .find(|f| !f.is_null())
                    .unwrap_or(null())
            })
        }?;
        // SAFETY: a class that every program has, and no parent, menu, module or parameter.
        let window = unsafe {
            let class = c"STATIC".as_ptr();
            let none = null_mut();
            (f.CreateWindowExA)(0, class, class, 0, 0, 0, 1, 1, none, none, none, none)
        };
        if window.is_null() {
            return Err("Windows doesn't make a window".into());
        }
        // SAFETY: the window has just been made, and goes away together with this.
        let hidden = unsafe { Dc::new(f, window, true) }?;
        // SAFETY: the window has a pixel format for OpenGL.
        let old = unsafe { (f.wglCreateContext)(hidden.name) };
        if old.is_null() {
            return Err("the driver has no OpenGL".into());
        }
        // SAFETY: the context belongs to the window's pixel format. Only in it can the function for others be found.
        let create = unsafe {
            (f.wglMakeCurrent)(hidden.name, old);
            known((f.wglGetProcAddress)(
                c"wglCreateContextAttribsARB".as_ptr(),
            ))
        };
        // SAFETY: a function with this name has this type, and null is `None`.
        let create = unsafe {
            std::mem::transmute::<
                *const c_void,
                Option<unsafe extern "system" fn(Pointer, Pointer, *const i32) -> Pointer>,
            >(create)
        };
        let mut name: Pointer = null_mut();
        // Painting needs 3.3 and kernels 4.3. Some drivers give exactly what they are asked for.
        for (major, robust) in [(4, true), (4, false), (3, true), (3, false)] {
            let mut attributes = [
                CONTEXT_MAJOR_VERSION,
                major,
                CONTEXT_MINOR_VERSION,
                3,
                CONTEXT_PROFILE_MASK,
                CONTEXT_CORE_PROFILE_BIT,
                CONTEXT_FLAGS,
                CONTEXT_ROBUST_ACCESS_BIT,
                CONTEXT_RESET_NOTIFICATION_STRATEGY,
                LOSE_CONTEXT_ON_RESET,
                0,
            ];
            if !robust {
                attributes[6] = 0;
            }
            if let Some(create) = create
                && name.is_null()
            {
                // SAFETY: the window has a pixel format, and the list ends with 0.
                name = unsafe { create(hidden.name, null_mut(), attributes.as_ptr()) };
            }
        }
        // SAFETY: nothing uses the first context any more.
        unsafe {
            (f.wglMakeCurrent)(null_mut(), null_mut());
            (f.wglDeleteContext)(old);
        }
        if name.is_null() {
            return Err("the driver has no OpenGL 3.3".into());
        }
        Ok(Self { gl, name, hidden })
    }

    fn find(&self, name: &CStr) -> *const c_void {
        // SAFETY: the name ends with a zero byte.
        let found = known(unsafe { (self.hidden.f.wglGetProcAddress)(name.as_ptr()) });
        if found.is_null() {
            // Functions of OpenGL 1.1 are in the library.
            self.gl.find(name)
        } else {
            found
        }
    }

    fn enter(&self, dc: &Dc) -> bool {
        // SAFETY: both have the same pixel format.
        unsafe { (dc.f.wglMakeCurrent)(dc.name, self.name) != 0 }
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let f = &self.hidden.f;
        // SAFETY: the context isn't used afterwards.
        unsafe {
            (f.wglMakeCurrent)(null_mut(), null_mut());
            (f.wglDeleteContext)(self.name);
        }
    }
}

impl Context {
    /// # Safety
    /// The handles must be valid.
    pub unsafe fn new(
        display: RawDisplayHandle,
        window: Option<RawWindowHandle>,
    ) -> Result<Self, String> {
        // SAFETY: the caller promises the same.
        match unsafe { egl::Context::new(display, window) } {
            Ok(context) => Ok(Self::Angle(context)),
            // Usually it isn't there.
            Err(_) => Driver::new().map(Self::Driver),
        }
    }

    pub fn like(_: Server) -> Result<Self, String> {
        Err("Windows has a server of its own".into())
    }

    pub fn is_for(&self, display: &RawDisplayHandle) -> bool {
        match self {
            Self::Angle(context) => context.is_for(display),
            Self::Driver(_) => matches!(display, RawDisplayHandle::Windows(_)),
        }
    }

    pub fn find(&self, name: &CStr) -> *const c_void {
        match self {
            Self::Angle(context) => context.find(name),
            Self::Driver(driver) => driver.find(name),
        }
    }

    /// # Safety
    /// The handle must be valid until the surface is dropped.
    pub unsafe fn surface(
        &self,
        window: RawWindowHandle,
        size: (u32, u32),
    ) -> Result<Surface, String> {
        match self {
            // SAFETY: the caller promises the same.
            Self::Angle(context) => unsafe { context.surface(window, size) }.map(Surface::Angle),
            Self::Driver(driver) => {
                let RawWindowHandle::Win32(h) = window else {
                    return Err("this is not a window of Windows".into());
                };
                let window = std::ptr::without_provenance_mut(h.hwnd.get() as usize);
                // SAFETY: the caller promises that the window stays valid.
                let dc = unsafe { Dc::new(driver.hidden.f, window, false) }?;
                if !driver.enter(&dc) {
                    return Err("the window is of another kind than others".into());
                }
                let interval = driver.find(c"wglSwapIntervalEXT");
                // SAFETY: a function with this name has this type, and null is `None`. A context is current.
                unsafe {
                    let interval = std::mem::transmute::<
                        *const c_void,
                        Option<unsafe extern "system" fn(i32) -> i32>,
                    >(interval);
                    if let Some(interval) = interval {
                        // Frames are paced elsewhere, so nothing has to wait here.
                        interval(0);
                    }
                }
                Ok(Surface::Driver(dc))
            }
        }
    }

    pub fn enter(&self, surface: Option<&Surface>) -> bool {
        match (self, surface) {
            (Self::Angle(context), None) => context.enter(None),
            (Self::Angle(context), Some(Surface::Angle(surface))) => context.enter(Some(surface)),
            (Self::Driver(driver), None) => driver.enter(&driver.hidden),
            (Self::Driver(driver), Some(Surface::Driver(dc))) => driver.enter(dc),
            _ => false,
        }
    }
}

impl Surface {
    pub fn resize(&mut self, width: u32, height: u32) {
        if let Self::Angle(surface) = self {
            surface.resize(width, height);
        }
    }

    pub fn size(&self, expected: (u32, u32)) -> (u32, u32) {
        match self {
            Self::Angle(surface) => surface.size(expected),
            // Windows are only resized while the program listens.
            Self::Driver(_) => expected,
        }
    }

    pub fn has_ages(&self) -> bool {
        matches!(self, Self::Angle(surface) if surface.has_ages())
    }

    pub fn age(&self) -> u32 {
        match self {
            Self::Angle(surface) => surface.age(),
            Self::Driver(_) => 0,
        }
    }

    pub fn limit(&self, rects: &[IRect], height: u32) {
        if let Self::Angle(surface) = self {
            surface.limit(rects, height);
        }
    }

    pub fn show(&self, rects: &[IRect], height: u32) -> bool {
        match self {
            Self::Angle(surface) => surface.show(rects, height),
            // SAFETY: the window and its device context are valid.
            Self::Driver(dc) => unsafe { (dc.f.SwapBuffers)(dc.name) != 0 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_numbers_are_not_functions() {
        for number in [-1, 0, 1, 2, 3] {
            assert!(known(std::ptr::without_provenance(number as usize)).is_null());
        }
        let real: *const c_void = std::ptr::without_provenance(0x1_0000);
        assert_eq!(known(real), real);
    }
}
