//! Memory that both the program and GDI can draw into, and how it gets into a window.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BitBlt,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush,
    HBITMAP, HDC, HGDIOBJ, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect,
};

use crate::geometry::{Damage, PxRect};

/// Sizes grow in steps, so that a window that is being resized doesn't need new memory all the time.
const STEP: u32 = 128;

/// A picture in memory.
pub(super) struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    /// What the context had before, which has to be put back at the end.
    before: HGDIOBJ,
    pixels: *mut u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

impl Surface {
    /// Room for at least this size.
    pub(super) fn new(width: u32, height: u32) -> Option<Self> {
        let (width, height) = (width.next_multiple_of(STEP), height.next_multiple_of(STEP));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: i32::try_from(width).ok()?,
                // Negative: the first row is the top one.
                biHeight: -i32::try_from(height).ok()?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                // SAFETY: only numbers.
                ..unsafe { std::mem::zeroed() }
            },
            // SAFETY: only numbers.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: the description is valid, and everything that is made here is freed in `drop`, or right away.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut pixels = null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut pixels,
                null_mut(),
                0,
            );
            if bitmap.is_null() || pixels.is_null() {
                DeleteDC(dc);
                return None;
            }
            let before = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                before,
                pixels: pixels.cast(),
                width,
                height,
            })
        }
    }

    pub(super) fn fits(&self, width: u32, height: u32) -> bool {
        // Much larger than necessary is no good either.
        (width..=width.saturating_mul(2) + 2 * STEP).contains(&self.width)
            && (height..=height.saturating_mul(2) + 2 * STEP).contains(&self.height)
    }

    /// The first pixel, for as many rows of `width` as needed. GDI is done with it.
    pub(super) fn pixels(&self) -> *mut u32 {
        // SAFETY: no arguments. Copies that were asked for before may still wait in a queue.
        unsafe { GdiFlush() };
        self.pixels
    }

    /// Copies a part into a window.
    pub(super) fn copy_to(&self, dc: HDC, r: PxRect) {
        // SAFETY: both contexts are valid. Parts outside are cut off.
        unsafe { BitBlt(dc, r.x, r.y, r.width, r.height, self.dc, r.x, r.y, SRCCOPY) };
    }

    /// Replaces the content of a window whose pixels have transparency.
    pub(super) fn blend_to(&self, window: HWND, width: u32, height: u32, damage: &Damage) {
        let all = damage
            .rects()
            .iter()
            .fold(PxRect::default(), |a, &b| a.union(b));
        if all.is_empty() {
            return;
        }
        let dirty = RECT {
            left: all.x,
            top: all.y,
            right: all.x + all.width,
            bottom: all.y + all.height,
        };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let start = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: null_mut(),
            pptDst: null(),
            psize: &raw const size,
            hdcSrc: self.dc,
            pptSrc: &raw const start,
            crKey: 0,
            pblend: &raw const blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &raw const dirty,
        };
        // SAFETY: everything that is pointed to lives until the end of this function.
        unsafe { UpdateLayeredWindowIndirect(window, &raw const info) };
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: made in `new`, and nobody else has them.
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_kept_while_sizes_are_similar() {
        let s = Surface::new(300, 200).unwrap();
        assert_eq!((s.width, s.height), (384, 256));
        assert!(s.fits(300, 200) && s.fits(384, 256) && s.fits(100, 100));
        assert!(!s.fits(385, 200) && !s.fits(300, 257) && !s.fits(10, 200));
        let len = (s.width * s.height) as usize;
        // SAFETY: as large as this, and nobody else uses it.
        let pixels = unsafe { std::slice::from_raw_parts_mut(s.pixels(), len) };
        pixels.fill(7);
        assert_eq!(pixels[len - 1], 7);
    }
}
