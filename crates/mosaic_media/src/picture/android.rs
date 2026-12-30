//! `AImageReader`, into which the decoders and the cameras of a phone put their pictures. It is there from Android 7 on.

use std::ffi::c_void;
use std::ptr::null_mut;

use super::convert::{Colors, Plane, Planes};
use crate::dl::library;

type Object = *mut c_void;

library! {
    Images c"libmediandk.so" {
        fn AImageReader_new(i32, i32, i32, i32, *mut Object) -> i32;
        fn AImageReader_delete(Object);
        fn AImageReader_getWindow(Object, *mut Object) -> i32;
        fn AImageReader_acquireNextImage(Object, *mut Object) -> i32;
        fn AImageReader_acquireLatestImage(Object, *mut Object) -> i32;
        fn AImage_delete(Object);
        fn AImage_getCropRect(Object, *mut Crop) -> i32;
        fn AImage_getPlanePixelStride(Object, i32, *mut i32) -> i32;
        fn AImage_getPlaneRowStride(Object, i32, *mut i32) -> i32;
        fn AImage_getPlaneData(Object, i32, *mut *mut u8, *mut i32) -> i32;
    }
}

/// `AImageCropRect`
#[repr(C)]
#[derive(Default)]
struct Crop {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Brightness and color apart, in some order.
const YUV: i32 = 0x23;

/// A place for pictures.
pub(crate) struct Reader {
    images: &'static Images,
    reader: Object,
}

// SAFETY: it may be used from any thread, and only one has it.
unsafe impl Send for Reader {}

impl Reader {
    /// Pictures are about so large. Nothing if this system is too old.
    pub fn new(width: i32, height: i32) -> Option<Self> {
        const MOST: i32 = 3;
        let images = Images::get()?;
        let mut reader = null_mut();
        // SAFETY: the pointer is valid.
        let done = unsafe { (images.AImageReader_new)(width, height, YUV, MOST, &mut reader) };
        (done == 0 && !reader.is_null()).then_some(Self { images, reader })
    }

    /// The `ANativeWindow` that others paint into. It lives as long as this.
    pub fn window(&self) -> Option<Object> {
        let mut window = null_mut();
        // SAFETY: the reader lives, and the pointer is valid.
        let done = unsafe { (self.images.AImageReader_getWindow)(self.reader, &mut window) };
        (done == 0 && !window.is_null()).then_some(window)
    }

    /// Shows the next picture, or the last one and none before it. `false` if there is none.
    pub fn take(&self, is_last: bool, colors: Colors, see: &mut dyn FnMut(&Planes<'_>)) -> bool {
        let images = self.images;
        let mut image = null_mut();
        let acquire = if is_last {
            images.AImageReader_acquireLatestImage
        } else {
            images.AImageReader_acquireNextImage
        };
        // SAFETY: the reader lives, the pointer is valid, and the picture is given back when it isn't used any more.
        unsafe {
            if acquire(self.reader, &mut image) != 0 || image.is_null() {
                return false;
            }
            self.look(image, colors, see);
            (images.AImage_delete)(image);
        }
        true
    }

    /// # Safety
    /// The picture must live.
    unsafe fn look(
        &self,
        image: Object,
        colors: Colors,
        see: &mut dyn FnMut(&Planes<'_>),
    ) -> Option<()> {
        let images = self.images;
        let mut crop = Crop::default();
        // SAFETY: the caller promises that the picture lives, and the pointers are valid.
        if unsafe { (images.AImage_getCropRect)(image, &mut crop) } != 0 {
            return None;
        }
        // Colors are there for two columns and rows.
        let left = usize::try_from(crop.left).ok()? & !1;
        let top = usize::try_from(crop.top).ok()? & !1;
        let width = usize::try_from(crop.right).ok()?.checked_sub(left)?;
        let height = usize::try_from(crop.bottom).ok()?.checked_sub(top)?;
        let part = |number: i32, left: usize, top: usize| {
            let (mut step, mut row, mut bytes, mut size) = (0, 0, null_mut(), 0);
            // SAFETY: as above. The bytes are there as long as the picture.
            unsafe {
                let is_there = (images.AImage_getPlanePixelStride)(image, number, &mut step) == 0
                    && (images.AImage_getPlaneRowStride)(image, number, &mut row) == 0
                    && (images.AImage_getPlaneData)(image, number, &mut bytes, &mut size) == 0;
                if !is_there || bytes.is_null() {
                    return None;
                }
                let bytes = std::slice::from_raw_parts(bytes, usize::try_from(size).ok()?);
                let (step, row) = (usize::try_from(step).ok()?, usize::try_from(row).ok()?);
                let bytes = bytes.get(top * row + left * step..)?;
                Some(Plane { bytes, row, step })
            }
        };
        see(&Planes {
            width,
            height,
            y: part(0, left, top)?,
            u: part(1, left / 2, top / 2)?,
            v: part(2, left / 2, top / 2)?,
            colors,
        });
        Some(())
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: nobody paints into it any more, and it isn't used any more.
        unsafe { (self.images.AImageReader_delete)(self.reader) };
    }
}
