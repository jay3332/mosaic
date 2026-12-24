//! From blocks of samples to rows of pixels: bringing all components to the same size, and color conversion.

use super::entropy::{Block, Extent};
use super::idct::transform;
use crate::color::mul255;
use crate::sink::Sink;

/// What the components of a file stand for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Colors {
    Gray,
    /// Brightness and two color differences.
    Ycc,
    Rgb,
    /// Printing colors. Files have them inverted, so that 255 means no ink.
    Cmyk,
    /// Like `Cmyk`, with the first three components as brightness and differences.
    Ycck,
}

/// The samples of a component around the rows that are being written.
pub(super) struct Plane {
    /// Size of the part that belongs to the picture.
    width: usize,
    height: usize,
    /// Samples per block in each direction: 8, or less when decoding to a smaller size.
    size: usize,
    /// How much this has to be enlarged, as numerator and denominator.
    across: (usize, usize),
    down: (usize, usize),
    stride: usize,
    /// Rows that one row of units adds.
    unit_rows: usize,
    /// Which row is the first in `samples`.
    first: usize,
    samples: Vec<u8>,
    /// This component at full size.
    line: Vec<u8>,
    /// Weighted sums of two rows, with one more at each end.
    sums: Vec<u16>,
}

/// How a component relates to the picture.
pub(super) struct Shape {
    /// Sampling factors of this component, and the largest of all components.
    pub factors: (usize, usize),
    pub largest: (usize, usize),
    /// Blocks in a row, including those that only fill up the last unit.
    pub blocks: usize,
}

impl Plane {
    /// `scale` is how many samples of the result stand for eight of the file.
    fn new(shape: &Shape, (width, height): (u32, u32), scale: usize) -> Plane {
        let (h, v) = shape.factors;
        let (h_max, v_max) = shape.largest;
        // A component that is stored smaller is decoded larger, when that saves enlarging it.
        let mut size = scale;
        while size < 8
            && (h_max * scale).is_multiple_of(h * size * 2)
            && (v_max * scale).is_multiple_of(v * size * 2)
        {
            size *= 2;
        }
        Plane {
            width: (width as usize * h * size).div_ceil(h_max * 8),
            height: (height as usize * v * size).div_ceil(v_max * 8),
            size,
            across: (h_max * scale, h * size),
            down: (v_max * scale, v * size),
            stride: shape.blocks * size,
            unit_rows: v * size,
            first: 0,
            samples: Vec::new(),
            line: Vec::new(),
            sums: Vec::new(),
        }
    }

    /// Whether rows are interpolated from the two nearest ones.
    fn blends_rows(&self) -> bool {
        self.down.0 == self.down.1 * 2 && (self.across.0 == self.across.1 || self.blends_columns())
    }

    fn blends_columns(&self) -> bool {
        // The exceptions, for very narrow and for unusual ones, are those of libjpeg.
        self.across.0 == self.across.1 * 2 && self.down.0 <= self.down.1 * 2 && self.width > 2
    }

    /// The nearest row for row `y` of the picture, and the other one that it is blended with.
    fn rows(&self, y: usize) -> (usize, usize) {
        let near = (y * self.down.1 / self.down.0).min(self.height - 1);
        if !self.blends_rows() {
            return (near, near);
        }
        let far = if y.is_multiple_of(2) {
            near.saturating_sub(1)
        } else {
            (near + 1).min(self.height - 1)
        };
        (near, far)
    }

    fn row(&self, y: usize) -> &[u8] {
        &self.samples[(y - self.first) * self.stride..][..self.width]
    }

    /// Makes row `y` at the width of the picture.
    fn enlarge(&mut self, y: usize, width: usize) {
        let (near, far) = self.rows(y);
        let mut line = std::mem::take(&mut self.line);
        let mut sums = std::mem::take(&mut self.sums);
        let (blends_rows, blends_columns) = (self.blends_rows(), self.blends_columns());
        let (near, far) = (self.row(near), self.row(far));
        // The numbers added before dividing alternate, because always rounding up would make everything brighter.
        if blends_columns {
            line.resize(width.next_multiple_of(2), 0);
            sums.resize(self.width + 2, 0);
            let inner = &mut sums[1..=self.width];
            if blends_rows {
                for ((sum, near), far) in inner.iter_mut().zip(near).zip(far) {
                    *sum = u16::from(*near) * 3 + u16::from(*far);
                }
                extend_ends(&mut sums);
                blend_columns::<4>(&sums, &mut line, 8, 7);
            } else {
                for (sum, near) in inner.iter_mut().zip(near) {
                    *sum = u16::from(*near);
                }
                extend_ends(&mut sums);
                blend_columns::<2>(&sums, &mut line, 1, 2);
            }
        } else if blends_rows {
            line.resize(width, 0);
            let round = if y.is_multiple_of(2) { 1 } else { 2 };
            for ((out, near), far) in line.iter_mut().zip(near).zip(far) {
                *out = ((u16::from(*near) * 3 + u16::from(*far) + round) >> 2) as u8;
            }
        } else {
            line.resize(width, 0);
            let (to, from) = self.across;
            if to.is_multiple_of(from) {
                for (out, v) in line.chunks_mut(to / from).zip(near) {
                    out.fill(*v);
                }
            } else {
                for (x, out) in line.iter_mut().enumerate() {
                    *out = near[(x * from / to).min(near.len() - 1)];
                }
            }
        }
        self.line = line;
        self.sums = sums;
    }

    /// The row that `enlarge` made, or the stored one if it has the right size already.
    fn enlarged(&self, y: usize) -> &[u8] {
        if self.is_full_size() {
            self.row(y.min(self.height - 1))
        } else {
            &self.line
        }
    }

    fn is_full_size(&self) -> bool {
        self.across.0 == self.across.1 && self.down.0 == self.down.1
    }
}

fn extend_ends(sums: &mut [u16]) {
    let n = sums.len();
    sums[0] = sums[1];
    sums[n - 1] = sums[n - 2];
}

#[inline(always)]
fn blend_columns<const SHIFT: u32>(
    sums: &[u16],
    line: &mut [u8],
    left_round: u16,
    right_round: u16,
) {
    let (before, here, after) = (sums, &sums[1..], &sums[2..]);
    for (((out, before), here), after) in line
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(before)
        .zip(here)
        .zip(after)
    {
        let here = here * 3;
        *out = [
            ((here + before + left_round) >> SHIFT) as u8,
            ((here + after + right_round) >> SHIFT) as u8,
        ];
    }
}

/// Writes rows of pixels as soon as their samples are there.
pub(super) struct Output {
    colors: Colors,
    width: usize,
    height: usize,
    /// The next row.
    y: usize,
    planes: Vec<Plane>,
    pixels: Vec<u8>,
}

impl Output {
    /// For a file with this size, and `scale` samples of the result for eight of the file.
    pub fn new(colors: Colors, size: (u32, u32), shapes: &[Shape], scale: usize) -> Output {
        let (width, height) = scaled(size, scale);
        Output {
            colors,
            width: width as usize,
            height: height as usize,
            y: 0,
            planes: shapes
                .iter()
                .map(|shape| Plane::new(shape, size, scale))
                .collect(),
            pixels: vec![0; width as usize * 4],
        }
    }

    /// Makes room for the next row of units.
    pub fn begin_row(&mut self) {
        for plane in &mut self.planes {
            plane
                .samples
                .resize(plane.samples.len() + plane.unit_rows * plane.stride, 0);
        }
    }

    /// Adds a block at a column, and a row counted inside the row of units.
    #[inline]
    pub fn put(&mut self, component: usize, (x, y): (usize, usize), block: &Block, extent: Extent) {
        let plane = &mut self.planes[component];
        let start = plane.samples.len() - plane.unit_rows * plane.stride;
        let place = start + (y * plane.stride + x) * plane.size;
        transform(
            block,
            plane.size,
            extent,
            &mut plane.samples[place..],
            plane.stride,
        );
    }

    /// Writes the rows that are complete.
    pub fn end_row(&mut self, sink: &mut Sink) {
        while self.y < self.height {
            let y = self.y;
            let ready = |p: &Plane| {
                let (near, far) = p.rows(y);
                near.max(far) < p.first + p.samples.len() / p.stride
            };
            if !self.planes.iter().all(ready) {
                break;
            }
            for plane in &mut self.planes {
                if !plane.is_full_size() {
                    plane.enlarge(y, self.width);
                }
            }
            self.convert(y);
            sink.row(&mut self.pixels);
            self.y += 1;
        }
        // Drop what the next row does not need.
        for plane in &mut self.planes {
            let (near, far) = plane.rows(self.y);
            let unused = near
                .min(far)
                .saturating_sub(plane.first)
                .min(plane.samples.len() / plane.stride);
            plane.samples.drain(..unused * plane.stride);
            plane.first += unused;
        }
    }

    fn convert(&mut self, y: usize) {
        let out = self.pixels.as_chunks_mut::<4>().0;
        let rows: Vec<&[u8]> = self.planes.iter().map(|p| p.enlarged(y)).collect();
        match (self.colors, rows.as_slice()) {
            (Colors::Gray, [v, ..]) => {
                for (out, &v) in out.iter_mut().zip(*v) {
                    *out = [v, v, v, 255];
                }
            }
            (Colors::Rgb, [r, g, b]) => {
                for (((out, r), g), b) in out.iter_mut().zip(*r).zip(*g).zip(*b) {
                    *out = [*r, *g, *b, 255];
                }
            }
            (Colors::Ycc, [y, cb, cr]) => ycc_to_rgb(out, y, cb, cr),
            (Colors::Cmyk, [c, m, y, k]) => {
                for ((((out, c), m), y), k) in out.iter_mut().zip(*c).zip(*m).zip(*y).zip(*k) {
                    *out = [mul255(*c, *k), mul255(*m, *k), mul255(*y, *k), 255];
                }
            }
            (Colors::Ycck, [y, cb, cr, k]) => {
                ycc_to_rgb(out, y, cb, cr);
                for (out, k) in out.iter_mut().zip(*k) {
                    let [r, g, b, a] = *out;
                    *out = [
                        mul255(255 - r, *k),
                        mul255(255 - g, *k),
                        mul255(255 - b, *k),
                        a,
                    ];
                }
            }
            _ => {}
        }
    }
}

/// The size of the result with `scale` samples for eight of the file.
pub(super) fn scaled((width, height): (u32, u32), scale: usize) -> (u32, u32) {
    let f = |v: u32| (u64::from(v) * scale as u64).div_ceil(8) as u32;
    (f(width), f(height))
}

fn ycc_to_rgb(out: &mut [[u8; 4]], y: &[u8], cb: &[u8], cr: &[u8]) {
    // The usual factors with 16 binary places are 1.402, -0.34414, -0.71414 and 1.772. Whole numbers are taken out of them
    // until the rest fits into 16 bits, for which there are SIMD instructions. The result is that of libjpeg, rounding
    // included.
    let high = |a: i16, b: i16| ((i32::from(a) * i32::from(b)) >> 16) as i16;
    let round = |v: i16| (v + 1) >> 1;
    for (((out, y), cb), cr) in out.iter_mut().zip(y).zip(cb).zip(cr) {
        let (y, cb, cr) = (i16::from(*y), i16::from(*cb) - 128, i16::from(*cr) - 128);
        let r = y + cr + round(high(2 * cr, 26345));
        let g = y - cr + ((-22554 * i32::from(cb) + 18734 * i32::from(cr) + 32768) >> 16) as i16;
        let b = y + 2 * cb + round(high(2 * cb, -14942));
        *out = [
            r.clamp(0, 255) as u8,
            g.clamp(0, 255) as u8,
            b.clamp(0, 255) as u8,
            255,
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_those_of_libjpeg() {
        let all: Vec<(u8, u8)> = (0..=255)
            .flat_map(|cb| (0..=255).map(move |cr| (cb, cr)))
            .collect();
        let (cb, cr): (Vec<u8>, Vec<u8>) = all.into_iter().unzip();
        for y in [0, 100, 200, 255] {
            let mut out = vec![[0; 4]; cb.len()];
            ycc_to_rgb(&mut out, &vec![y; cb.len()], &cb, &cr);
            for ((out, cb), cr) in out.iter().zip(&cb).zip(&cr) {
                let (y, cb, cr) = (i32::from(y), i32::from(*cb) - 128, i32::from(*cr) - 128);
                let r = y + ((91881 * cr + 32768) >> 16);
                let g = y + ((-22554 * cb - 46802 * cr + 32768) >> 16);
                let b = y + ((116130 * cb + 32768) >> 16);
                assert_eq!(
                    *out,
                    [
                        r.clamp(0, 255) as u8,
                        g.clamp(0, 255) as u8,
                        b.clamp(0, 255) as u8,
                        255
                    ]
                );
            }
        }
    }
}
