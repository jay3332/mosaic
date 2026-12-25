//! Putting the frames of an animation on top of each other.

use std::borrow::Cow;
use std::ops::Range;

use crate::color::{is_opaque, mul255};
use crate::exif::{Orientation, orient};
use crate::{Error, Format, Options, Pixels, check_size};

/// One frame of an [`Animation`], as it looks when shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The whole picture, not only what changed.
    pub pixels: Pixels,
    /// How long it is shown, in milliseconds. As in browsers, 100 when the file says 10 or less. 0 for a file that isn't
    /// made of frames, which a GIF always is.
    pub duration_ms: u32,
}

/// Decodes the frames of a file one after the other.
///
/// Also works for still pictures, which have one frame. After an error there are no more frames.
///
/// The file is borrowed or owned, so that an `Animation<'static>` can be kept: `Animation::new(vec, options)`.
pub struct Animation<'a> {
    bytes: Cow<'a, [u8]>,
    options: Options,
    source: Source,
    playback: Playback,
    canvas: Pixels,
    /// What happens to the last frame before the next one is drawn.
    disposal: Dispose,
    /// Where the last frame is.
    last: Area,
    /// What was there before it, if that comes back.
    saved: Vec<u8>,
    /// The canvas at the wanted size, if that is another, and the rows of the canvas that have changed since.
    small: Pixels,
    changed: Range<usize>,
    failed: bool,
}

/// What a file says about its animation.
#[derive(Clone, Copy)]
pub(crate) struct Playback {
    /// Size of the canvas, before turning it.
    pub size: (u32, u32),
    /// How often the animation is shown, and 0 for endlessly.
    pub plays: u32,
    pub frames: u32,
    pub orientation: Orientation,
}

/// The part of the picture that a frame changes.
pub(crate) struct Patch {
    pub x: u32,
    pub y: u32,
    /// Premultiplied, like the result. Parts outside the canvas are ignored.
    pub pixels: Pixels,
    pub duration_ms: u32,
    pub dispose: Dispose,
    pub blend: Blend,
}

/// What happens with the area of a frame before the next one.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Dispose {
    Keep,
    /// It becomes transparent.
    Clear,
    /// It looks as before the frame again.
    Restore,
}

/// How a frame is put on the canvas.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Blend {
    Replace,
    Over,
}

/// A rectangle inside the canvas, in pixels.
#[derive(Clone, Copy, Default)]
struct Area {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

enum Source {
    /// A still picture, and whether it has been shown.
    Still(bool),
    #[cfg(feature = "png")]
    Png(crate::png::Frames),
    #[cfg(feature = "gif")]
    Gif(crate::gif::Frames),
    #[cfg(feature = "webp")]
    WebP(crate::webp::Frames),
}

/// Whether the file has to be decoded with [`Animation`], because its frames are parts of a picture.
pub(crate) fn has_frames(bytes: &[u8]) -> bool {
    match Format::detect(bytes) {
        #[cfg(feature = "png")]
        Some(Format::Png) => crate::png::is_animated(bytes),
        #[cfg(feature = "gif")]
        Some(Format::Gif) => true,
        #[cfg(feature = "webp")]
        Some(Format::WebP) => crate::webp::is_animated(bytes),
        _ => false,
    }
}

impl<'a> Animation<'a> {
    /// Reads the header. The options apply to every frame, except [`Options::frame`], which is ignored.
    pub fn new(bytes: impl Into<Cow<'a, [u8]>>, options: Options) -> Result<Animation<'a>, Error> {
        Self::open(
            bytes.into(),
            Options {
                frame: 0,
                ..options
            },
        )
    }

    fn open(bytes: Cow<'a, [u8]>, options: Options) -> Result<Animation<'a>, Error> {
        let still = Playback {
            size: (0, 0),
            plays: 1,
            frames: 1,
            orientation: Orientation::Normal,
        };
        let (source, playback) = match Format::detect(&bytes).ok_or(Error::UnknownFormat)? {
            _ if !has_frames(&bytes) => (Source::Still(false), still),
            #[cfg(feature = "png")]
            Format::Png => {
                let (frames, playback) = crate::png::Frames::new(&bytes)?;
                (Source::Png(frames), playback)
            }
            #[cfg(feature = "gif")]
            Format::Gif => {
                let (frames, playback) = crate::gif::Frames::new(&bytes)?;
                (Source::Gif(frames), playback)
            }
            #[cfg(feature = "webp")]
            Format::WebP => {
                let (frames, playback) = crate::webp::Frames::new(&bytes)?;
                (Source::WebP(frames), playback)
            }
            _ => (Source::Still(false), still),
        };
        let mut canvas = Pixels::default();
        if !matches!(source, Source::Still(_)) {
            let (width, height) = playback.size;
            check_size(width, height, &options)?;
            canvas = Pixels {
                width,
                height,
                data: crate::zeroed(width as usize * height as usize * 4)?,
            };
        }
        Ok(Animation {
            bytes,
            options,
            source,
            playback,
            canvas,
            disposal: Dispose::Keep,
            last: Area::default(),
            saved: Vec::new(),
            small: Pixels::default(),
            changed: 0..0,
            failed: false,
        })
    }

    /// The number of frames, which is at least 1.
    pub fn frames(&self) -> u32 {
        self.playback.frames
    }

    /// How often the whole animation is to be shown, or `None` for endlessly.
    pub fn plays(&self) -> Option<u32> {
        (self.playback.plays > 0).then_some(self.playback.plays)
    }

    /// Starts again with the first frame.
    pub fn rewind(&mut self) {
        match &mut self.source {
            Source::Still(shown) => *shown = false,
            #[cfg(feature = "png")]
            Source::Png(frames) => frames.rewind(),
            #[cfg(feature = "gif")]
            Source::Gif(frames) => frames.rewind(),
            #[cfg(feature = "webp")]
            Source::WebP(frames) => frames.rewind(),
        }
        self.canvas.data.fill(0);
        self.changed = 0..self.canvas.height as usize;
        self.disposal = Dispose::Keep;
        self.failed = false;
    }

    /// The frame with this number, without making pictures of those before it.
    pub(crate) fn nth_frame(&mut self, frame: u32) -> Result<Pixels, Error> {
        for _ in 0..=frame {
            self.advance()?.ok_or(Error::NoSuchFrame)?;
        }
        self.shown(true)
    }

    /// Draws the next frame on the canvas and returns how long it is shown.
    fn advance(&mut self) -> Result<Option<u32>, Error> {
        let patch = match &mut self.source {
            Source::Still(shown) => {
                if std::mem::replace(shown, true) {
                    return Ok(None);
                }
                self.canvas = crate::decode_still(&self.bytes, &self.options)?;
                return Ok(Some(0));
            }
            #[cfg(feature = "png")]
            Source::Png(frames) => frames.next(&self.bytes)?,
            #[cfg(feature = "gif")]
            Source::Gif(frames) => frames.next(&self.bytes, &self.options)?,
            #[cfg(feature = "webp")]
            Source::WebP(frames) => frames.next(&self.bytes)?,
        };
        let Some(patch) = patch else { return Ok(None) };
        self.dispose();
        self.draw(&patch)?;
        Ok(Some(if patch.duration_ms <= 10 {
            100
        } else {
            patch.duration_ms
        }))
    }

    /// Removes the last frame as it asked for.
    fn dispose(&mut self) {
        if self.disposal != Dispose::Keep {
            self.touch(self.last);
        }
        let Area { width, .. } = self.last;
        let rows = canvas_rows(&mut self.canvas, self.last);
        match self.disposal {
            Dispose::Keep => {}
            Dispose::Clear => rows.for_each(|row| row.fill(0)),
            Dispose::Restore => {
                for (row, saved) in rows.zip(self.saved.chunks_exact((width * 4).max(1))) {
                    row.copy_from_slice(saved);
                }
            }
        }
    }

    fn touch(&mut self, area: Area) {
        let rows = area.y..area.y + area.height;
        if rows.is_empty() || area.width == 0 {
            return;
        }
        self.changed = if self.changed.is_empty() {
            rows
        } else {
            self.changed.start.min(rows.start)..self.changed.end.max(rows.end)
        };
    }

    fn draw(&mut self, patch: &Patch) -> Result<(), Error> {
        let clip = |start: u32, len: u32, all: u32| {
            (
                start.min(all) as usize,
                len.min(all - start.min(all)) as usize,
            )
        };
        let (x, width) = clip(patch.x, patch.pixels.width, self.canvas.width);
        let (y, height) = clip(patch.y, patch.pixels.height, self.canvas.height);
        let area = Area {
            x,
            y,
            width,
            height,
        };
        if patch.dispose == Dispose::Restore {
            self.saved.clear();
            self.saved
                .try_reserve(width * height * 4)
                .map_err(|_| Error::OutOfMemory)?;
            for row in canvas_rows(&mut self.canvas, area) {
                self.saved.extend_from_slice(row);
            }
        }
        let new_rows = patch
            .pixels
            .data
            .chunks_exact((patch.pixels.width as usize * 4).max(1));
        for (row, new) in canvas_rows(&mut self.canvas, area).zip(new_rows) {
            let new = &new[..row.len()];
            match patch.blend {
                _ if is_opaque(new) => row.copy_from_slice(new),
                Blend::Replace => row.copy_from_slice(new),
                Blend::Over => {
                    for (p, new) in row
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(new.as_chunks::<4>().0)
                    {
                        let through = 255 - new[3];
                        *p = std::array::from_fn(|i| new[i] + mul255(p[i], through));
                    }
                }
            }
        }
        self.touch(area);
        self.last = area;
        self.disposal = patch.dispose;
        Ok(())
    }

    /// The canvas at the wanted size. After the last call, there is no canvas.
    fn shown(&mut self, is_last: bool) -> Result<Pixels, Error> {
        if let Source::Still(_) = self.source {
            // Showing it again decodes it again.
            return Ok(std::mem::take(&mut self.canvas));
        }
        let Pixels { width, height, .. } = self.canvas;
        let orientation = self.playback.orientation;
        let (w, h) = crate::sink::stored_target(width, height, &self.options, orientation);
        let changed = std::mem::take(&mut self.changed);
        let picture = if (w, h) == (width, height) {
            &mut self.canvas
        } else {
            if self.small.data.is_empty() {
                self.small = crate::resample(&self.canvas, w, h)?;
            } else {
                // Most frames of a recording change little.
                crate::scale::update(&mut self.small, &self.canvas, changed)?;
            }
            &mut self.small
        };
        let picture = if is_last {
            std::mem::take(picture)
        } else {
            picture.try_clone()?
        };
        orient(picture, orientation)
    }
}

impl Iterator for Animation<'_> {
    type Item = Result<Frame, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let frame = self.advance().and_then(|duration| {
            let Some(duration_ms) = duration else {
                return Ok(None);
            };
            Ok(Some(Frame {
                pixels: self.shown(false)?,
                duration_ms,
            }))
        });
        self.failed = frame.is_err();
        frame.transpose()
    }
}

/// The rows of the canvas inside an area.
fn canvas_rows(canvas: &mut Pixels, area: Area) -> impl Iterator<Item = &mut [u8]> {
    let stride = (canvas.width as usize * 4).max(1);
    let rows = canvas
        .data
        .chunks_exact_mut(stride)
        .skip(area.y)
        .take(area.height);
    rows.map(move |row| &mut row[area.x * 4..][..area.width * 4])
}
