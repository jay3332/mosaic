//! Where decoders put their rows. Everything that is the same for all formats happens here: color conversion,
//! premultiplying, making the picture smaller, and turning it the way it is shown.

use std::sync::Arc;

use crate::color::premultiply;
use crate::exif::{Orientation, orient};
use crate::icc::Convert;
use crate::scale::Shrink;
use crate::{Error, Options, Pixels, reserved};

/// What a file says about its pixels besides their values.
#[derive(Clone, Default)]
pub(crate) struct Meta {
    pub orientation: Orientation,
    pub convert: Option<Arc<Convert>>,
    /// No row will have transparent pixels.
    pub opaque: bool,
}

/// Collects rows from top to bottom. At no time is there more than the result in memory.
pub(crate) struct Sink {
    meta: Meta,
    stage: Stage,
}

enum Stage {
    Store {
        width: u32,
        height: u32,
        data: Vec<u8>,
    },
    Shrink(Box<Shrink>),
}

impl Sink {
    /// For a decoder that delivers `width` × `height` pixels.
    pub fn new(width: u32, height: u32, options: &Options, meta: Meta) -> Result<Sink, Error> {
        let whole = |size: u32| u64::from(size) * 8;
        Self::partly(
            (width, height),
            (whole(width), whole(height)),
            options,
            meta,
        )
    }

    /// For one whose last column and row can be only partly inside the picture, which has the size `inside` in eighths.
    pub fn partly(
        (width, height): (u32, u32),
        inside: (u64, u64),
        options: &Options,
        meta: Meta,
    ) -> Result<Sink, Error> {
        let meta = if options.raw {
            Meta {
                orientation: Orientation::default(),
                convert: None,
                // Then nothing is multiplied with opacity.
                opaque: true,
            }
        } else {
            meta
        };
        let (w, h) = stored_target(width, height, options, meta.orientation);
        let stage = if (w, h) == (width, height) {
            let len = width as usize * height as usize * 4;
            Stage::Store {
                width,
                height,
                data: reserved(len)?,
            }
        } else {
            Stage::Shrink(Box::new(Shrink::new(width, inside, (w, h), 0..h)?))
        };
        Ok(Sink { meta, stage })
    }

    /// Takes the next row of straight RGBA pixels, and uses the buffer for its own work.
    pub fn row(&mut self, row: &mut [u8]) {
        if let Some(convert) = &self.meta.convert {
            convert.apply(row);
        }
        match &mut self.stage {
            Stage::Store { data, .. } => {
                if !self.meta.opaque {
                    premultiply(row);
                }
                data.extend_from_slice(row);
            }
            Stage::Shrink(shrink) => shrink.row(row),
        }
    }

    /// The finished picture. Fails when rows are missing.
    pub fn finish(self) -> Result<Pixels, Error> {
        let pixels = match self.stage {
            Stage::Store {
                width,
                height,
                data,
            } => Pixels {
                width,
                height,
                data,
            },
            Stage::Shrink(shrink) => shrink.finish(),
        };
        if !pixels.is_valid() {
            return Err(Error::Truncated);
        }
        orient(pixels, self.meta.orientation)
    }
}

/// The size of the result before it is turned.
pub(crate) fn stored_target(
    width: u32,
    height: u32,
    options: &Options,
    orientation: Orientation,
) -> (u32, u32) {
    let (w, h) = options
        .target
        .filter(|_| !options.raw)
        .map_or((width, height), |t| orientation.turn(t));
    (w.clamp(1, width), h.clamp(1, height))
}
