//! GIF, still and animated.

use crate::anim::{Blend, Dispose, Patch, Playback};
use crate::exif::Orientation;
use crate::{Error, Format, Info, Options, Pixels, check_size};

/// A file cut into its blocks.
#[derive(Clone)]
struct Blocks<'a> {
    bytes: &'a [u8],
    at: usize,
}

enum Block<'a> {
    /// Applies to the next picture.
    Control(Control),
    /// How often the animation is repeated after it was shown once, and 0 for endlessly.
    Loops(u16),
    Picture(Picture<'a>),
    Other,
}

#[derive(Clone, Copy, Default)]
struct Control {
    dispose: u8,
    /// In hundredths of a second.
    delay: u16,
    transparent: Option<u8>,
}

struct Picture<'a> {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    interlaced: bool,
    palette: Option<&'a [u8]>,
    code_size: u8,
    /// Parts of up to 255 bytes, each after its length.
    data: &'a [u8],
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// The bytes of a palette, when `flags` say that there is one.
fn palette_len(flags: u8) -> usize {
    if flags & 0x80 != 0 {
        6 << (flags & 7)
    } else {
        0
    }
}

impl<'a> Blocks<'a> {
    /// Takes `len` bytes, or as many as there are.
    fn take(&mut self, len: usize) -> &'a [u8] {
        let rest = self.bytes.get(self.at..).unwrap_or(&[]);
        let taken = &rest[..len.min(rest.len())];
        self.at += taken.len();
        taken
    }

    /// Takes the parts up to the empty one that ends them.
    fn take_parts(&mut self) -> &'a [u8] {
        let start = self.at;
        while let Some(&len) = self.bytes.get(self.at) {
            self.at += usize::from(len) + 1;
            if len == 0 {
                break;
            }
        }
        self.at = self.at.min(self.bytes.len());
        &self.bytes[start..self.at]
    }

    /// The next block, or `None` at the end of the file and where it is damaged.
    fn next(&mut self) -> Option<Block<'a>> {
        match self.take(1).first()? {
            0x21 => {
                let label = *self.take(1).first()?;
                let parts = self.take_parts();
                Some(match (label, parts) {
                    (0xf9, &[4, flags, d0, d1, transparent, ..]) => Block::Control(Control {
                        dispose: flags >> 2 & 7,
                        delay: u16::from_le_bytes([d0, d1]),
                        transparent: (flags & 1 != 0).then_some(transparent),
                    }),
                    (0xff, [11, rest @ ..])
                        if rest.starts_with(b"NETSCAPE2.0") || rest.starts_with(b"ANIMEXTS1.0") =>
                    {
                        match rest.get(11..) {
                            Some(&[3, 1, n0, n1, ..]) => Block::Loops(u16::from_le_bytes([n0, n1])),
                            _ => Block::Other,
                        }
                    }
                    _ => Block::Other,
                })
            }
            0x2c => {
                let place = self.take(9);
                let flags = *place.get(8)?;
                let palette = self.take(palette_len(flags));
                let code_size = *self.take(1).first()?;
                Some(Block::Picture(Picture {
                    x: le16(place, 0)?,
                    y: le16(place, 2)?,
                    width: le16(place, 4)?,
                    height: le16(place, 6)?,
                    interlaced: flags & 0x40 != 0,
                    palette: (flags & 0x80 != 0).then_some(palette),
                    code_size,
                    data: self.take_parts(),
                }))
            }
            _ => None,
        }
    }
}

/// What a walk through all blocks finds out.
struct Summary {
    size: (u32, u32),
    frames: u32,
    plays: u32,
    has_alpha: bool,
    /// Where the blocks start.
    start: usize,
    palette: Vec<u8>,
}

fn summarize(bytes: &[u8]) -> Result<Summary, Error> {
    let flags = *bytes.get(10).ok_or(Error::Truncated)?;
    let mut blocks = Blocks { bytes, at: 13 };
    let palette = blocks.take(palette_len(flags)).to_vec();
    let mut summary = Summary {
        size: (
            u32::from(le16(bytes, 6).unwrap_or(0)),
            u32::from(le16(bytes, 8).unwrap_or(0)),
        ),
        frames: 0,
        plays: 1,
        has_alpha: false,
        start: blocks.at,
        palette,
    };
    while let Some(block) = blocks.next() {
        match block {
            Block::Control(control) => {
                summary.has_alpha |= control.transparent.is_some() || control.dispose >= 2
            }
            Block::Loops(0) => summary.plays = 0,
            Block::Loops(n) => summary.plays = u32::from(n) + 1,
            Block::Picture(p) => {
                let (x, y) = (u32::from(p.x), u32::from(p.y));
                let (right, bottom) = (x + u32::from(p.width), y + u32::from(p.height));
                if summary.frames == 0 {
                    // Some files have a canvas that is empty or too small for the first picture. Browsers enlarge it.
                    summary.size = (summary.size.0.max(right), summary.size.1.max(bottom));
                    summary.has_alpha |= x > 0 || y > 0 || (right, bottom) != summary.size;
                }
                summary.frames += 1;
            }
            Block::Other => {}
        }
    }
    if summary.frames == 0 {
        Err(Error::Truncated)
    } else {
        Ok(summary)
    }
}

pub(crate) fn probe(bytes: &[u8]) -> Option<Info> {
    let Summary {
        size: (width, height),
        frames,
        has_alpha,
        ..
    } = summarize(bytes).ok()?;
    let orientation = Orientation::Normal;
    Some(Info {
        format: Format::Gif,
        width,
        height,
        has_alpha,
        frames,
        orientation,
    })
}

/// Walks through the frames.
pub(crate) struct Frames {
    size: (u32, u32),
    start: usize,
    at: usize,
    palette: Vec<u8>,
}

impl Frames {
    pub fn new(bytes: &[u8]) -> Result<(Frames, Playback), Error> {
        let Summary {
            size,
            frames,
            plays,
            start,
            palette,
            ..
        } = summarize(bytes)?;
        let playback = Playback {
            size,
            plays,
            frames,
            orientation: Orientation::Normal,
        };
        Ok((
            Frames {
                size,
                start,
                at: start,
                palette,
            },
            playback,
        ))
    }

    pub fn rewind(&mut self) {
        self.at = self.start;
    }

    /// Decodes the next frame, or returns `None` after the last.
    pub fn next(&mut self, bytes: &[u8], options: &Options) -> Result<Option<Patch>, Error> {
        let mut blocks = Blocks { bytes, at: self.at };
        let mut control = Control::default();
        let picture = loop {
            match blocks.next() {
                Some(Block::Control(c)) => control = c,
                Some(Block::Picture(picture)) => break picture,
                Some(_) => {}
                None => return Ok(None),
            }
        };
        self.at = blocks.at;
        Ok(Some(Patch {
            x: u32::from(picture.x),
            y: u32::from(picture.y),
            pixels: decode_picture(
                &picture,
                self.size,
                &self.palette,
                control.transparent,
                options,
            )?,
            duration_ms: u32::from(control.delay) * 10,
            dispose: match control.dispose {
                2 => Dispose::Clear,
                // 4 isn't in the specification, but in files, and browsers take it for this.
                3 | 4 => Dispose::Restore,
                _ => Dispose::Keep,
            },
            blend: Blend::Over,
        }))
    }
}

/// Decodes a picture. When its data ends early, the rows that are missing are left out.
fn decode_picture(
    picture: &Picture<'_>,
    canvas: (u32, u32),
    palette: &[u8],
    transparent: Option<u8>,
    options: &Options,
) -> Result<Pixels, Error> {
    let width = u32::from(picture.width);
    // What is outside of the canvas doesn't matter. In interlaced pictures, the rows are in another order.
    let visible_width = width.min(canvas.0.saturating_sub(picture.x.into()));
    let visible = u32::from(picture.height).min(canvas.1.saturating_sub(picture.y.into()));
    if visible_width == 0 || visible == 0 {
        return Ok(Pixels::default());
    }
    let height = if picture.interlaced {
        u32::from(picture.height)
    } else {
        visible
    };
    check_size(width, height, options)?;
    let mut data = crate::reserved(picture.data.len())?;
    let mut parts = picture.data;
    while let Some((&len, rest)) = parts.split_first() {
        let (part, rest) = rest.split_at(rest.len().min(usize::from(len)));
        data.extend_from_slice(part);
        parts = rest;
    }

    let count = width as usize * height as usize;
    let indices = decompress(&data, picture.code_size, count)?;
    // The time spent must not depend on what a small file merely claims, so a large part has to be there.
    let rows = if picture.interlaced {
        if indices.len() < count / 8 {
            return Err(Error::Truncated);
        }
        height as usize
    } else {
        indices.len().div_ceil(width as usize)
    };
    if indices.is_empty() {
        return Err(Error::Truncated);
    }

    let mut colors = [[0, 0, 0, 255]; 256];
    for (entry, color) in colors
        .iter_mut()
        .zip(picture.palette.unwrap_or(palette).as_chunks::<3>().0)
    {
        entry[..3].copy_from_slice(color);
    }
    if let Some(i) = transparent {
        colors[usize::from(i)] = [0; 4];
    }

    let shown_rows = rows.min(visible as usize);
    let shown = visible_width as usize;
    let mut pixels: Vec<[u8; 4]> = crate::zeroed(shown * shown_rows)?;
    let stored_rows = indices.chunks(width as usize);
    let mut draw = |y: usize, row: &[u8]| {
        let place = pixels.chunks_exact_mut(shown).nth(y).unwrap_or_default();
        for (p, &i) in place.iter_mut().zip(row) {
            *p = colors[usize::from(i)];
        }
    };
    if picture.interlaced {
        let order = [(0, 8), (4, 8), (2, 4), (1, 2)]
            .into_iter()
            .flat_map(|(first, step)| (first..rows).step_by(step));
        order.zip(stored_rows).for_each(|(y, row)| draw(y, row));
    } else {
        stored_rows.enumerate().for_each(|(y, row)| draw(y, row));
    }
    Ok(Pixels {
        width: visible_width,
        height: shown_rows as u32,
        data: pixels.into_flattened(),
    })
}

/// Decompresses LZW data to at most `limit` bytes. Stops where the data is damaged.
fn decompress(data: &[u8], code_size: u8, limit: usize) -> Result<Vec<u8>, Error> {
    if !(1..=8).contains(&code_size) {
        return Err(Error::Corrupt(
            "the compressed data has an unknown code size",
        ));
    }
    const CODES: usize = 4096;
    let clear = 1usize << code_size;
    let mut out: Vec<u8> = Vec::new();
    // Every code stands for something that was written before, except for single values, which stand for themselves.
    let mut strings = vec![(0u32, 0u32); CODES];
    let mut next = clear + 2;
    let mut width = u32::from(code_size) + 1;
    // Place and length of what the last code wrote.
    let mut last: Option<(usize, usize)> = None;

    let mut bytes = data.iter();
    let (mut buffer, mut count) = (0u32, 0);
    while out.len() < limit {
        while count < width {
            let Some(&byte) = bytes.next() else {
                return Ok(out);
            };
            buffer |= u32::from(byte) << count;
            count += 8;
        }
        let code = buffer as usize & ((1 << width) - 1);
        buffer >>= width;
        count -= width;

        if code == clear {
            next = clear + 2;
            width = u32::from(code_size) + 1;
            last = None;
            continue;
        }
        if code == clear + 1 {
            break;
        }
        // A new code: what the last one wrote, and the first value of what this one writes right behind it.
        if let Some((start, len)) = last.filter(|_| next < CODES) {
            strings[next] = (start as u32, len as u32 + 1);
            next += 1;
        }
        // Not only after a new code: with a code size of 1, the first ones have more bits already.
        if next == 1 << width && width < 12 {
            width += 1;
        }
        let start = out.len();
        out.try_reserve(CODES).map_err(|_| Error::OutOfMemory)?;
        if code < clear {
            out.push(code as u8);
        } else if code < next {
            let (from, len) = (strings[code].0 as usize, strings[code].1 as usize);
            // The newest code includes the first value that it writes itself.
            let ready = len.min(start - from);
            out.extend_from_within(from..from + ready);
            if ready < len {
                out.push(out[from]);
            }
        } else {
            break;
        }
        last = Some((start, out.len() - start));
    }
    out.truncate(limit);
    Ok(out)
}
