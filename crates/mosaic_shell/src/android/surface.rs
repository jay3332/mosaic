//! What the program draws, and showing it.
//!
//! The system hands out buffers that it brings up to date itself, except for the part that is going to be drawn, and it wants to know that part
//! before. The program only knows it after. So it draws into memory of its own, and what changed is copied from there.

use std::ffi::c_void;
use std::ptr::NonNull;

use raw_window_handle::{AndroidDisplayHandle, AndroidNdkWindowHandle};

use crate::app::{PixelFormat, Target, copy_rect};
use crate::geometry::{Damage, PxRect};
use crate::shell::RawWindow;

/// R, G, B, A bytes.
const RGBA: i32 = 1;
/// The same without transparency.
const RGBX: i32 = 2;

/// `ANativeWindow_Buffer`.
#[repr(C)]
struct Buffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut u32,
    reserved: [u32; 6],
}

/// `ARect`.
#[repr(C)]
struct Edges {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_fromSurface(
        env: *mut jni::sys::JNIEnv,
        surface: jni::sys::jobject,
    ) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
    fn ANativeWindow_setBuffersGeometry(
        window: *mut c_void,
        width: i32,
        height: i32,
        format: i32,
    ) -> i32;
    fn ANativeWindow_lock(window: *mut c_void, buffer: *mut Buffer, dirty: *mut Edges) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
}

/// What the activity shows the picture in. The system takes it away when the program isn't seen.
pub(super) struct Surface(NonNull<c_void>);

impl Surface {
    pub(super) fn new(env: &jni::Env, surface: &jni::objects::JObject) -> Option<Self> {
        // SAFETY: the reference is one to a surface, and valid during the call. The result is owned.
        NonNull::new(unsafe { ANativeWindow_fromSurface(env.get_raw(), surface.as_raw()) })
            .map(Self)
    }

    pub(super) fn raw(&self) -> RawWindow {
        RawWindow {
            window: AndroidNdkWindowHandle::new(self.0).into(),
            display: AndroidDisplayHandle::new().into(),
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: owned.
        unsafe { ANativeWindow_release(self.0.as_ptr()) };
    }
}

/// The picture that the program draws.
#[derive(Default)]
pub(super) struct Picture {
    pixels: Vec<u32>,
    width: u32,
    height: u32,
    /// The program has drawn it.
    drawn: bool,
    /// The surface has it.
    shown: bool,
}

impl Picture {
    /// The surface has nothing of it, or nothing that can be relied on.
    pub(super) fn invalidate(&mut self) {
        self.shown = false;
    }

    /// Frees the memory.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Where to draw.
    pub(super) fn target(&mut self, width: u32, height: u32, scale: f32, time: f64) -> Target<'_> {
        if (self.width, self.height) != (width, height) || self.pixels.is_empty() {
            self.clear();
            self.pixels = vec![0; width as usize * height as usize];
            (self.width, self.height) = (width, height);
        }
        Target {
            pixels: &mut self.pixels,
            width,
            height,
            stride: width,
            format: PixelFormat::Rgba,
            scale,
            age: u32::from(self.drawn),
            stale: if self.drawn {
                Damage::NONE
            } else {
                Damage::ALL
            },
            time,
            previous: None,
        }
    }

    /// Shows it after these parts changed.
    pub(super) fn show(&mut self, surface: &Surface, transparent: bool, damage: &Damage) {
        self.drawn = true;
        let all = PxRect::new(0, 0, self.width as i32, self.height as i32);
        let damage = if self.shown { *damage } else { Damage::ALL };
        let changed = damage.clipped(self.width, self.height);
        // The system takes one area.
        let part = changed
            .rects()
            .iter()
            .fold(PxRect::default(), |a, &b| a.union(b));
        if part.is_empty() {
            return;
        }
        let window = surface.0.as_ptr();
        let mut buffer = Buffer {
            width: 0,
            height: 0,
            stride: 0,
            format: 0,
            bits: std::ptr::null_mut(),
            reserved: [0; 6],
        };
        let mut dirty = Edges {
            left: part.x,
            top: part.y,
            right: part.x + part.width,
            bottom: part.y + part.height,
        };
        // SAFETY: a valid window, and both structures are defined like those of the system.
        let locked = unsafe {
            let format = if transparent { RGBA } else { RGBX };
            if !self.shown {
                ANativeWindow_setBuffersGeometry(window, all.width, all.height, format);
            }
            ANativeWindow_lock(window, &raw mut buffer, &raw mut dirty) == 0
        };
        if !locked {
            // The surface is going away. Its successor needs everything.
            self.shown = false;
            return;
        }
        let bounds = PxRect::new(0, 0, buffer.width, buffer.height).intersect(all);
        let area = PxRect::new(
            dirty.left,
            dirty.top,
            dirty.right - dirty.left,
            dirty.bottom - dirty.top,
        );
        let area = area.intersect(bounds);
        if !buffer.bits.is_null() && !area.is_empty() && buffer.stride >= buffer.width {
            // SAFETY: while it is locked, the memory is there and only used here, with this many rows of this many pixels. Both formats have four
            // bytes in a pixel.
            let to = unsafe {
                std::slice::from_raw_parts_mut(
                    buffer.bits,
                    buffer.stride as usize * buffer.height as usize,
                )
            };
            copy(
                to,
                buffer.stride as usize,
                &self.pixels,
                self.width as usize,
                area,
            );
        }
        // SAFETY: it was locked.
        self.shown = unsafe { ANativeWindow_unlockAndPost(window) } == 0;
    }
}

/// Copies an area between pictures. It lies inside of both.
fn copy(to: &mut [u32], to_stride: usize, from: &[u32], from_stride: usize, area: PxRect) {
    if to_stride == from_stride {
        return copy_rect(to, from, to_stride, area);
    }
    let (x, width) = (area.x as usize, area.width as usize);
    for y in area.y as usize..(area.y + area.height) as usize {
        let (a, b) = (y * to_stride + x, y * from_stride + x);
        to[a..a + width].copy_from_slice(&from[b..b + width]);
    }
}
