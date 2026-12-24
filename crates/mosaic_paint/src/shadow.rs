//! Blurred rounded rectangles.
//!
//! A gaussian blur can be done first along rows and then along columns. A row of a rounded rectangle is a single run,
//! and blurring it gives the difference of two values of the normal distribution. Rows that lie between the corners are
//! all the same, so only the rows through corners have to be added up one by one. Far enough from the corners nothing
//! changes along an edge, so it is enough to compute the four corners, and to repeat what is between them.

use crate::blur::MAX_SIGMA;
use crate::fingerprint::Fingerprint;
use crate::geom::{IRect, RRect};
use crate::kernels::Kernels;
use crate::mask::{Row, RowBuf};
use crate::math;

/// Shadows kept for later.
const MAX_ENTRIES: usize = 32;
/// Rows of a shadow that takes more bytes than this are not kept.
const MAX_BYTES: usize = 1 << 20;

/// Everything that the pixels around the corners depend on, as bits: radii, edges, blur, and what is repeated.
type Key = ([u32; 8], [u64; 4], u32, [bool; 2]);

/// Where a blurred shape's pixels change along one axis, relative to the first pixel of the shape.
#[derive(Clone, Copy, Debug)]
struct Zones {
    /// The edges of the shape. The second one is only used if nothing is repeated.
    from: f64,
    to: f64,
    /// Pixels around the first edge.
    start: (i32, i32),
    /// Pixels around the second edge, relative to the pixel it is in; empty if `start` has all pixels.
    end: (i32, i32),
}

impl Zones {
    /// `radii` are the largest radii at both edges.
    fn new(from: f32, to: f32, radii: (f32, f32), reach: i32) -> (Self, i32, i32) {
        let (first, last) = (from.floor() as i32, to.floor() as i32);
        let (from, to) = (
            f64::from(from) - f64::from(first),
            f64::from(to) - f64::from(last),
        );
        let start_end = (from + f64::from(radii.0)).ceil() as i32 + reach;
        let end_start = (to - f64::from(radii.1)).floor() as i32 - reach;
        let size = last - first;
        // At least one pixel is repeated.
        let zones = if start_end < size + end_start {
            Self {
                from,
                to,
                start: (-reach, start_end),
                end: (end_start, reach + 1),
            }
        } else {
            Self {
                from,
                to: to + f64::from(size),
                start: (-reach, size + reach + 1),
                end: (0, 0),
            }
        };
        (zones, first, last)
    }

    fn repeats(&self) -> bool {
        self.end.0 < self.end.1
    }

    fn start_len(&self) -> usize {
        (self.start.1 - self.start.0) as usize
    }

    fn len(&self) -> usize {
        self.start_len() + (self.end.1 - self.end.0) as usize
    }
}

/// What a gaussian makes of a straight edge.
#[derive(Clone, Copy)]
struct Blurred {
    sigma: f64,
    /// Standard deviation including that of a pixel, which is an average over its area.
    with_pixel: f64,
}

impl Blurred {
    fn new(sigma: f32) -> Self {
        let sigma = f64::from(sigma);
        Self {
            sigma,
            with_pixel: (sigma * sigma + 1.0 / 12.0).sqrt(),
        }
    }

    /// Coverage of a pixel whose center is `by` past the edge.
    fn past(&self, by: f64) -> f64 {
        // For small deviations it matters that a pixel is a box, and not a small gaussian.
        if self.sigma < 0.5 {
            let to = |x: f64| math::normal_sum(x / self.sigma);
            self.sigma * (to(by + 0.5) - to(by - 0.5))
        } else {
            math::normal(by / self.with_pixel)
        }
    }
}

/// Some rows of the shape: part of a corner on each side, or everything between the corners.
struct Slice {
    /// Vertical extent. Relative to the shape's first row, or to its last row if `at_end`.
    top: f64,
    bottom: f64,
    at_end: bool,
    /// Coverage of each pixel in the horizontal zones, already blurred horizontally.
    blurred: Vec<f32>,
}

/// The corners of one blurred shape.
struct Entry {
    key: Key,
    used: u64,
    edge: Blurred,
    x: Zones,
    y: Zones,
    slices: Vec<Slice>,
    /// Rows of the vertical zones, with one more for those between them.
    rows: Vec<u8>,
    /// For each row whether it has been computed, and the coverage between the horizontal zones.
    ready: Vec<Option<u8>>,
    sums: Vec<f32>,
}

/// Blurred shapes that were used recently.
#[derive(Default)]
pub(crate) struct Shadows {
    entries: Vec<Entry>,
    clock: u64,
    row: RowBuf,
}

/// How far a shadow reaches beyond its shape.
pub(crate) fn reach(sigma: f32) -> i32 {
    // Three standard deviations leave 0.13%, a third of the smallest step.
    (sigma.min(MAX_SIGMA) * 3.0).ceil() as i32 + 1
}

impl Shadows {
    /// Passes on the coverage of a blurred shape in the rows and columns of `area`, or of what is around it if `invert`.
    ///
    /// `each` receives the first row, the end of rows that are the same, and their coverage.
    pub fn blurred(
        &mut self,
        k: &Kernels,
        shape: &RRect,
        sigma: f32,
        area: IRect,
        invert: bool,
        each: &mut dyn FnMut(i32, i32, Row),
    ) {
        let sigma = sigma.min(MAX_SIGMA);
        let ((x, left, right), (y, top, bottom)) = zones(shape, sigma);
        let key = key(shape, sigma, &x, &y);

        self.clock += 1;
        let found = self.entries.iter().position(|e| e.key == key);
        let index = found.unwrap_or_else(|| {
            let entry = Entry::new(key, shape, sigma, x, y);
            if self.entries.len() < MAX_ENTRIES {
                self.entries.push(entry);
                return self.entries.len() - 1;
            }
            let mut oldest = 0;
            for (i, e) in self.entries.iter().enumerate() {
                if e.used < self.entries[oldest].used {
                    oldest = i;
                }
            }
            self.entries[oldest] = entry;
            oldest
        });
        let entry = &mut self.entries[index];
        entry.used = self.clock;

        let out = &mut self.row;
        let mut row = area.top;
        while row < area.bottom {
            // The row of the entry, and how many rows of the picture it stands for.
            let y0 = row - top;
            let (index, end) = if y0 < y.start.0 {
                (None, top + y.start.0)
            } else if y0 < y.start.1 {
                (Some((y0 - y.start.0) as usize), row + 1)
            } else if !y.repeats() {
                (None, area.bottom)
            } else if row - bottom < y.end.0 {
                (Some(y.start_len()), bottom + y.end.0)
            } else if row - bottom < y.end.1 {
                let after = (row - bottom - y.end.0) as usize;
                (Some(y.start_len() + 1 + after), row + 1)
            } else {
                (None, area.bottom)
            };
            let end = end.min(area.bottom);
            out.clear();
            if let Some(index) = index {
                let middle = entry.row(k, index);
                let bytes = entry.stored(index);
                let (start, rest) = bytes.split_at(x.start_len());
                let from = left + x.start.0;
                if invert {
                    out.even(area.left, from.min(area.right), 255);
                }
                copy(out, from, start, &area, invert);
                let from = left + x.start.1;
                if x.repeats() {
                    let to = right + x.end.0;
                    let middle = if invert { 255 - middle } else { middle };
                    out.even(from.max(area.left), to.min(area.right), middle);
                    copy(out, to, rest, &area, invert);
                }
                if invert {
                    let to = if x.repeats() { right + x.end.1 } else { from };
                    out.even(to.max(area.left), area.right, 255);
                }
            } else if invert {
                out.even(area.left, area.right, 255);
            }
            if !out.runs.is_empty() {
                each(row, end, out.row());
            }
            row = end;
        }
    }
}

/// The zones along both axes, each with the pixels that the edges are in.
fn zones(shape: &RRect, sigma: f32) -> ((Zones, i32, i32), (Zones, i32, i32)) {
    let reach = reach(sigma);
    let [tl, tr, br, bl] = shape.radii;
    let r = shape.rect;
    (
        Zones::new(r.left, r.right, (tl.x.max(bl.x), tr.x.max(br.x)), reach),
        Zones::new(r.top, r.bottom, (tl.y.max(tr.y), bl.y.max(br.y)), reach),
    )
}

fn key(shape: &RRect, sigma: f32, x: &Zones, y: &Zones) -> Key {
    let mut radii = [0; 8];
    for (to, r) in radii.as_chunks_mut::<2>().0.iter_mut().zip(&shape.radii) {
        *to = [r.x.to_bits(), r.y.to_bits()];
    }
    (
        radii,
        [x.from, x.to, y.from, y.to].map(f64::to_bits),
        sigma.to_bits(),
        [x.repeats(), y.repeats()],
    )
}

/// The coverage of a blurred rounded rectangle for renderers that keep it as a texture: only the pixels around the
/// corners, and one row and one column of those between them.
pub struct BlurredBox {
    shape: RRect,
    sigma: f32,
    key: Key,
    x: (Zones, i32, i32),
    y: (Zones, i32, i32),
}

/// Where some columns or rows of a [`BlurredBox`] go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    /// First pixel of the picture.
    pub from: i32,
    /// First pixel after it.
    pub to: i32,
    /// First column or row of the box.
    pub at: u32,
    /// Whether that one goes everywhere, instead of being followed by the next.
    pub repeats: bool,
}

impl BlurredBox {
    /// Prepares an upright shape. `sigma` is the standard deviation.
    pub fn new(shape: &RRect, sigma: f32) -> Self {
        let sigma = sigma.min(MAX_SIGMA);
        let (x, y) = zones(shape, sigma);
        Self {
            shape: *shape,
            sigma,
            key: key(shape, sigma, &x.0, &y.0),
            x,
            y,
        }
    }

    /// The same for boxes with the same pixels, wherever they are and however far their corners are apart.
    pub fn fingerprint(&self) -> u64 {
        let (radii, edges, sigma, repeats) = &self.key;
        let mut all = Fingerprint::new(1);
        radii.iter().for_each(|&r| all.add(r.into()));
        edges.iter().for_each(|&e| all.add(e));
        let repeats = u64::from(repeats[0]) << 1 | u64::from(repeats[1]);
        all.add(u64::from(*sigma) << 2 | repeats);
        all.value()
    }

    /// Number of columns and rows.
    pub fn size(&self) -> (u32, u32) {
        let len = |z: &Zones| (z.len() + usize::from(z.repeats())) as u32;
        (len(&self.x.0), len(&self.y.0))
    }

    /// Where the columns go. Beyond them there is no coverage. Some parts may be empty.
    pub fn columns(&self) -> [Part; 3] {
        Self::parts(&self.x)
    }

    /// Where the rows go.
    pub fn rows(&self) -> [Part; 3] {
        Self::parts(&self.y)
    }

    fn parts((zones, first, last): &(Zones, i32, i32)) -> [Part; 3] {
        let start = Part {
            from: first + zones.start.0,
            to: first + zones.start.1,
            at: 0,
            repeats: false,
        };
        let at = zones.start_len() as u32;
        let (from, to) = if zones.repeats() {
            (last + zones.end.0, last + zones.end.1)
        } else {
            (start.to, start.to)
        };
        let middle = Part {
            from: start.to,
            to: from,
            at,
            repeats: true,
        };
        let end = Part {
            from,
            to,
            at: at + 1,
            repeats: false,
        };
        [start, middle, end]
    }

    /// Computes the coverage, row by row.
    pub fn paint(&self) -> Vec<u8> {
        let k = Kernels::best();
        let (x, y) = (self.x.0, self.y.0);
        let mut entry = Entry::new(self.key, &self.shape, self.sigma, x, y);
        let (width, height) = self.size();
        let mut out = Vec::with_capacity(width as usize * height as usize);
        for row in 0..height as usize {
            let middle = entry.row(k, row);
            let (start, end) = entry.stored(row).split_at(x.start_len());
            out.extend_from_slice(start);
            if x.repeats() {
                out.push(middle);
                out.extend_from_slice(end);
            }
        }
        out
    }
}

/// Adds bytes for the pixels from `x` on, as far as they are inside `area`.
fn copy(out: &mut RowBuf, x: i32, bytes: &[u8], area: &IRect, invert: bool) {
    let (from, to) = (x.max(area.left), (x + bytes.len() as i32).min(area.right));
    if from < to {
        let bytes = &bytes[(from - x) as usize..(to - x) as usize];
        let out = out.bytes(from, to);
        for (to, &from) in out.iter_mut().zip(bytes) {
            *to = if invert { !from } else { from };
        }
    }
}

impl Entry {
    fn new(key: Key, shape: &RRect, sigma: f32, x: Zones, y: Zones) -> Self {
        let edge = Blurred::new(sigma);
        let sigma = edge.with_pixel;
        let [tl, tr, br, bl] = shape.radii.map(|r| (f64::from(r.x), f64::from(r.y)));
        // Rows this close to each other are blurred so much that their average does as well.
        let step = (sigma / 6.0).max(0.25);
        let mut slices = Vec::new();
        let (upper, lower) = (tl.1.max(tr.1), bl.1.max(br.1));
        let height = y.to - y.from;
        let mut corners = |from: f64, to: f64, at_end: bool| {
            // How far the corners cut into a row. If rows are repeated, only one of the edges is near enough.
            let cuts = |at: f64| {
                let (above, below) = match (y.repeats(), at_end) {
                    (false, _) => (at - y.from, height - (at - y.from)),
                    (true, false) => (at - y.from, f64::MAX),
                    (true, true) => (f64::MAX, y.to - at),
                };
                let (left, right) = (cut(tl, above), cut(tr, above));
                (left.max(cut(bl, below)), right.max(cut(br, below)))
            };
            let n = ((to - from) / step).ceil();
            for i in 0..n as i32 {
                let mut top = from + (to - from) * f64::from(i) / n;
                let end = from + (to - from) * f64::from(i + 1) / n;
                while top < end {
                    let mut bottom = end;
                    let first = cuts(top);
                    // Where corners are flat, rows differ too much from their average, unless they hardly count.
                    while bottom - top > sigma / 256.0 {
                        let last = cuts(bottom);
                        let change = (last.0 - first.0).abs().max((last.1 - first.1).abs());
                        if change < sigma {
                            break;
                        }
                        bottom = top + (bottom - top) * 0.5;
                    }
                    let (mut left, mut right) = (0.0, 0.0);
                    for sample in [0.125, 0.375, 0.625, 0.875] {
                        let (l, r) = cuts(top + (bottom - top) * sample);
                        left += l * 0.25;
                        right += r * 0.25;
                    }
                    slices.push(Slice {
                        top,
                        bottom,
                        at_end: at_end && y.repeats(),
                        blurred: blurred_run(&x, left, right, &edge),
                    });
                    top = bottom;
                }
            }
        };
        // The corners at the top and at the bottom may be next to each other.
        let (mut top, mut bottom) = (y.from + upper, y.to - lower);
        if !y.repeats() && bottom < top {
            (top, bottom) = (y.to, y.to);
        }
        corners(y.from, top, false);
        corners(bottom, y.to, true);
        slices.push(Slice {
            top,
            bottom,
            at_end: false,
            blurred: blurred_run(&x, 0.0, 0.0, &edge),
        });
        let rows = y.len() + 1;
        let bytes = x.len() * rows;
        Self {
            key,
            used: 0,
            edge,
            x,
            y,
            slices,
            rows: vec![0; if bytes <= MAX_BYTES { bytes } else { x.len() }],
            ready: vec![None; rows],
            sums: Vec::new(),
        }
    }

    fn stored(&self, index: usize) -> &[u8] {
        let n = self.x.len();
        let at = if self.rows.len() == n { 0 } else { index * n };
        &self.rows[at..at + n]
    }

    /// Computes a row unless that has been done. Returns the coverage between the horizontal zones.
    fn row(&mut self, k: &Kernels, index: usize) -> u8 {
        let n = self.x.len();
        let keeps = self.rows.len() > n;
        if let Some(middle) = self.ready[index]
            && keeps
        {
            return middle;
        }
        self.sums.clear();
        self.sums.resize(n, 0.0);
        let mut middle = 0.0;
        let part = |edge: f64, center: f64| self.edge.past(edge - center);
        let start = self.y.start_len();
        let repeats = self.y.repeats();
        for (i, slice) in self.slices.iter().enumerate() {
            let straight = i + 1 == self.slices.len();
            let weight = if index < start {
                // The other end is too far away to matter, if rows are repeated in between.
                let center = f64::from(self.y.start.0 + index as i32) + 0.5;
                if slice.at_end {
                    continue;
                }
                let below = if straight && repeats {
                    1.0
                } else {
                    part(slice.bottom, center)
                };
                below - part(slice.top, center)
            } else if index == start {
                // Between the corners.
                f64::from(u8::from(straight))
            } else {
                let center = f64::from(self.y.end.0 + (index - start - 1) as i32) + 0.5;
                if straight {
                    part(slice.bottom, center)
                } else if slice.at_end {
                    part(slice.bottom, center) - part(slice.top, center)
                } else {
                    continue;
                }
            };
            let weight = weight as f32;
            if weight > 1e-7 {
                middle += weight;
                k.add_scaled(&mut self.sums, &slice.blurred, weight);
            }
        }
        let at = if keeps { index * n } else { 0 };
        k.to_bytes(&mut self.rows[at..at + n], &self.sums);
        let mut byte = [0];
        k.to_bytes(&mut byte, &[middle]);
        self.ready[index] = Some(byte[0]);
        byte[0]
    }
}

/// How far a corner cuts into a row at a distance from the edge.
fn cut((rx, ry): (f64, f64), at: f64) -> f64 {
    if at >= ry {
        return 0.0;
    }
    let y = (ry - at) / ry;
    rx * (1.0 - (1.0 - y * y).max(0.0).sqrt())
}

/// A row whose ends are cut by `from` and `to`, blurred, for the pixels of the zones.
fn blurred_run(x: &Zones, from: f64, to: f64, edge: &Blurred) -> Vec<f32> {
    let (left, right) = (x.from + from, x.to - to);
    let part = |at: f64, pixel: i32| edge.past(f64::from(pixel) + 0.5 - at);
    let repeats = x.repeats();
    let start = (x.start.0..x.start.1).map(|i| {
        let to_right = if repeats { 0.0 } else { part(right, i) };
        (part(left, i) - to_right) as f32
    });
    let end = (x.end.0..x.end.1).map(|i| (1.0 - part(right, i)) as f32);
    start.chain(end).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blur::{Beyond, Blur};
    use crate::geom::{Affine, Rect};
    use crate::path::{Arc, FillRule, outline_rrect};
    use crate::raster::{Cover, Raster, Run, Sink};
    use crate::test_util::Random;

    struct Alpha(IRect, Vec<u8>);

    impl Alpha {
        fn new(area: IRect) -> Self {
            Self(area, vec![0; area.width() * area.height()])
        }
    }

    impl Sink for Alpha {
        fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
            for y in y0..y1 {
                for run in runs {
                    for x in run.x0..run.x1 {
                        let at = (y - self.0.top) as usize * self.0.width();
                        self.1[at + (x - self.0.left) as usize] = match run.cover {
                            Cover::Even(v) => v,
                            Cover::Bytes(at) => bytes[at as usize + (x - run.x0) as usize],
                        };
                    }
                }
            }
        }
    }

    fn fast(shadows: &mut Shadows, shape: &RRect, sigma: f32, area: IRect) -> Vec<u8> {
        let mut out = Alpha::new(area);
        let k = Kernels::best();
        shadows.blurred(k, shape, sigma, area, false, &mut |y0, y1, row| {
            out.rows(y0, y1, row.runs, row.bytes);
        });
        let mut around = Alpha::new(area);
        shadows.blurred(k, shape, sigma, area, true, &mut |y0, y1, row| {
            around.rows(y0, y1, row.runs, row.bytes);
        });
        assert!(out.1.iter().zip(&around.1).all(|(a, b)| a + b == 255));
        out.1
    }

    /// The same by drawing the shape much larger, blurring the picture with gaussian weights in both directions, and
    /// averaging the pixels.
    fn slow(shape: &RRect, sigma: f32, area: IRect) -> Vec<f64> {
        const N: i32 = 4;
        let m = Affine::scale(N as f32, N as f32);
        let large = m.bounds(&area.into()).outer();
        let sigma = f64::from(sigma) * f64::from(N);
        let mut raster = Raster::default();
        raster.begin(large, &m);
        outline_rrect(shape, N.into(), false, &mut Arc::default(), &mut raster);
        let mut out = Alpha::new(large);
        raster.finish(FillRule::NonZero, &mut out);
        let (w, h) = (large.width() as i32, large.height() as i32);
        let reach = (sigma * 4.0).ceil() as i32;
        let weight = |d: i32| (-0.5 * (f64::from(d) / sigma).powi(2)).exp();
        let sum: f64 = (-reach..=reach).map(weight).sum();
        let weights: Vec<f64> = (-reach..=reach).map(|d| weight(d) / sum).collect();
        let pass = |from: &[f64], w: i32, h: i32| -> Vec<f64> {
            // Blurs rows and turns the picture.
            let mut to = vec![0.0; from.len()];
            for y in 0..h {
                for x in 0..w {
                    let (first, last) = ((x - reach).max(0), (x + reach).min(w - 1));
                    let row = &from[(y * w + first) as usize..=(y * w + last) as usize];
                    let weights = &weights[(first - x + reach) as usize..];
                    to[(x * h + y) as usize] = row.iter().zip(weights).map(|(a, b)| a * b).sum();
                }
            }
            to
        };
        let pixels: Vec<f64> = out.1.iter().map(|&v| v.into()).collect();
        let pixels = pass(&pass(&pixels, w, h), h, w);
        (0..area.width() as i32 * area.height() as i32)
            .map(|i| {
                let (x, y) = (i % area.width() as i32 * N, i / area.width() as i32 * N);
                let part = (0..N * N).map(|j| pixels[((y + j / N) * w + x + j % N) as usize]);
                part.sum::<f64>() / f64::from(N * N)
            })
            .collect()
    }

    #[test]
    fn corners_are_blurred_correctly() {
        let mut random = Random::new(1);
        let mut shadows = Shadows::default();
        for round in 0..40 {
            let sigma = [0.5, 1.0, 2.5, 6.0][round % 4];
            let mut size = || random.range(1.0, 50.0);
            let rect = Rect::new(size() * 0.2, size() * -0.2, size(), size());
            let mut radius = || random.range(-10.0, 20.0).max(0.0);
            let shape = RRect::new(rect, [radius(), radius(), radius(), radius()]);
            let area = rect.outer().grow(reach(sigma) + 2);
            let (a, b) = (
                fast(&mut shadows, &shape, sigma, area),
                slow(&shape, sigma, area),
            );
            let worst = a
                .iter()
                .zip(&b)
                .map(|(&a, &b)| (f64::from(a) - b).abs())
                .fold(0.0, f64::max);
            let allowed = if sigma < 1.0 { 4.0 } else { 1.5 };
            assert!(worst < allowed, "{shape:?} {sigma}: off by {worst}");
        }
    }

    #[test]
    fn repeating_changes_nothing() {
        // The same corners, close enough together that nothing is repeated, and far apart.
        let mut shadows = Shadows::default();
        let (sigma, radii) = (3.0, [4.0, 9.0, 0.0, 6.5]);
        let shape = |w, h| RRect::new(Rect::new(0.5, 0.25, w, h), radii);
        let large = shape(200.0, 150.0);
        let area = large.rect.outer().grow(12);
        let whole = fast(&mut shadows, &large, sigma, area);
        let width = area.width();
        for (w, h) in [(40.0, 150.0), (200.0, 42.0), (41.0, 37.0)] {
            let small = shape(w, h);
            let small_area = small.rect.outer().grow(12);
            let part = fast(&mut shadows, &small, sigma, small_area);
            for (i, &v) in part.iter().enumerate() {
                // Each corner lies at the same distance from its own edges.
                let (x, y) = (i % small_area.width(), i / small_area.width());
                let far = |at: usize, small: usize, large: usize| {
                    if at < small / 2 {
                        at
                    } else {
                        at + large - small
                    }
                };
                let x = far(x, small_area.width(), width);
                let y = far(y, small_area.height(), area.height());
                assert!(whole[y * width + x].abs_diff(v) <= 1);
            }
        }
    }

    #[test]
    fn parts_and_reuse_give_the_same() {
        let mut random = Random::new(2);
        let mut shadows = Shadows::default();
        for _ in 0..60 {
            let rect = Rect::new(
                random.range(0.0, 20.0),
                random.range(0.0, 20.0),
                random.range(5.0, 150.0),
                random.range(5.0, 150.0),
            );
            let shape = RRect::uniform(rect, random.range(0.0, 20.0));
            let sigma = random.range(0.3, 12.0);
            let area = rect.outer().grow(20);
            let whole = fast(&mut Shadows::default(), &shape, sigma, area);
            let part = IRect::new(
                area.left + random.below(100) as i32,
                area.top + random.below(100) as i32,
                1 + random.below(60) as i32,
                1 + random.below(60) as i32,
            )
            .intersect(&area);
            for _ in 0..2 {
                let small = fast(&mut shadows, &shape, sigma, part);
                for (i, v) in small.iter().enumerate() {
                    let x = (part.left - area.left) as usize + i % part.width();
                    let y = (part.top - area.top) as usize + i / part.width();
                    assert_eq!(*v, whole[y * area.width() + x]);
                }
            }
        }
    }

    #[test]
    fn agrees_with_blurring_pictures() {
        let shape = RRect::uniform(Rect::new(40.0, 40.0, 90.0, 60.0), 12.0);
        for sigma in [2.0_f32, 5.0, 10.0] {
            let area = IRect::new(0, 0, 170, 140);
            let shadow = fast(&mut Shadows::default(), &shape, sigma, area);
            let sharp = fast(&mut Shadows::default(), &shape, 0.01, area);
            let mut blur = Blur::default();
            blur.pixels = sharp.iter().map(|&v| u32::from(v) * 0x0101_0101).collect();
            blur.run(Kernels::best(), area, sigma, Beyond::Nothing);
            for (a, b) in shadow.iter().zip(&blur.pixels) {
                assert!(a.abs_diff((b >> 24) as u8) < 8, "{sigma}: {a} {}", b >> 24);
            }
        }
    }

    #[test]
    fn boxes_have_all_pixels() {
        let mut random = Random::new(4);
        let mut shadows = Shadows::default();
        for i in 0..200 {
            let mut number = |max: u32| random.below(max * 16) as f32 / 16.0;
            let rect = Rect::new(20.0 + number(9), 20.0 + number(9), number(90), number(60));
            let shape = RRect::new(rect, std::array::from_fn(|_| number(20)));
            let sigma = 0.1 + number(9);
            let area = IRect::new(0, 0, 160, 140);
            let expected = fast(&mut shadows, &shape, sigma, area);
            let blurred = BlurredBox::new(&shape, sigma);
            let (bytes, (width, height)) = (blurred.paint(), blurred.size());
            assert_eq!(bytes.len(), (width * height) as usize);
            let mut out = vec![0; expected.len()];
            for y in blurred.rows() {
                for x in blurred.columns() {
                    for to_y in y.from.max(0)..y.to.min(area.bottom) {
                        for to_x in x.from.max(0)..x.to.min(area.right) {
                            let at = |p: Part, to: i32| {
                                p.at + if p.repeats { 0 } else { (to - p.from) as u32 }
                            };
                            out[(to_y * area.right + to_x) as usize] =
                                bytes[(at(y, to_y) * width + at(x, to_x)) as usize];
                        }
                    }
                }
            }
            assert!(out == expected, "{i} {shape:?} {sigma}");
        }
    }
}
