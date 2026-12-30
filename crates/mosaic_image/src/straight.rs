//! Pixels for programs that read and change them: the color of each doesn't depend on its alpha.

use crate::color::{is_opaque, unpremultiply};
use crate::{Error, Options, Pixels, decode, probe};

/// Decodes a file, and divides the color of each pixel by its alpha again. So `data` isn't premultiplied, unlike in other [`Pixels`].
///
/// With `max_side`, neither side is longer than this, and the picture keeps its form. A file with more than `max_pixels` is refused by what its head
/// says, whatever `max_side` is. This also counts for drawings.
pub fn decode_straight(
    bytes: &[u8],
    max_side: Option<u32>,
    max_pixels: u64,
) -> Result<Pixels, Error> {
    let info = probe(bytes);
    if info.is_some_and(|info| u64::from(info.width) * u64::from(info.height) > max_pixels) {
        return Err(Error::TooLarge);
    }
    let options = Options {
        max_pixels,
        target: max_side
            .zip(info)
            .map(|(side, info)| size_within(info.width, info.height, side)),
        ..Options::default()
    };
    let mut pixels = decode(bytes, options)?;
    for part in pixels.data.chunks_mut(4096) {
        if !is_opaque(part) {
            for pixel in part.as_chunks_mut::<4>().0 {
                *pixel = unpremultiply(*pixel);
            }
        }
    }
    Ok(pixels)
}

/// The size of a picture that is made smaller until both sides fit.
fn size_within(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let (within, longest) = (u64::from(max_side.max(1)), u64::from(width.max(height)));
    if longest <= within {
        return (width, height);
    }
    // Rounded to nearest.
    let side = |side: u32| ((u64::from(side) * within * 2 + longest) / (longest * 2)).max(1) as u32;
    (side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_within() {
        for (size, within, expected) in [
            ((4000, 3000), 2000, (2000, 1500)),
            ((3000, 4000), 2000, (1500, 2000)),
            ((100, 50), 100, (100, 50)),
            ((100, 50), 2000, (100, 50)),
            ((5, 3), 2, (2, 1)),
            ((10_000, 1), 10, (10, 1)),
            ((7, 7), 0, (1, 1)),
            (
                (u32::MAX, u32::MAX),
                u32::MAX - 1,
                (u32::MAX - 1, u32::MAX - 1),
            ),
        ] {
            assert_eq!(size_within(size.0, size.1, within), expected, "{size:?}");
        }
    }
}
