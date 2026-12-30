//! Pictures on the clipboard. Many programs only know them as a DIB, which is a bitmap in memory, so a PNG becomes one and back. GDI+ does the work.

use std::ptr::null_mut;

use windows_sys::Win32::Graphics::Gdi::{BI_BITFIELDS, BI_RGB, BITMAPV5HEADER, LCS_GM_IMAGES};
use windows_sys::Win32::Graphics::GdiPlus::{
    BitmapData, GdipBitmapLockBits, GdipBitmapUnlockBits, GdipCreateBitmapFromScan0,
    GdipCreateBitmapFromStream, GdipDisposeImage, GdipGetImageHeight, GdipGetImageWidth,
    GdipSaveImageToStream, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBitmap,
    ImageLockModeRead, Rect,
};
use windows_sys::Win32::System::Com::STREAM_SEEK_END;
use windows_sys::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, GetHGlobalFromStream,
};
use windows_sys::Win32::UI::Shell::SHCreateMemStream;
use windows_sys::core::GUID;

use super::clipboard::with_bytes;
use super::com::{Com, IStream};
use crate::clipboard::MAX_BYTES;

/// 32 bits for each pixel, without and with alpha.
const RGB: i32 = 0x0002_2009;
const ARGB: i32 = 0x0026_200a;

static PNG_ENCODER: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);

/// `LCS_sRGB`, whose letters are written as a number.
const SRGB: u32 = u32::from_be_bytes(*b"sRGB");

/// GDI+ while it is needed.
struct GdiPlus(usize);

impl GdiPlus {
    fn start() -> Option<Self> {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..GdiplusStartupInput::default()
        };
        let mut token = 0;
        // SAFETY: valid pointers. The last one is only needed for another way of using it.
        let status = unsafe { GdiplusStartup(&raw mut token, &raw const input, null_mut()) };
        (status == 0).then_some(Self(token))
    }
}

impl Drop for GdiPlus {
    fn drop(&mut self) {
        // SAFETY: it was started, and all bitmaps are gone.
        unsafe { GdiplusShutdown(self.0) };
    }
}

struct Bitmap<'a> {
    bitmap: *mut GpBitmap,
    /// It lives no longer than this.
    _running: &'a GdiPlus,
}

impl<'a> Bitmap<'a> {
    fn new(running: &'a GdiPlus, make: impl FnOnce(*mut *mut GpBitmap) -> i32) -> Option<Self> {
        let mut bitmap = null_mut();
        let status = make(&raw mut bitmap);
        (status == 0 && !bitmap.is_null()).then_some(Self {
            bitmap,
            _running: running,
        })
    }

    /// Reads a file of any kind that the system knows.
    fn read(running: &'a GdiPlus, file: &[u8]) -> Option<Self> {
        // SAFETY: the stream copies the bytes, which are as many as is said, and the bitmap has a reference to the stream.
        unsafe {
            let len = u32::try_from(file.len()).ok()?;
            let stream = Com::<IStream>::from(0, SHCreateMemStream(file.as_ptr(), len))?;
            Self::new(running, |to| GdipCreateBitmapFromStream(stream.this(), to))
        }
    }
}

impl Drop for Bitmap<'_> {
    fn drop(&mut self) {
        // SAFETY: it is ours.
        unsafe { GdipDisposeImage(self.bitmap.cast()) };
    }
}

/// A PNG as `CF_DIBV5`, from which the system makes the older formats.
pub(super) fn to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let running = GdiPlus::start()?;
    let picture = Bitmap::read(&running, png)?;
    let (mut width, mut height) = (0, 0);
    // SAFETY: a valid bitmap, and valid pointers.
    unsafe {
        GdipGetImageWidth(picture.bitmap.cast(), &raw mut width);
        GdipGetImageHeight(picture.bitmap.cast(), &raw mut height);
    }
    let row = (width as usize).checked_mul(4)?;
    let size = u32::try_from(row.checked_mul(height as usize)?).ok()?;
    let area = Rect {
        X: 0,
        Y: 0,
        Width: i32::try_from(width).ok()?,
        Height: i32::try_from(height).ok()?,
    };
    // SAFETY: numbers, for which zero is allowed.
    let mut header: BITMAPV5HEADER = unsafe { std::mem::zeroed() };
    header.bV5Size = size_of::<BITMAPV5HEADER>() as u32;
    header.bV5Width = area.Width;
    header.bV5Height = area.Height;
    header.bV5Planes = 1;
    header.bV5BitCount = 32;
    header.bV5Compression = BI_BITFIELDS;
    header.bV5SizeImage = size;
    header.bV5RedMask = 0x00ff_0000;
    header.bV5GreenMask = 0x0000_ff00;
    header.bV5BlueMask = 0x0000_00ff;
    header.bV5AlphaMask = 0xff00_0000;
    header.bV5CSType = SRGB;
    header.bV5Intent = LCS_GM_IMAGES as u32;
    let mut dib = Vec::with_capacity(size_of::<BITMAPV5HEADER>() + size as usize);
    let mut data = BitmapData::default();
    // SAFETY: the header has no gaps. Each row of the locked bits has at least this many bytes, and is `Stride` away from the one before it.
    unsafe {
        let start = (&raw const header).cast::<u8>();
        dib.extend_from_slice(std::slice::from_raw_parts(start, size_of_val(&header)));
        let mode = ImageLockModeRead as u32;
        if GdipBitmapLockBits(picture.bitmap, &raw const area, mode, ARGB, &raw mut data) != 0 {
            return None;
        }
        // The last row comes first. Few programs can read it in the other order.
        for y in (0..height as isize).rev() {
            let start = data.Scan0.cast::<u8>().offset(y * data.Stride as isize);
            dib.extend_from_slice(std::slice::from_raw_parts(start, row));
        }
        GdipBitmapUnlockBits(picture.bitmap, &raw mut data);
    }
    Some(dib)
}

/// What a DIB says about itself, as far as its size allows it.
#[derive(Debug, PartialEq)]
struct Dib {
    width: usize,
    height: usize,
    /// Whether the first row comes first.
    is_top_down: bool,
    /// Whether each pixel is blue, green, red and one more byte.
    is_bgra: bool,
    /// Where the pixels begin.
    start: usize,
    stride: usize,
}

impl Dib {
    /// None for what is wrong, or packed. Nobody puts that there: a few bytes could claim to be a picture that needs all the memory.
    fn new(dib: &[u8]) -> Option<Self> {
        let number = |at: usize| Some(u32::from_le_bytes(*dib.get(at..)?.first_chunk()?));
        let header = number(0)? as usize;
        let (width, height) = (number(4)? as i32, number(8)? as i32);
        let depth = number(12)? >> 16;
        let packing = number(16)?;
        let colors = number(32)? as usize;
        if !(40..=124).contains(&header)
            || !(1..=0xffff).contains(&width)
            || !(1..=0xffff).contains(&height.unsigned_abs())
            || ![BI_RGB, BI_BITFIELDS].contains(&packing)
        {
            return None;
        }
        let table = match depth {
            1 | 4 | 8 if colors == 0 => 1 << depth,
            1 | 4 | 8 | 16 | 24 | 32 if colors <= 256 => colors,
            _ => return None,
        };
        // They are a part of longer headers.
        let masks = if header == 40 && packing == BI_BITFIELDS {
            12
        } else {
            0
        };
        let is_usual = || {
            packing == BI_RGB
                || [number(40), number(44), number(48)] == [0xff_0000, 0xff00, 0xff].map(Some)
        };
        let found = Self {
            width: width as usize,
            height: height.unsigned_abs() as usize,
            is_top_down: height < 0,
            is_bgra: depth == 32 && is_usual(),
            start: header + masks + table * 4,
            stride: (width as usize * depth as usize).div_ceil(32) * 4,
        };
        // With one bit for each, few bytes are many pixels, and whoever reads the PNG needs four bytes for each.
        if found.width * found.height > MAX_BYTES / 4 {
            return None;
        }
        let size = found.stride.checked_mul(found.height)?;
        (found.start.checked_add(size)? <= dib.len()).then_some(found)
    }
}

/// A PNG of `CF_DIB` or `CF_DIBV5`.
pub(super) fn to_png(dib: &[u8]) -> Option<Vec<u8>> {
    let info = Dib::new(dib)?;
    let running = GdiPlus::start()?;
    let picture = if info.is_bgra {
        // The system ignores alpha here, but programs mean it. Those that don't have it leave it at zero.
        let pixels = &dib[info.start..][..info.stride * info.height];
        let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
        let (first, stride) = if info.is_top_down {
            (0, info.stride as i32)
        } else {
            (info.stride * (info.height - 1), -(info.stride as i32))
        };
        let format = if has_alpha { ARGB } else { RGB };
        // SAFETY: `Dib` has checked that all rows are there, and they live longer than the bitmap.
        Bitmap::new(&running, |to| unsafe {
            GdipCreateBitmapFromScan0(
                info.width as i32,
                info.height as i32,
                stride,
                format,
                pixels[first..].as_ptr(),
                to,
            )
        })?
    } else {
        // With this in front it is a BMP file.
        let mut file = Vec::with_capacity(14 + dib.len());
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&u32::try_from(14 + dib.len()).ok()?.to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(&(14 + info.start as u32).to_le_bytes());
        file.extend_from_slice(dib);
        Bitmap::read(&running, &file)?
    };
    // SAFETY: valid objects and pointers. The memory belongs to the stream, which is larger than what was written into it.
    unsafe {
        let mut stream = null_mut();
        let result = CreateStreamOnHGlobal(null_mut(), 1, &raw mut stream);
        let stream = Com::<IStream>::from(result, stream)?;
        let encoder = &raw const PNG_ENCODER;
        let status = GdipSaveImageToStream(
            picture.bitmap.cast(),
            stream.this(),
            encoder,
            std::ptr::null(),
        );
        let (mut len, mut memory) = (0, null_mut());
        if status != 0
            || (stream.Seek)(stream.this(), 0, STREAM_SEEK_END, &raw mut len) < 0
            || GetHGlobalFromStream(stream.this(), &raw mut memory) < 0
        {
            return None;
        }
        with_bytes(memory, |bytes| {
            bytes.get(..len as usize).map(<[u8]>::to_vec)
        })
        .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with these pixels, the last row first.
    fn dib(width: i32, height: i32, depth: u16, packing: u32, rest: &[u8]) -> Vec<u8> {
        let mut dib = Vec::new();
        for number in [40, width, height, i32::from(depth) << 16 | 1] {
            dib.extend_from_slice(&number.to_le_bytes());
        }
        dib.extend_from_slice(&packing.to_le_bytes());
        dib.resize(40, 0);
        dib.extend_from_slice(rest);
        dib
    }

    #[test]
    fn pictures_become_pngs_and_back() {
        // Two rows of two pixels: half of blue, green, red, and white.
        let pixels = [
            [255, 0, 0, 128, 0, 255, 0, 255],
            [0, 0, 255, 255, 255, 255, 255, 255],
        ];
        let png = to_png(&dib(2, 2, 32, BI_RGB, pixels.as_flattened())).unwrap();
        assert!(crate::clipboard::is_png(&png) && png.ends_with(b"IEND\xae\x42\x60\x82"));
        let back = to_dib(&png).unwrap();
        assert_eq!(&back[124..], pixels.as_flattened());
        let info = Dib::new(&back).unwrap();
        assert_eq!((info.width, info.height, info.start), (2, 2, 124));
        assert!(info.is_bgra && !info.is_top_down);
        assert_eq!(to_png(&back).unwrap(), png);
        // Upside down.
        let turned = to_png(&dib(2, -2, 32, BI_RGB, pixels.as_flattened())).unwrap();
        let turned = to_dib(&turned).unwrap();
        assert_eq!(turned[124..132], pixels[1]);
        // Without alpha.
        let opaque = to_png(&dib(1, 1, 32, BI_RGB, &[1, 2, 3, 0])).unwrap();
        assert_eq!(to_dib(&opaque).unwrap()[124..], [1, 2, 3, 255]);
        let small = to_png(&dib(1, 1, 24, BI_RGB, &[1, 2, 3, 0])).unwrap();
        assert_eq!(to_dib(&small).unwrap()[124..], [1, 2, 3, 255]);
        // Two colors, of which the second is used.
        let table = [0, 0, 0, 0, 7, 8, 9, 0, 0x80, 0, 0, 0];
        let two = to_png(&dib(1, 1, 1, BI_RGB, &table)).unwrap();
        assert_eq!(to_dib(&two).unwrap()[124..], [7, 8, 9, 255]);
    }

    #[test]
    fn sizes_are_not_trusted() {
        assert!(Dib::new(&dib(2, 2, 32, BI_RGB, &[0; 16])).is_some());
        assert_eq!(Dib::new(&dib(2, 2, 32, BI_RGB, &[0; 15])), None);
        assert_eq!(Dib::new(&dib(2, 2, 32, BI_BITFIELDS, &[0; 16])), None);
        assert_eq!(Dib::new(&dib(0xffff, 0xffff, 32, BI_RGB, &[0; 16])), None);
        assert_eq!(Dib::new(&dib(-1, 1, 32, BI_RGB, &[0; 16])), None);
        assert_eq!(Dib::new(&dib(1, i32::MIN, 32, BI_RGB, &[0; 16])), None);
        assert_eq!(Dib::new(&dib(1, 0, 32, BI_RGB, &[0; 16])), None);
        // All of it is there, but it would need more memory than anybody means.
        let bits = |rows: i32| dib(0x4000, rows, 1, BI_RGB, &vec![0; 8 + 0x800 * rows as usize]);
        assert!(Dib::new(&bits(0x1000)).is_some());
        assert_eq!(Dib::new(&bits(0x1001)), None);
        // Packed in runs.
        assert_eq!(Dib::new(&dib(1, 1, 8, 1, &[0; 2000])), None);
        assert_eq!(Dib::new(&[40, 0, 0, 0]), None);
        assert_eq!(to_dib(b"\x89PNG\r\n\x1a\n and nothing"), None);
    }
}
