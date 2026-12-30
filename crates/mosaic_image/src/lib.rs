//! Turns image files into pixels.
//!
//! [`probe`] reads the header, [`decode`] makes [`Pixels`], [`Animation`] plays the frames of animated files, and
//! [`resample`] and [`mipmaps`] make other sizes. [`encode_png`] writes a file again. [`decode_straight`] and
//! [`encode_png_straight`] are for programs that change pixels.
//!
//! The crate ends up inside people's apps, where files come from the network. So it is safe Rust without dependencies,
//! no input makes it panic, and what it allocates is bounded by [`Options::max_pixels`] and the size of the file.
#![forbid(unsafe_code)]
// Helpers that only some formats use. With all of the default formats, everything has to be used.
#![cfg_attr(
    not(all(feature = "png", feature = "jpeg", feature = "webp", feature = "gif")),
    allow(
        dead_code,
        irrefutable_let_patterns,
        unreachable_code,
        unused_variables
    )
)]

#[cfg(any(feature = "png", feature = "webp"))]
mod bits;
mod color;
mod exif;
mod icc;
mod scale;
mod sink;
mod straight;

mod anim;
#[cfg(feature = "gif")]
mod gif;
#[cfg(feature = "jpeg")]
mod jpeg;
#[cfg(feature = "png")]
mod png;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "webp")]
mod webp;

#[cfg(test)]
mod test_util;

pub use anim::{Animation, Frame};
pub use exif::Orientation;
#[cfg(feature = "png")]
pub use png::{encode_png, encode_png_straight};
pub use scale::{mipmaps, resample};
pub use straight::decode_straight;

use std::fmt;

/// The kinds of files this crate knows. Which ones it can decode depends on its Cargo features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// PNG and animated PNG.
    Png,
    /// Baseline and progressive JPEG.
    Jpeg,
    /// Lossy, lossless and animated WebP.
    WebP,
    /// GIF, still and animated.
    Gif,
    /// A subset of SVG without text.
    Svg,
}

impl Format {
    /// Recognizes a format from the first bytes of a file.
    pub fn detect(bytes: &[u8]) -> Option<Format> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            Some(Format::Jpeg)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Format::WebP)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Format::Gif)
        } else if looks_like_svg(bytes) {
            Some(Format::Svg)
        } else {
            None
        }
    }
}

/// XML whose first element is `svg`. That can come after long comments and declarations.
fn looks_like_svg(bytes: &[u8]) -> bool {
    let mut rest = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let narrow: Vec<u8>;
    if let [0xff, 0xfe, wide @ ..] | [0xfe, 0xff, wide @ ..] = bytes {
        // UTF-16, where one byte of each ASCII character is 0.
        let wide = &wide[..wide.len().min(1 << 16)];
        narrow = wide.iter().copied().filter(|b| *b != 0).collect();
        rest = &narrow;
    }
    let mut in_brackets = false;
    loop {
        rest = rest.trim_ascii_start();
        if in_brackets {
            // Declarations of a document type.
            let next = rest.iter().position(|b| matches!(b, b'<' | b']'));
            rest = &rest[next.unwrap_or(rest.len())..];
        }
        let end: &[u8] = match rest {
            [b']', ..] if in_brackets => {
                in_brackets = false;
                b">"
            }
            [b'<', b'!', b'-', b'-', ..] => b"-->",
            [b'<', b'?', ..] => b"?>",
            [b'<', b'!', ..] => match rest.iter().find(|b| matches!(b, b'[' | b'>')) {
                Some(b'[') if !in_brackets => {
                    in_brackets = true;
                    b"["
                }
                _ => b">",
            },
            [b'<', name @ ..] if !in_brackets => {
                let is_end = |b: &u8| b.is_ascii_whitespace() || matches!(b, b'>' | b'/');
                let name = name.split(is_end).next().unwrap_or(name);
                return name == b"svg" || name.ends_with(b":svg");
            }
            // In the value of an entity.
            [b'<', ..] => b"<",
            _ => return false,
        };
        match rest.windows(end.len()).position(|w| w == end) {
            Some(at) => rest = &rest[at + end.len()..],
            None => return false,
        }
    }
}

/// What the header of a file says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// The kind of file.
    pub format: Format,
    /// Width in pixels as shown, which is after applying `orientation`.
    pub width: u32,
    /// Height in pixels as shown, which is after applying `orientation`.
    pub height: u32,
    /// Whether the file says that it can have transparent pixels. Damaged GIF and WebP files can be wrong about it, but
    /// [`Pixels::is_opaque`] is not.
    pub has_alpha: bool,
    /// The number of frames of an animation, and 1 for a still image.
    pub frames: u32,
    /// How the stored picture is turned before it is shown. [`decode`] does this itself.
    pub orientation: Orientation,
}

/// Limits and wishes for [`decode`].
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Files with more pixels than this are refused with [`Error::TooLarge`]. The default is 2^26, about 67 million,
    /// which takes 256 MB when decoded.
    pub max_pixels: u64,
    /// The size that will be shown, in pixels. The result has exactly this size, except that it is never wider or
    /// higher than the picture itself: enlarging is left to whoever paints it. An SVG drawing has no pixels of its own,
    /// so it always gets this size, and `max_pixels` applies to it.
    pub target: Option<(u32, u32)>,
    /// The frame of an animation, counted from 0. All frames before it have to be decoded, too, which can take long for large
    /// files from strangers.
    pub frame: u32,
    /// The numbers of a still picture exactly as the file has them, for pictures that aren't colors, such as the normals
    /// of a surface: neither turned nor converted from a color profile nor multiplied with opacity, and in their own
    /// size whatever `target` says. Drawings don't change by it, and neither does anything that is made of frames, which
    /// every GIF is.
    pub raw: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_pixels: 1 << 26,
            target: None,
            frame: 0,
            raw: false,
        }
    }
}

/// A picture: rows from top to bottom, without gaps, of premultiplied sRGB pixels with the bytes red, green, blue, alpha.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    /// Pixels per row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub data: Vec<u8>,
}

impl Pixels {
    /// Whether no pixel is transparent. Looks at every pixel.
    pub fn is_opaque(&self) -> bool {
        self.data.chunks(4096).all(color::is_opaque)
    }

    /// A copy, or an error where `clone` would abort the program.
    pub(crate) fn try_clone(&self) -> Result<Pixels, Error> {
        let mut data = reserved(self.data.len())?;
        data.extend_from_slice(&self.data);
        Ok(Pixels { data, ..*self })
    }

    /// Whether `data` has the length that the size asks for.
    pub(crate) fn is_valid(&self) -> bool {
        let (pixels, rest) = self.data.as_chunks::<4>();
        rest.is_empty()
            && !pixels.is_empty()
            && u64::from(self.width) * u64::from(self.height) == pixels.len() as u64
    }
}

/// Why a file could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Not one of the formats in [`Format`].
    UnknownFormat,
    /// A valid file that uses something this crate does not support, or a format that is turned off.
    Unsupported(&'static str),
    /// The file breaks the rules of its format.
    Corrupt(&'static str),
    /// The file ends too early.
    Truncated,
    /// More pixels than [`Options::max_pixels`].
    TooLarge,
    /// There is not enough memory for the pixels.
    OutOfMemory,
    /// [`Options::frame`] is not less than the number of frames.
    NoSuchFrame,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (text, detail) = match *self {
            Error::UnknownFormat => ("not a known image format", ""),
            Error::Unsupported(what) => ("not supported: ", what),
            Error::Corrupt(what) => ("damaged image file: ", what),
            Error::Truncated => ("the image file is incomplete", ""),
            Error::TooLarge => ("the image has too many pixels", ""),
            Error::OutOfMemory => ("not enough memory for the image", ""),
            Error::NoSuchFrame => ("the animation has no such frame", ""),
        };
        f.write_str(text)?;
        f.write_str(detail)
    }
}

impl std::error::Error for Error {}

/// Reads size, transparency and number of frames without decoding pixels.
///
/// `None` when the format is unknown or turned off, or its header is damaged.
pub fn probe(bytes: &[u8]) -> Option<Info> {
    match Format::detect(bytes)? {
        #[cfg(feature = "png")]
        Format::Png => png::probe(bytes),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::probe(bytes),
        #[cfg(feature = "webp")]
        Format::WebP => webp::probe(bytes),
        #[cfg(feature = "gif")]
        Format::Gif => gif::probe(bytes),
        #[cfg(feature = "svg")]
        Format::Svg => svg::probe(bytes),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

/// Decodes one picture, or one frame of an animation as it looks when shown.
///
/// Orientation and the common color profiles are applied. Every frame up to the wanted one has to be decoded, so use
/// [`Animation`] to play all of them.
pub fn decode(bytes: &[u8], options: Options) -> Result<Pixels, Error> {
    if anim::has_frames(bytes) {
        return Animation::new(bytes, options)?.nth_frame(options.frame);
    }
    if options.frame != 0 {
        return Err(Error::NoSuchFrame);
    }
    decode_still(bytes, &options)
}

/// The names of what would be seen in an SVG and isn't drawn: `text`, `image`, `foreignObject`, and `use` of something that isn't in the file.
/// Each is there once. Filters, patterns and markers are left out too, but not named.
#[cfg(feature = "svg")]
pub fn left_out(svg: &[u8]) -> Result<Vec<&'static str>, Error> {
    svg::left_out(svg)
}

/// Decodes a file that has one picture.
fn decode_still(bytes: &[u8], options: &Options) -> Result<Pixels, Error> {
    match Format::detect(bytes).ok_or(Error::UnknownFormat)? {
        #[cfg(feature = "png")]
        Format::Png => png::decode(bytes, options),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::decode(bytes, options),
        #[cfg(feature = "webp")]
        Format::WebP => webp::decode(bytes, options),
        #[cfg(feature = "svg")]
        Format::Svg => svg::decode(bytes, options),
        #[allow(unreachable_patterns)]
        _ => Err(Error::Unsupported("this format is turned off")),
    }
}

/// Checks a size from a file header against the limit.
pub(crate) fn check_size(width: u32, height: u32, options: &Options) -> Result<(), Error> {
    if width == 0 || height == 0 {
        return Err(Error::Corrupt("the size is zero"));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > options.max_pixels || pixels > MOST_PIXELS {
        return Err(Error::TooLarge);
    }
    // Buffers for single rows take up to 104 bytes for each column. That is nothing, unless the picture is nearly all width.
    if width > 1 << 16 && u64::from(width) * 104 > options.max_pixels.saturating_mul(16) {
        return Err(Error::TooLarge);
    }
    Ok(())
}

/// Keeps every later size computation, at most 16 bytes per pixel, inside `usize` on 32-bit targets, where it is 2^26.
pub(crate) const MOST_PIXELS: u64 = (isize::MAX as u64 + 1) / 32;

/// A zeroed buffer, or an error where `vec!` would abort the program.
pub(crate) fn zeroed<T: Clone + Default>(len: usize) -> Result<Vec<T>, Error> {
    filled(len, T::default())
}

/// A buffer with `len` copies of a value, or an error where `vec!` would abort the program.
pub(crate) fn filled<T: Clone>(len: usize, value: T) -> Result<Vec<T>, Error> {
    let mut v = reserved(len)?;
    v.resize(len, value);
    Ok(v)
}

/// An empty buffer with room for `len` items, or an error where `Vec::with_capacity` would abort the program.
pub(crate) fn reserved<T>(len: usize) -> Result<Vec<T>, Error> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| Error::OutOfMemory)?;
    Ok(v)
}

/// Big-endian number at `at`, if it is inside.
#[cfg(any(feature = "png", feature = "jpeg"))]
pub(crate) fn be32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?))
}

/// Big-endian number at `at`, if it is inside.
pub(crate) fn be16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
}
