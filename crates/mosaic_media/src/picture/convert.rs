//! From brightness and color, as videos and cameras have them, to red, green and blue.
//!
//! One function for all systems, so that a file has the same colors everywhere. It works with whole numbers, row by row, in loops from which compilers make
//! vectors.

/// One part of a picture: bytes in rows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane<'a> {
    pub bytes: &'a [u8],
    /// Bytes from one row to the next.
    pub row: usize,
    /// Bytes from one value to the next: 1, or 2 where two parts alternate.
    pub step: usize,
}

/// How colors were made from red, green and blue.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Colors {
    pub matrix: Matrix,
    /// Whether black is 0 and white 255, and not 16 and 235.
    pub is_full: bool,
}

/// By the numbers of the standards of the ITU.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Matrix {
    /// Small videos, and nearly all cameras.
    #[default]
    Bt601,
    /// Videos with more than 576 rows.
    Bt709,
    /// Those with more colors, which are shown without them. No camera of Android says that.
    #[cfg_attr(not(feature = "picture"), allow(dead_code))]
    Bt2020,
}

impl Colors {
    /// What a video has that doesn't say it: larger ones than those of old televisions have the newer standard.
    pub fn usual(height: usize) -> Self {
        let matrix = if height > 576 {
            Matrix::Bt709
        } else {
            Matrix::Bt601
        };
        Self {
            matrix,
            is_full: false,
        }
    }

    /// The parts of red and blue in the brightness.
    fn weights(self) -> (f64, f64) {
        match self.matrix {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// A picture whose colors have half as many rows and columns as its brightness. An odd size counts up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Planes<'a> {
    pub width: usize,
    pub height: usize,
    pub y: Plane<'a>,
    /// Toward blue.
    pub u: Plane<'a>,
    /// Toward red.
    pub v: Plane<'a>,
    pub colors: Colors,
}

/// Bits after the point.
const BITS: i32 = 13;

/// What a value of the brightness and of each color adds, times `1 << BITS`.
struct Factors {
    black: i16,
    y: i16,
    red_v: i32,
    green_u: i32,
    green_v: i32,
    blue_u: i32,
}

impl Factors {
    fn of(colors: Colors) -> Self {
        let (red, blue) = colors.weights();
        let green = 1.0 - red - blue;
        let (black, y, c) = if colors.is_full {
            (0, 1.0, 1.0)
        } else {
            (16, 255.0 / 219.0, 255.0 / 224.0)
        };
        let whole = |value: f64| (value * f64::from(1 << BITS)).round() as i32;
        Self {
            black,
            y: whole(y) as i16,
            red_v: whole(c * 2.0 * (1.0 - red)),
            green_u: whole(-c * 2.0 * (1.0 - blue) * blue / green),
            green_v: whole(-c * 2.0 * (1.0 - red) * red / green),
            blue_u: whole(c * 2.0 * (1.0 - blue)),
        }
    }
}

/// The colors of a row, already multiplied, one for two columns.
struct Row {
    red: Vec<i32>,
    green: Vec<i32>,
    blue: Vec<i32>,
}

impl Planes<'_> {
    /// Whether all that it claims to have is there, so that nothing below can go beyond an end.
    fn is_whole(&self) -> bool {
        let (columns, rows) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let has = |plane: &Plane<'_>, columns: usize, rows: usize| {
            let row = (columns - 1) * plane.step + 1;
            plane.row >= row && plane.bytes.len() >= (rows - 1) * plane.row + row
        };
        self.width > 0
            && self.height > 0
            && self.y.step == 1
            && has(&self.y, self.width, self.height)
            && has(&self.u, columns, rows)
            && has(&self.v, columns, rows)
    }

    /// Writes red, green, blue and 255 into each pixel, red in the lowest byte. `false` if the parts are smaller than they should be.
    pub fn write(&self, into: &mut Vec<u32>) -> bool {
        if !self.is_whole() {
            return false;
        }
        let (width, half) = (self.width, self.width.div_ceil(2));
        into.resize(width * self.height, 0);
        let f = Factors::of(self.colors);
        let mut colors = Row {
            red: vec![0; half],
            green: vec![0; half],
            blue: vec![0; half],
        };
        for (at, two) in into.chunks_mut(width * 2).enumerate() {
            let u = &self.u.bytes[at * self.u.row..];
            let v = &self.v.bytes[at * self.v.row..];
            // The step is a constant in each of the two, so that both get fast code.
            match (self.u.step, self.v.step) {
                (1, 1) => fill::<1>(&f, u, v, &mut colors),
                (2, 2) => fill::<2>(&f, u, v, &mut colors),
                _ => return false,
            }
            for (i, row) in two.chunks_mut(width).enumerate() {
                let y = &self.y.bytes[(at * 2 + i) * self.y.row..][..width];
                shade(&f, y, &colors, row);
            }
        }
        true
    }
}

fn fill<const STEP: usize>(f: &Factors, u: &[u8], v: &[u8], out: &mut Row) {
    let out = out.red.iter_mut().zip(&mut out.green).zip(&mut out.blue);
    for (i, ((red, green), blue)) in out.enumerate() {
        let (u, v) = (i32::from(u[i * STEP]) - 128, i32::from(v[i * STEP]) - 128);
        *red = v * f.red_v;
        *green = u * f.green_u + v * f.green_v;
        *blue = u * f.blue_u;
    }
}

fn shade(f: &Factors, y: &[u8], colors: &Row, out: &mut [u32]) {
    let one = |y: u8, red: i32, green: i32, blue: i32| {
        // Everything that fits into 16 bits is there: any processor can do that with many at once.
        let light = i32::from(i16::from(y) - f.black) * i32::from(f.y) + (1 << (BITS - 1));
        let byte = |value: i32| ((value >> BITS) as i16).clamp(0, 255) as u32;
        byte(light + red) | byte(light + green) << 8 | byte(light + blue) << 16 | 0xff00_0000
    };
    let colors = colors.red.iter().zip(&colors.green).zip(&colors.blue);
    let (pairs, last) = y.as_chunks::<2>();
    let (out_pairs, out_last) = out.as_chunks_mut::<2>();
    let mut rest = colors.clone().skip(pairs.len());
    for ((out, y), ((red, green), blue)) in out_pairs.iter_mut().zip(pairs).zip(colors) {
        *out = [
            one(y[0], *red, *green, *blue),
            one(y[1], *red, *green, *blue),
        ];
    }
    if let ([y], [out], Some(((red, green), blue))) = (last, out_last, rest.next()) {
        *out = one(*y, *red, *green, *blue);
    }
}

/// A picture that is turned to the right by so many quarters, and then, if `is_mirrored`, has left and right changed. Gives its new size.
pub(crate) fn turn(
    pixels: &mut Vec<u32>,
    (width, height): (usize, usize),
    quarters: u8,
    is_mirrored: bool,
    spare: &mut Vec<u32>,
) -> (usize, usize) {
    let quarters = quarters % 4;
    if quarters != 0 {
        spare.resize(pixels.len(), 0);
    }
    let size = match quarters {
        0 => (width, height),
        2 => {
            for (to, from) in spare.iter_mut().zip(pixels.iter().rev()) {
                *to = *from;
            }
            (width, height)
        }
        // In squares, so that both sides stay in the fast memory.
        _ => {
            const SIDE: usize = 32;
            for top in (0..height).step_by(SIDE) {
                for left in (0..width).step_by(SIDE) {
                    for y in top..height.min(top + SIDE) {
                        for x in left..width.min(left + SIDE) {
                            let to = if quarters == 1 {
                                x * height + (height - 1 - y)
                            } else {
                                (width - 1 - x) * height + y
                            };
                            spare[to] = pixels[y * width + x];
                        }
                    }
                }
            }
            (height, width)
        }
    };
    if quarters != 0 {
        std::mem::swap(pixels, spare);
    }
    if is_mirrored {
        pixels.chunks_mut(size.0).for_each(<[u32]>::reverse);
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(pixel: u32) -> [u8; 4] {
        pixel.to_le_bytes()
    }

    /// One color as a picture of this size, whose rows are longer than needed.
    fn one(size: (usize, usize), [y, u, v]: [u8; 3], step: usize, colors: Colors) -> Vec<u32> {
        let (width, height) = size;
        let (half, rows) = (width.div_ceil(2), height.div_ceil(2));
        let light = vec![y; (width + 3) * height];
        let mut both = vec![0; (half * step + 5) * rows + 1];
        let mut other = both.clone();
        let row = half * step + 5;
        for at in 0..rows {
            for x in 0..half {
                both[at * row + x * step] = u;
                if step == 2 {
                    both[at * row + x * step + 1] = v;
                } else {
                    other[at * row + x] = v;
                }
            }
        }
        let plane = |bytes, row, step| Plane { bytes, row, step };
        let planes = Planes {
            width,
            height,
            y: plane(&light, width + 3, 1),
            u: plane(&both, row, step),
            v: if step == 2 {
                plane(&both[1..], row, step)
            } else {
                plane(&other, row, step)
            },
            colors,
        };
        let mut out = Vec::new();
        assert!(planes.write(&mut out));
        assert_eq!(out.len(), width * height);
        out
    }

    #[test]
    fn colors_of_the_standards() {
        let of = |matrix, is_full| Colors { matrix, is_full };
        for (yuv, colors, wanted) in [
            ([16, 128, 128], of(Matrix::Bt601, false), [0, 0, 0]),
            ([235, 128, 128], of(Matrix::Bt709, false), [255, 255, 255]),
            ([126, 128, 128], of(Matrix::Bt601, false), [128, 128, 128]),
            ([128, 128, 128], of(Matrix::Bt601, true), [128, 128, 128]),
            // Pure red, green and blue, as the standards have them.
            ([82, 90, 240], of(Matrix::Bt601, false), [255, 0, 0]),
            ([145, 54, 34], of(Matrix::Bt601, false), [0, 255, 0]),
            ([41, 240, 110], of(Matrix::Bt601, false), [0, 0, 255]),
            ([63, 102, 240], of(Matrix::Bt709, false), [255, 0, 0]),
            ([173, 42, 26], of(Matrix::Bt709, false), [0, 255, 0]),
            ([32, 240, 118], of(Matrix::Bt709, false), [0, 0, 255]),
            // What is brighter than white stays white.
            ([255, 255, 255], of(Matrix::Bt601, false), [255, 125, 255]),
        ] {
            for step in [1, 2] {
                for pixel in one((5, 3), yuv, step, colors) {
                    let [r, g, b, a] = rgb(pixel);
                    assert_eq!(a, 255);
                    for (is, wanted) in [r, g, b].into_iter().zip(wanted) {
                        assert!(is.abs_diff(wanted) <= 2, "{yuv:?} {colors:?}: {r} {g} {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_place_gets_its_own_values() {
        let y: Vec<u8> = (0..20).map(|n| 40 + n * 5).collect();
        let (u, v) = ([128, 60, 200, 128, 90, 30], [128, 200, 60, 70, 128, 220]);
        let planes = Planes {
            width: 5,
            height: 4,
            y: Plane {
                bytes: &y,
                row: 5,
                step: 1,
            },
            u: Plane {
                bytes: &u,
                row: 3,
                step: 1,
            },
            v: Plane {
                bytes: &v,
                row: 3,
                step: 1,
            },
            colors: Colors::default(),
        };
        let mut out = Vec::new();
        assert!(planes.write(&mut out));
        for (i, pixel) in out.iter().enumerate() {
            let (x, line) = (i % 5, i / 5);
            let at = line / 2 * 3 + x / 2;
            let light = 255.0 / 219.0 * (f64::from(y[i]) - 16.0);
            let (u, v) = (f64::from(u[at]) - 128.0, f64::from(v[at]) - 128.0);
            let exact = [
                light + 1.596_027 * v,
                light - 0.391_762 * u - 0.812_968 * v,
                light + 2.017_232 * u,
            ];
            for (is, exact) in rgb(*pixel).into_iter().zip(exact) {
                assert!(
                    (f64::from(is) - exact.clamp(0.0, 255.0)).abs() <= 1.0,
                    "{x} {line}"
                );
            }
        }
    }

    #[test]
    fn parts_that_are_too_small_are_refused() {
        let bytes = [0; 11];
        let plane = |row| Plane {
            bytes: &bytes,
            row,
            step: 1,
        };
        let mut planes = Planes {
            width: 4,
            height: 3,
            y: plane(4),
            u: plane(2),
            v: plane(2),
            colors: Colors::default(),
        };
        let mut out = Vec::new();
        assert!(!planes.write(&mut out));
        planes.height = 2;
        assert!(planes.write(&mut out));
        planes.width = 0;
        assert!(!planes.write(&mut out));
    }

    #[test]
    fn turned_and_mirrored() {
        let all = || vec![1, 2, 3, 4, 5, 6];
        let turned = |quarters, is_mirrored| {
            let mut pixels = all();
            let size = turn(&mut pixels, (3, 2), quarters, is_mirrored, &mut Vec::new());
            (size, pixels)
        };
        assert_eq!(turned(0, false), ((3, 2), all()));
        assert_eq!(turned(0, true), ((3, 2), vec![3, 2, 1, 6, 5, 4]));
        assert_eq!(turned(1, false), ((2, 3), vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(turned(2, false), ((3, 2), vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(turned(3, false), ((2, 3), vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(turned(3, true), ((2, 3), vec![6, 3, 5, 2, 4, 1]));
    }
}
