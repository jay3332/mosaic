//! PNG, including animated PNG.

mod deflate;
mod encode;
mod inflate;
mod rows;

pub use encode::{encode_png, encode_png_straight};

use std::borrow::Cow;
use std::sync::Arc;

use crate::anim::{Blend, Dispose, Patch, Playback};
use crate::exif::{Orientation, orientation};
use crate::icc::Convert;
use crate::sink::{Meta, Sink};
use crate::{Error, Format, Info, Options, Pixels, be16, be32, check_size};
use inflate::Inflate;
use rows::{Expand, SPARE, unfilter};

/// The chunks of a file. The last one may be cut off, and checksums are not looked at: a damaged file shows what it has.
#[derive(Clone)]
struct Chunks<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Chunks<'a> {
    type Item = (&'a [u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let len = be32(self.rest, 0)? as usize;
        let name = self.rest.get(4..)?.first_chunk()?;
        let data = &self.rest[8..];
        let data = &data[..len.min(data.len())];
        self.rest = self.rest.get(len.checked_add(12)?..).unwrap_or(&[]);
        Some((name, data))
    }
}

/// What comes before the pixels.
struct Header<'a> {
    width: u32,
    height: u32,
    depth: u8,
    color: u8,
    interlaced: bool,
    palette: &'a [u8],
    transparency: Option<&'a [u8]>,
    profile: Option<&'a [u8]>,
    /// The code points of a `cICP` chunk.
    code_points: Option<&'a [u8]>,
    orientation: Orientation,
    animated: bool,
    /// From the first chunk that has to do with pixels: `fcTL` or `IDAT`.
    body: Chunks<'a>,
}

impl<'a> Header<'a> {
    fn read(bytes: &'a [u8]) -> Result<Header<'a>, Error> {
        let mut chunks = Chunks {
            rest: bytes.get(8..).ok_or(Error::Truncated)?,
        };
        let (name, ihdr) = chunks.next().ok_or(Error::Truncated)?;
        if name != b"IHDR" {
            return Err(Error::Corrupt("the header is missing"));
        }
        let ihdr: &[u8; 13] = ihdr.first_chunk().ok_or(Error::Truncated)?;
        let mut header = Header {
            width: be32(ihdr, 0).unwrap_or(0),
            height: be32(ihdr, 4).unwrap_or(0),
            depth: ihdr[8],
            color: ihdr[9],
            interlaced: ihdr[12] != 0,
            palette: &[],
            transparency: None,
            profile: None,
            code_points: None,
            orientation: Orientation::Normal,
            animated: false,
            body: chunks.clone(),
        };
        let depths: &[u8] = match header.color {
            0 => &[1, 2, 4, 8, 16],
            3 => &[1, 2, 4, 8],
            2 | 4 | 6 => &[8, 16],
            _ => &[],
        };
        if !depths.contains(&header.depth) || ihdr[10] != 0 || ihdr[11] != 0 || ihdr[12] > 1 {
            return Err(Error::Corrupt("the header has an unknown kind of pixels"));
        }
        let mut body = None;
        loop {
            let here = chunks.clone();
            let (name, data) = chunks.next().ok_or(Error::Truncated)?;
            if matches!(name, b"IDAT" | b"fcTL") {
                body.get_or_insert(here);
            }
            match name {
                b"PLTE" => header.palette = data,
                b"tRNS" => header.transparency = Some(data),
                b"iCCP" => header.profile = Some(data),
                b"cICP" => header.code_points = Some(data),
                // Behind the pixels it doesn't count, as in browsers, which show them while they arrive.
                b"eXIf" => header.orientation = orientation(data),
                b"acTL" => header.animated = true,
                b"IDAT" => break,
                b"IEND" => return Err(Error::Corrupt("there are no pixels")),
                _ => {}
            }
        }
        header.body = body.unwrap_or(chunks);
        Ok(header)
    }

    fn has_alpha(&self) -> bool {
        self.color & 4 != 0 || self.transparency.is_some()
    }

    fn meta(&self, orientation: Orientation) -> Meta {
        let convert = match self.code_points {
            // Primaries of Display P3, the curve of sRGB, no matrix, full range.
            Some([12, 13, 0, 1]) if self.color & 2 != 0 => Some(Arc::new(Convert::display_p3())),
            Some(_) => None,
            None => self.profile.and_then(|data| {
                // A name, a zero byte, the compression method.
                let name = data.iter().position(|&b| b == 0)?;
                let profile = Inflate::new(data.get(name + 2..)?)
                    .ok()?
                    .read_all(1 << 20)
                    .ok()?;
                // Gray pixels with a profile for red, green and blue are not something the format allows.
                let is_gray = self.color & 2 == 0;
                if is_gray && profile.get(16..20) == Some(b"RGB ") {
                    return None;
                }
                Convert::from_profile(&profile, is_gray).map(Arc::new)
            }),
        };
        Meta {
            orientation,
            convert,
            opaque: !self.has_alpha(),
        }
    }
}

pub(crate) fn is_animated(bytes: &[u8]) -> bool {
    Header::read(bytes).is_ok_and(|h| h.animated && count_frames(&h) > 0)
}

fn count_frames(header: &Header<'_>) -> u32 {
    header
        .body
        .clone()
        .filter(|(name, data)| *name == b"fcTL" && data.len() == 26)
        .count() as u32
}

pub(crate) fn probe(bytes: &[u8]) -> Option<Info> {
    let header = Header::read(bytes).ok()?;
    let (width, height) = header.orientation.turn((header.width, header.height));
    let frames = if header.animated {
        count_frames(&header).max(1)
    } else {
        1
    };
    Some(Info {
        format: Format::Png,
        width,
        height,
        // Frames may leave parts of the canvas empty.
        has_alpha: header.has_alpha() || header.animated && count_frames(&header) > 0,
        frames,
        orientation: header.orientation,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &Options) -> Result<Pixels, Error> {
    let header = Header::read(bytes)?;
    check_size(header.width, header.height, options)?;
    let data = join(
        header
            .body
            .clone()
            .filter(|(name, _)| *name == b"IDAT")
            .map(|(_, data)| data),
    )?;
    let meta = header.meta(header.orientation);
    decode_pixels(
        &Expand::new(&header),
        (header.width, header.height),
        &data,
        options,
        meta,
    )
}

/// Puts the parts of a compressed stream together, without copying when there is one.
fn join<'a>(mut parts: impl Iterator<Item = &'a [u8]> + Clone) -> Result<Cow<'a, [u8]>, Error> {
    let all = parts.clone();
    let first = parts.next().unwrap_or(&[]);
    if parts.next().is_none() {
        return Ok(Cow::Borrowed(first));
    }
    let mut joined = crate::reserved(all.clone().map(<[u8]>::len).sum())?;
    all.for_each(|part| joined.extend_from_slice(part));
    Ok(Cow::Owned(joined))
}

/// Decompresses the pixels of a picture or frame.
fn decode_pixels(
    expand: &Expand,
    (width, height): (u32, u32),
    data: &[u8],
    options: &Options,
    meta: Meta,
) -> Result<Pixels, Error> {
    let bits = expand.bits_per_pixel();
    // Two bits of a compressed stream give at most 258 bytes. So a tiny file cannot ask for a huge picture.
    if u64::from(width) * u64::from(height) * u64::from(bits) / 8 > data.len() as u64 * (4 * 258) {
        return Err(Error::Truncated);
    }
    let mut sink = Sink::new(width, height, options, meta)?;
    let mut inflate = Inflate::new(data)?;
    let row_bytes = |width: u32| (u64::from(width) * u64::from(bits)).div_ceil(8) as usize;
    // One byte for the filter in front.
    let mut stored: Vec<u8> = crate::zeroed(1 + row_bytes(width) + SPARE)?;
    let mut row: Vec<u8> = crate::zeroed(row_bytes(width) + SPARE)?;
    let mut above: Vec<u8> = crate::zeroed(row_bytes(width) + SPARE)?;
    let bytes_per_pixel = (bits as usize).div_ceil(8);

    if !expand.interlaced {
        let mut pixels: Vec<u8> = crate::zeroed(width as usize * 4)?;
        for _ in 0..height {
            inflate.read(&mut stored[..1 + row_bytes(width)])?;
            unfilter(&stored, &above, &mut row, bytes_per_pixel)?;
            expand.row(&row, &mut pixels);
            sink.row(&mut pixels);
            std::mem::swap(&mut row, &mut above);
        }
        return sink.finish();
    }

    let stride = width as usize;
    let mut picture: Vec<[u8; 4]> = crate::zeroed(stride * height as usize)?;
    let mut pixels: Vec<u8> = crate::zeroed(stride * 4)?;
    // First column and row of each pass, and the distances between its columns and rows.
    const PASSES: [(u32, u32, u32, u32); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    for (x, y, dx, dy) in PASSES {
        let columns = width.saturating_sub(x).div_ceil(dx);
        if columns == 0 {
            continue;
        }
        let len = row_bytes(columns);
        above.fill(0);
        for y in (y..height).step_by(dy as usize) {
            inflate.read(&mut stored[..1 + len])?;
            let end = len + SPARE;
            unfilter(
                &stored[..1 + end],
                &above[..end],
                &mut row[..end],
                bytes_per_pixel,
            )?;
            let part = &mut pixels[..columns as usize * 4];
            expand.row(&row[..len], part);
            let places = picture[y as usize * stride..][..stride][x as usize..].iter_mut();
            for (place, p) in places.step_by(dx as usize).zip(part.as_chunks::<4>().0) {
                *place = *p;
            }
            std::mem::swap(&mut row, &mut above);
        }
    }
    for row in picture.chunks_exact_mut(stride) {
        sink.row(row.as_flattened_mut());
    }
    sink.finish()
}

/// Walks through the frames of an animation.
pub(crate) struct Frames {
    /// Where the first and the next frame start.
    start: usize,
    at: usize,
    size: (u32, u32),
    expand: Expand,
    meta: Meta,
}

impl Frames {
    pub fn new(bytes: &[u8]) -> Result<(Frames, Playback), Error> {
        let header = Header::read(bytes)?;
        let plays = Chunks {
            rest: bytes.get(8..).unwrap_or(&[]),
        }
        .find(|(name, _)| *name == b"acTL")
        .and_then(|(_, data)| be32(data, 4))
        .unwrap_or(0);
        let start = bytes.len() - header.body.rest.len();
        let size = (header.width, header.height);
        let meta = header.meta(Orientation::Normal);
        let frames = Frames {
            start,
            at: start,
            size,
            expand: Expand::new(&header),
            meta,
        };
        let playback = Playback {
            size,
            plays,
            frames: count_frames(&header),
            orientation: header.orientation,
        };
        Ok((frames, playback))
    }

    pub fn rewind(&mut self) {
        self.at = self.start;
    }

    /// Decodes the next frame, or returns `None` after the last.
    pub fn next(&mut self, bytes: &[u8]) -> Result<Option<Patch>, Error> {
        let mut chunks = Chunks {
            rest: bytes.get(self.at..).unwrap_or(&[]),
        };
        let Some((_, control)) = chunks.find(|(name, data)| *name == b"fcTL" && data.len() == 26)
        else {
            return Ok(None);
        };
        self.at = bytes.len() - chunks.rest.len();
        let field = |at| be32(control, at).unwrap_or(0);
        let (width, height, x, y) = (field(4), field(8), field(12), field(16));
        let fits =
            |start: u32, len: u32, all: u32| start.checked_add(len).is_some_and(|end| end <= all);
        if !fits(x, width, self.size.0)
            || !fits(y, height, self.size.1)
            || width == 0
            || height == 0
        {
            return Err(Error::Corrupt("a frame lies outside the picture"));
        }
        let numerator = u32::from(be16(control, 20).unwrap_or(0));
        let denominator = match be16(control, 22) {
            None | Some(0) => 100,
            Some(d) => u32::from(d),
        };
        let parts = chunks
            .take_while(|(name, _)| *name != b"fcTL")
            .filter_map(|(name, data)| match name {
                b"IDAT" => Some(data),
                b"fdAT" => data.get(4..),
                _ => None,
            });
        let data = join(parts)?;
        let pixels = decode_pixels(
            &self.expand,
            (width, height),
            &data,
            &Options::default(),
            self.meta.clone(),
        )?;
        Ok(Some(Patch {
            x,
            y,
            pixels,
            duration_ms: (numerator * 1000 + denominator / 2) / denominator,
            dispose: match control[24] {
                1 => Dispose::Clear,
                2 => Dispose::Restore,
                _ => Dispose::Keep,
            },
            blend: if control[25] == 1 {
                Blend::Over
            } else {
                Blend::Replace
            },
        }))
    }
}
