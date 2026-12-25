//! OpenGL ES 3.1 through ANGLE, for computers whose own OpenGL has no compute shaders, and where nothing should be painted.
//!
//! `MOSAIC_ANGLE` is a folder with `libEGL` and `libGLESv2`, which many programs bring along. With SwiftShader next to them, which is software, they
//! have OpenGL ES 3.1 also on macOS.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};

unsafe extern "C" {
    fn dlopen(name: *const c_char, how: i32) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *const c_void;
    fn dlerror() -> *const c_char;
}

type Pointer = *mut c_void;
type GetProc = unsafe extern "C" fn(*const c_char) -> *const c_void;

/// A context, which stays until the program ends.
#[derive(Clone, Copy)]
pub struct Angle {
    get: GetProc,
    display: Pointer,
    surface: Pointer,
    context: Pointer,
}

impl Angle {
    /// The one that `MOSAIC_ANGLE` names.
    pub fn new() -> Option<Self> {
        let folder = std::env::var("MOSAIC_ANGLE").ok()?;
        let end = if cfg!(target_vendor = "apple") {
            "dylib"
        } else {
            "so"
        };
        let path = CString::new(format!("{folder}/libEGL.{end}")).unwrap();
        // SAFETY: all types and numbers are those of the headers of EGL and ANGLE.
        unsafe {
            let library = dlopen(path.as_ptr(), 2);
            assert!(!library.is_null(), "{:?}", CStr::from_ptr(dlerror()));
            let get: GetProc = std::mem::transmute(dlsym(library, c"eglGetProcAddress".as_ptr()));
            let display: unsafe extern "C" fn(u32, Pointer, *const isize) -> Pointer =
                std::mem::transmute(get(c"eglGetPlatformDisplay".as_ptr()));
            let initialize: unsafe extern "C" fn(Pointer, *mut i32, *mut i32) -> u32 =
                std::mem::transmute(get(c"eglInitialize".as_ptr()));
            let choose: unsafe extern "C" fn(
                Pointer,
                *const i32,
                *mut Pointer,
                i32,
                *mut i32,
            ) -> u32 = std::mem::transmute(get(c"eglChooseConfig".as_ptr()));
            let create: unsafe extern "C" fn(Pointer, Pointer, Pointer, *const i32) -> Pointer =
                std::mem::transmute(get(c"eglCreateContext".as_ptr()));
            let surface: unsafe extern "C" fn(Pointer, Pointer, *const i32) -> Pointer =
                std::mem::transmute(get(c"eglCreatePbufferSurface".as_ptr()));
            // The platform ANGLE, of the type Vulkan, with SwiftShader as its device.
            let kind = [0x3203, 0x3450, 0x3209, 0x3487, 0x3038];
            let display = display(0x3202, null_mut(), kind.as_ptr());
            let is_there = initialize(display, null_mut(), null_mut()) != 0;
            assert!(
                is_there,
                "ANGLE finds no SwiftShader: start the test in its folder"
            );
            let (mut config, mut count) = (null_mut(), 0);
            // OpenGL ES 3, and surfaces that aren't shown.
            let wanted = [0x3040, 0x40, 0x3033, 1, 0x3038];
            choose(display, wanted.as_ptr(), &raw mut config, 1, &raw mut count);
            let version = [0x3098, 3, 0x30fb, 1, 0x3038];
            let context = create(display, config, null_mut(), version.as_ptr());
            assert!(
                count == 1 && !context.is_null(),
                "there is no OpenGL ES 3.1"
            );
            let size = [0x3057, 1, 0x3056, 1, 0x3038];
            let surface = surface(display, config, size.as_ptr());
            Some(Self {
                get,
                display,
                surface,
                context,
            })
        }
    }

    pub fn enter(&self) -> bool {
        // SAFETY: as above. All of these belong together.
        unsafe {
            let make: unsafe extern "C" fn(Pointer, Pointer, Pointer, Pointer) -> u32 =
                std::mem::transmute((self.get)(c"eglMakeCurrent".as_ptr()));
            make(self.display, self.surface, self.surface, self.context) != 0
        }
    }

    pub fn find(&self, name: &CStr) -> *const c_void {
        // SAFETY: the name ends with a zero byte.
        let found = unsafe { (self.get)(name.as_ptr()) };
        if found.is_null() { null() } else { found }
    }
}
