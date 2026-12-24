//! WebP: lossy (VP8), lossless (VP8L), and animations of both.

mod filter;
mod lossless;
mod lossy;
mod predict;
mod tables;
mod yuv;

use std::sync::Arc;

use crate::anim::{Blend, Dispose, Patch, Playback};
use crate::exif::Orientation;
use crate::icc::Convert;
use crate::sink::{Meta, Sink};
use crate::{Error, Format, Info, Options, Pixels, check_size};

/// The chunks of a file or of a frame. The last one may be cut off.
#[derive(Clone)]
struct Chunks<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Chunks<'a> {
    type Item = (&'a [u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let name = self.rest.first_chunk()?;
        let len = u32::from_le_bytes(*self.rest.get(4..)?.first_chunk()?) as usize;
        let data = &self.rest[8..];
        let data = &data[..len.min(data.len())];
        // Chunks start at even positions.
        self.rest = len
            .checked_add(8 + len % 2)
            .and_then(|end| self.rest.get(end..))
            .unwrap_or(&[]);
        Some((name, data))
    }
}

/// The file without what is behind the end that it says it has.
fn inside(bytes: &[u8]) -> &[u8] {
    let len = bytes.get(4..8).and_then(|b| b.first_chunk());
    match len.map(|len| u32::from_le_bytes(*len) as usize) {
        // Less than a picture needs means that a program didn't know better.
        Some(len @ 12..) => &bytes[..bytes.len().min(len.saturating_add(8))],
        _ => bytes,
    }
}

/// Three bytes, lowest first.
fn le24(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at + 3)?;
    Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
}

/// The compressed pixels of a picture or frame.
#[derive(Clone, Copy, Default)]
struct Picture<'a> {
    lossy: Option<&'a [u8]>,
    /// Transparency for the lossy ones.
    alpha: Option<&'a [u8]>,
    lossless: Option<&'a [u8]>,
    /// The file says that no pixel is transparent, so what is stored for that means nothing.
    is_opaque: bool,
}

impl<'a> Picture<'a> {
    fn find(chunks: Chunks<'a>) -> Picture<'a> {
        let mut picture = Picture::default();
        for (name, data) in chunks {
            match name {
                b"VP8 " => picture.lossy = picture.lossy.or(Some(data)),
                b"ALPH" => picture.alpha = picture.alpha.or(Some(data)),
                b"VP8L" => picture.lossless = picture.lossless.or(Some(data)),
                _ => continue,
            }
            if picture.lossy.is_some() || picture.lossless.is_some() {
                break;
            }
        }
        picture
    }

    /// Width, height, and whether there can be transparent pixels.
    fn info(&self) -> Result<(u32, u32, bool), Error> {
        if let Some(data) = self.lossy {
            let (width, height) = lossy::size(data)?;
            Ok((width, height, self.alpha.is_some() && !self.is_opaque))
        } else if let Some(data) = self.lossless {
            let (width, height, has_alpha) = lossless::size(data)?;
            Ok((width, height, has_alpha && !self.is_opaque))
        } else {
            Err(Error::Truncated)
        }
    }

    fn decode(&self, options: &Options, meta: Meta) -> Result<Pixels, Error> {
        let (width, height, has_alpha) = self.info()?;
        // Browsers believe a file that says it has no transparent pixels, whatever is stored.
        let opaque = !has_alpha;
        let mut sink = Sink::new(width, height, options, Meta { opaque, ..meta })?;
        if let Some(data) = self.lossy {
            let alpha = self
                .alpha
                .filter(|_| has_alpha)
                .map(|data| lossless::decode_alpha(data, width, height))
                .transpose()?;
            lossy::decode(data, alpha.as_deref(), &mut sink)?;
        } else if let Some(data) = self.lossless {
            lossless::decode(data, has_alpha || options.raw, &mut sink)?;
        }
        sink.finish()
    }
}

/// What the chunks around the pixels say.
struct File<'a> {
    width: u32,
    height: u32,
    has_alpha: bool,
    animated: bool,
    profile: Option<&'a [u8]>,
    chunks: Chunks<'a>,
}

impl<'a> File<'a> {
    fn read(bytes: &'a [u8]) -> Result<File<'a>, Error> {
        let bytes = inside(bytes);
        let chunks = Chunks {
            rest: bytes.get(12..).ok_or(Error::Truncated)?,
        };
        let Some((b"VP8X", header)) = chunks.clone().next() else {
            let (width, height, has_alpha) = Picture::find(chunks.clone()).info()?;
            return Ok(File {
                width,
                height,
                has_alpha,
                animated: false,
                profile: None,
                chunks,
            });
        };
        let flags = *header.first().ok_or(Error::Truncated)?;
        let mut file = File {
            width: le24(header, 4).ok_or(Error::Truncated)? + 1,
            height: le24(header, 7).ok_or(Error::Truncated)? + 1,
            has_alpha: flags & 0x10 != 0,
            animated: false,
            profile: None,
            chunks: chunks.clone(),
        };
        for (name, data) in chunks {
            match name {
                b"ANMF" => file.animated = flags & 2 != 0,
                // Browsers don't turn pictures in this format, so `EXIF` means nothing.
                b"ICCP" if flags & 0x20 != 0 => file.profile = Some(data),
                _ => {}
            }
        }
        Ok(file)
    }

    fn meta(&self) -> Meta {
        let convert = self
            .profile
            .and_then(|data| Convert::from_profile(data, false))
            .map(Arc::new);
        Meta {
            orientation: Orientation::Normal,
            convert,
            opaque: false,
        }
    }

    fn frames(&self) -> u32 {
        self.chunks
            .clone()
            .filter(|(name, data)| *name == b"ANMF" && data.len() >= 16)
            .count() as u32
    }
}

pub(crate) fn is_animated(bytes: &[u8]) -> bool {
    File::read(bytes).is_ok_and(|f| f.animated && f.frames() > 0)
}

pub(crate) fn probe(bytes: &[u8]) -> Option<Info> {
    let file = File::read(bytes).ok()?;
    let frames = if file.animated {
        file.frames().max(1)
    } else {
        1
    };
    Some(Info {
        format: Format::WebP,
        width: file.width,
        height: file.height,
        // Frames may leave parts of the canvas empty.
        has_alpha: file.has_alpha || file.animated,
        frames,
        orientation: Orientation::Normal,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &Options) -> Result<Pixels, Error> {
    let file = File::read(bytes)?;
    let mut picture = Picture::find(file.chunks.clone());
    let (width, height, _) = picture.info()?;
    if (width, height) != (file.width, file.height) {
        return Err(Error::Corrupt("the sizes of picture and canvas differ"));
    }
    check_size(width, height, options)?;
    picture.is_opaque = !file.has_alpha;
    picture.decode(options, file.meta())
}

/// Walks through the frames of an animation.
pub(crate) struct Frames {
    start: usize,
    at: usize,
    size: (u32, u32),
    meta: Meta,
}

impl Frames {
    pub fn new(bytes: &[u8]) -> Result<(Frames, Playback), Error> {
        let file = File::read(bytes)?;
        let size = (file.width, file.height);
        let plays = file.chunks.clone().find(|(name, _)| *name == b"ANIM");
        let plays =
            plays.and_then(|(_, data)| Some(u16::from_le_bytes(*data.get(4..)?.first_chunk()?)));
        let playback = Playback {
            size,
            plays: u32::from(plays.unwrap_or(0)),
            frames: file.frames(),
            orientation: Orientation::Normal,
        };
        let start = inside(bytes).len() - file.chunks.rest.len();
        Ok((
            Frames {
                start,
                at: start,
                size,
                meta: file.meta(),
            },
            playback,
        ))
    }

    pub fn rewind(&mut self) {
        self.at = self.start;
    }

    /// Decodes the next frame, or returns `None` after the last.
    pub fn next(&mut self, bytes: &[u8]) -> Result<Option<Patch>, Error> {
        let bytes = inside(bytes);
        let mut chunks = Chunks {
            rest: bytes.get(self.at..).unwrap_or(&[]),
        };
        let Some((_, data)) = chunks.find(|(name, data)| *name == b"ANMF" && data.len() >= 16)
        else {
            return Ok(None);
        };
        self.at = bytes.len() - chunks.rest.len();
        let field = |at| le24(data, at).unwrap_or(0);
        let (x, y, width, height) = (field(0) * 2, field(3) * 2, field(6) + 1, field(9) + 1);
        let picture = Picture::find(Chunks { rest: &data[16..] });
        let (w, h, _) = picture.info()?;
        if (w, h) != (width, height) || x + width > self.size.0 || y + height > self.size.1 {
            return Err(Error::Corrupt("a frame lies outside the picture"));
        }
        Ok(Some(Patch {
            x,
            y,
            pixels: picture.decode(&Options::default(), self.meta.clone())?,
            duration_ms: field(12),
            dispose: if data[15] & 1 != 0 {
                Dispose::Clear
            } else {
                Dispose::Keep
            },
            blend: if data[15] & 2 != 0 {
                Blend::Replace
            } else {
                Blend::Over
            },
        }))
    }
}
