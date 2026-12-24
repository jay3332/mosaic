//! The orientation that cameras record.

use crate::{Error, Pixels, be16, reserved};

/// How a stored picture is turned before it is shown. The numbers are those of the EXIF tag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Orientation {
    /// Shown as stored.
    #[default]
    Normal = 1,
    /// Mirrored left to right.
    FlipX = 2,
    /// Turned upside down.
    Rotate180 = 3,
    /// Mirrored top to bottom.
    FlipY = 4,
    /// Rows become columns.
    Transpose = 5,
    /// Turned a quarter to the right.
    Rotate90 = 6,
    /// Rows become columns, from the bottom right corner.
    Transverse = 7,
    /// Turned a quarter to the left.
    Rotate270 = 8,
}

impl Orientation {
    /// Whether width and height change places.
    pub fn swaps_axes(self) -> bool {
        self as u8 >= 5
    }

    /// The size as shown of a picture stored with this size, and the other way around.
    pub(crate) fn turn(self, (width, height): (u32, u32)) -> (u32, u32) {
        if self.swaps_axes() {
            (height, width)
        } else {
            (width, height)
        }
    }
}

/// Finds the orientation in EXIF data, with or without the `Exif` prefix that JPEG has.
pub(crate) fn orientation(data: &[u8]) -> Orientation {
    find(data.strip_prefix(b"Exif\0\0").unwrap_or(data)).unwrap_or_default()
}

fn find(tiff: &[u8]) -> Option<Orientation> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16_at = |at: usize| be16(tiff, at).map(|v| if little { v.swap_bytes() } else { v });
    let u32_at = |at: usize| {
        let (a, b) = (
            u32::from(u16_at(at)?),
            u32::from(u16_at(at.checked_add(2)?)?),
        );
        Some(if little { b << 16 | a } else { a << 16 | b })
    };
    let ifd = u32_at(4)? as usize;
    for i in 0..usize::from(u16_at(ifd)?) {
        let entry = ifd.checked_add(2 + i * 12)?;
        if u16_at(entry)? == 0x0112 {
            return Some(match u16_at(entry.checked_add(8)?)? {
                2 => Orientation::FlipX,
                3 => Orientation::Rotate180,
                4 => Orientation::FlipY,
                5 => Orientation::Transpose,
                6 => Orientation::Rotate90,
                7 => Orientation::Transverse,
                8 => Orientation::Rotate270,
                _ => Orientation::Normal,
            });
        }
    }
    None
}

/// Turns a stored picture the way it is shown.
pub(crate) fn orient(pixels: Pixels, orientation: Orientation) -> Result<Pixels, Error> {
    let (w, h) = (pixels.width as isize, pixels.height as isize);
    // The place in the stored picture of the first shown pixel, and how it moves per shown column and row.
    let (first, dx, dy) = match orientation {
        Orientation::Normal => return Ok(pixels),
        Orientation::FlipX => (w - 1, -1, w),
        Orientation::Rotate180 => (h * w - 1, -1, -w),
        Orientation::FlipY => ((h - 1) * w, 1, -w),
        Orientation::Transpose => (0, w, 1),
        Orientation::Rotate90 => ((h - 1) * w, -w, 1),
        Orientation::Transverse => (h * w - 1, -w, -1),
        Orientation::Rotate270 => (w - 1, w, -1),
    };
    let (width, height) = orientation.turn((pixels.width, pixels.height));
    let mut data: Vec<u8> = reserved(pixels.data.len())?;
    data.resize(pixels.data.len(), 0);
    let source = pixels.data.as_chunks::<4>().0;
    // In small tiles, because walking down the columns of a large picture misses the cache for every pixel.
    const TILE: usize = 32;
    let stride = width as usize;
    for (band_index, band) in data
        .as_chunks_mut::<4>()
        .0
        .chunks_mut(stride * TILE)
        .enumerate()
    {
        for left in (0..stride).step_by(TILE) {
            for (j, row) in band.chunks_exact_mut(stride).enumerate() {
                let y = (band_index * TILE + j) as isize;
                let tile = &mut row[left..stride.min(left + TILE)];
                for (i, p) in tile.iter_mut().enumerate() {
                    *p = source[(first + (left + i) as isize * dx + y * dy) as usize];
                }
            }
        }
    }
    Ok(Pixels {
        width,
        height,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exif(little: bool, value: u16) -> Vec<u8> {
        let mut v = Vec::new();
        let n16 = |x: u16| {
            if little {
                x.to_le_bytes()
            } else {
                x.to_be_bytes()
            }
        };
        let n32 = |x: u32| {
            if little {
                x.to_le_bytes()
            } else {
                x.to_be_bytes()
            }
        };
        v.extend(if little { b"II" } else { b"MM" });
        v.extend(n16(42));
        v.extend(n32(8));
        v.extend(n16(2));
        for (tag, value) in [(0x0100, 7), (0x0112, value)] {
            v.extend(n16(tag));
            v.extend(n16(3));
            v.extend(n32(1));
            v.extend(n16(value));
            v.extend([0, 0]);
        }
        v.extend(n32(0));
        v
    }

    #[test]
    fn reads_both_byte_orders() {
        for little in [true, false] {
            for value in 1..=8 {
                let data = exif(little, value);
                assert_eq!(orientation(&data) as u16, value);
                let mut prefixed = b"Exif\0\0".to_vec();
                prefixed.extend(&data);
                assert_eq!(orientation(&prefixed) as u16, value);
                for cut in 0..data.len() {
                    orientation(&data[..cut]);
                }
            }
            assert_eq!(orientation(&exif(little, 9)), Orientation::Normal);
        }
        let mut far = exif(false, 6);
        far[4..8].fill(0xff);
        assert_eq!(orientation(&far), Orientation::Normal);
    }

    #[test]
    fn turns_pictures() {
        // a b c
        // d e f
        let stored = Pixels {
            width: 3,
            height: 2,
            data: b"abcdef".iter().flat_map(|&c| [c; 4]).collect(),
        };
        let shown = |o| {
            let p = orient(stored.clone(), o).unwrap();
            let rows: Vec<String> = p
                .data
                .chunks(p.width as usize * 4)
                .map(|r| r.chunks(4).map(|p| p[0] as char).collect())
                .collect();
            rows.join("/")
        };
        assert_eq!(shown(Orientation::Normal), "abc/def");
        assert_eq!(shown(Orientation::FlipX), "cba/fed");
        assert_eq!(shown(Orientation::Rotate180), "fed/cba");
        assert_eq!(shown(Orientation::FlipY), "def/abc");
        assert_eq!(shown(Orientation::Transpose), "ad/be/cf");
        assert_eq!(shown(Orientation::Rotate90), "da/eb/fc");
        assert_eq!(shown(Orientation::Transverse), "fc/eb/da");
        assert_eq!(shown(Orientation::Rotate270), "cf/be/ad");
    }

    #[test]
    fn turns_pictures_larger_than_a_tile() {
        let (w, h) = (70u32, 45u32);
        let data = (0..w * h).flat_map(|i| i.to_le_bytes()).collect();
        let stored = Pixels {
            width: w,
            height: h,
            data,
        };
        let turned = orient(stored.clone(), Orientation::Rotate90).unwrap();
        assert_eq!((turned.width, turned.height), (h, w));
        for y in 0..w {
            for x in 0..h {
                let at = ((y * h + x) * 4) as usize;
                let got = u32::from_le_bytes(turned.data[at..at + 4].try_into().unwrap());
                assert_eq!(got, (h - 1 - x) * w + y);
            }
        }
        assert_eq!(orient(turned, Orientation::Rotate270).unwrap(), stored);
    }
}
