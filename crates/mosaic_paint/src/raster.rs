//! From outlines to coverage.
//!
//! For every pixel the area inside the outline is computed exactly, apart from rounding coordinates to 1/256 pixel.
//! Every line adds to two numbers in each pixel it passes: how much of the pixel's height it crosses, and the area to
//! its left within the pixel. Going through a row from left to right and summing up the heights then gives the coverage
//! of each pixel. The sums are integers, so the result depends neither on the order of the lines nor on where the
//! visible part of the picture begins; painting part of a picture gives the same pixels as painting all of it.

use crate::geom::{Affine, IRect};
use crate::path::{FillRule, Outline};
use crate::wide::{Map, Pos};

/// Units per pixel.
const ONE: i32 = 256;
/// Full coverage: a whole height times twice the width.
const FULL: i32 = 2 * ONE * ONE;
/// Runs of equal pixels shorter than this are stored as bytes among their neighbors.
const SHORT: i32 = 8;
const NONE: u32 = u32::MAX;
/// Memory for more lines than this is given back after a shape.
const KEPT: usize = 1 << 16;
/// Nothing is painted farther from the origin than this many pixels. Lines are cut there, always at the same places, so
/// that they don't depend on what can be seen.
const LIMIT: f64 = 4.0e6;

/// Coverage of the pixels of a [`Run`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cover {
    /// The same for all.
    Even(u8),
    /// One byte for each, starting at this position.
    Bytes(u32),
}

/// Neighboring pixels of a row, from `x0` up to but not including `x1`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Run {
    pub x0: i32,
    pub x1: i32,
    pub cover: Cover,
}

impl Run {
    /// The bytes of a run that has them.
    pub fn bytes<'a>(&self, bytes: &'a [u8]) -> Option<&'a [u8]> {
        match self.cover {
            Cover::Even(_) => None,
            Cover::Bytes(at) => bytes
                .get(at as usize..)?
                .get(..(self.x1 - self.x0) as usize),
        }
    }
}

/// Receives the coverage of a shape.
pub(crate) trait Sink {
    /// The rows from `y0` up to but not including `y1` all have these runs, which are in order and don't overlap.
    /// Pixels between them are not covered. Rows come in order.
    fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]);
}

/// A line going down. Coordinates are in 1/256 pixel, x relative to the left end of the visible part.
#[derive(Clone, Copy)]
struct Edge {
    y0: i32,
    y1: i32,
    x0: i32,
    x1: i32,
    /// 1, or -1 for a line that went up.
    direction: i32,
    /// Another edge starting in the same row.
    next: u32,
}

/// An edge in the row being processed.
struct Active {
    /// Where it enters the row.
    x: i32,
    /// How x changes in a whole row, as a quotient and a remainder of `height`.
    step: i32,
    rest: i64,
    /// Remainder of the division that gave `x`.
    error: i64,
    edge: Edge,
}

#[derive(Clone, Copy, Default)]
struct Cell {
    height: i32,
    area: i32,
}

/// Turns outlines into rows of coverage. Keeps its memory from one shape to the next.
#[derive(Default)]
pub(crate) struct Raster {
    clip: IRect,
    /// From the coordinates of outlines to pixels.
    m: Map,
    edges: Vec<Edge>,
    /// First edge of each row, counted from `top`.
    rows: Vec<u32>,
    active: Vec<Active>,
    /// One per visible column. All zero between rows.
    cells: Vec<Cell>,
    /// A bit for each cell that may not be zero.
    touched: Vec<u64>,
    runs: Vec<Run>,
    bytes: Vec<u8>,
    // The first and last point of the outline being added.
    start: End,
    last: End,
}

/// A point of an outline.
#[derive(Clone, Copy, Default)]
struct End {
    at: Pos,
    /// After the transform and rounded, unless that is beyond the limit.
    units: Option<[i32; 2]>,
}

impl Raster {
    /// Starts a new shape, of which only the part inside `clip` is needed. `m` is applied to its outlines.
    pub fn begin(&mut self, clip: IRect, m: &Affine) {
        let limit = LIMIT as i32;
        self.m = Map::new(m);
        self.clip = if self.m.is_finite() {
            clip.intersect(&IRect::new(-limit, -limit, 2 * limit, 2 * limit))
        } else {
            IRect::EMPTY
        };
        self.edges.clear();
    }

    /// The transformed point in 1/256 pixel, unless it is too far away.
    #[inline]
    fn place(&self, at: Pos) -> End {
        let p = self.m.apply(at);
        End {
            at,
            // Not true for what isn't a number.
            units: (p.x.abs() < LIMIT && p.y.abs() < LIMIT).then(|| self.units(p)),
        }
    }

    #[inline]
    fn units(&self, p: Pos) -> [i32; 2] {
        let round = |v: f64| {
            let v = v * f64::from(ONE) + 0.5;
            // Rounded down. Without SSE4.1, `floor` is a call.
            let toward_zero = v as i32;
            toward_zero - i32::from(f64::from(toward_zero) > v)
        };
        [round(p.x) - self.clip.left * ONE, round(p.y)]
    }

    /// Adds a line from the last point.
    #[inline]
    fn go(&mut self, to: End) {
        // Not a copy of all of `last`: right after it was written in parts, processors have to wait for that.
        match (self.last.units, to.units) {
            (Some(from), Some(to)) => self.edge(from, to),
            _ => self.far_edge(self.last, to),
        }
        self.last = to;
    }

    /// Adds a line with an end that is beyond the limit.
    ///
    /// Above and below it is cut off, and what is to the left or right of the limit is moved there: it only matters how
    /// high such a part goes. So what is within the limit keeps its place and direction.
    #[cold]
    fn far_edge(&mut self, from: End, to: End) {
        // What isn't a number becomes one, and the squares of all stay finite.
        let sane = |p: Pos| {
            let v = |v: f64| {
                if v.is_nan() {
                    0.0
                } else {
                    v.clamp(-1e60, 1e60)
                }
            };
            Pos::new(v(p.x), v(p.y))
        };
        let (a, b) = (sane(from.at), sane(to.at));
        // The transformed line has all points p with cross(p, d) = k. Computing that from the transformed ends would lose
        // the position of a line that goes far in both directions; the original ends have it at least for lines along
        // an axis, such as the sides of very large boxes.
        let near = if a.size() < b.size() { a } else { b };
        let d = self.m.turn(b - a);
        let k = self.m.determinant() * near.cross(b - a) + self.m.origin().cross(d);
        let (p, q) = (self.m.apply(a), self.m.apply(b));
        let (y0, y1) = (p.y.clamp(-LIMIT, LIMIT), q.y.clamp(-LIMIT, LIMIT));
        if y0 == y1 {
            return;
        }
        // Rounding can leave a line without a direction, but it still has to close the outline.
        let sensible = |v: f64, other: f64| if v.is_nan() { other } else { v };
        let x = |y: f64| sensible((k + d.x * y) / d.y, 0.0);
        // An end within the limit has to be where the next line starts.
        let (x0, x1) = (
            if from.units.is_some() { p.x } else { x(y0) },
            if to.units.is_some() { q.x } else { x(y1) },
        );
        let limited = |x: f64| x.clamp(-LIMIT, LIMIT);
        let mut at = self.units(Pos::new(limited(x0), y0));
        for side in if x0 < x1 {
            [-LIMIT, LIMIT]
        } else {
            [LIMIT, -LIMIT]
        } {
            if (x0 < side) != (x1 < side) {
                let y = sensible((d.y * side - k) / d.x, y0).clamp(y0.min(y1), y0.max(y1));
                let cut = self.units(Pos::new(side, y));
                self.edge(at, cut);
                at = cut;
            }
        }
        let end = self.units(Pos::new(limited(x1), y1));
        self.edge(at, end);
    }

    fn edge(&mut self, from: [i32; 2], to: [i32; 2]) {
        let (from, to, direction) = if from[1] < to[1] {
            (from, to, 1)
        } else {
            (to, from, -1)
        };
        let ([x0, y0], [x1, y1]) = (from, to);
        let width = (self.clip.right - self.clip.left) * ONE;
        if y0 == y1
            || y1 <= self.clip.top * ONE
            || y0 >= self.clip.bottom * ONE
            || x0.min(x1) >= width
        {
            return;
        }
        // To the left of the visible part only the height matters.
        let (x0, x1) = if x0.max(x1) <= 0 { (0, 0) } else { (x0, x1) };
        self.edges.push(Edge {
            y0,
            y1,
            x0,
            x1,
            direction,
            next: NONE,
        });
    }

    /// Computes the coverage of the outlines added since `begin`.
    pub fn finish(&mut self, rule: FillRule, sink: &mut dyn Sink) {
        let clip = self.clip;
        if self.edges.is_empty() || clip.is_empty() {
            return;
        }
        let (mut top, mut bottom) = (i32::MAX, i32::MIN);
        for e in &self.edges {
            top = top.min(e.y0);
            bottom = bottom.max(e.y1);
        }
        let top = (top >> 8).max(clip.top);
        let bottom = ((bottom + ONE - 1) >> 8).min(clip.bottom);
        self.rows.clear();
        self.rows.resize((bottom - top) as usize, NONE);
        for (i, e) in self.edges.iter_mut().enumerate() {
            let row = &mut self.rows[((e.y0 >> 8).max(top) - top) as usize];
            e.next = *row;
            *row = i as u32;
        }
        let width = clip.width();
        if self.cells.len() < width {
            self.cells.resize(width, Cell::default());
            self.touched.resize(width.div_ceil(64), 0);
            self.bytes.resize(width, 0);
        }
        self.active.clear();
        let mut y = top;
        while y < bottom {
            let has_ends = self.enter(y, self.rows[(y - top) as usize]);
            let first_free = (y + 1 - top) as usize;
            if self.active.is_empty() && !has_ends {
                let skip = self.rows[first_free..].iter().take_while(|r| **r == NONE);
                y += 1 + skip.count() as i32;
                continue;
            }
            let end = if has_ends {
                y + 1
            } else {
                self.unchanged_until(y, bottom)
            };
            let skip = self.rows[first_free..(end - top) as usize]
                .iter()
                .take_while(|r| **r == NONE);
            let end = y + 1 + skip.count() as i32;
            self.add_row(y, end);
            let bytes = self.sweep(width as i32, rule);
            if !self.runs.is_empty() {
                sink.rows(y, end, &self.runs, &self.bytes[..bytes]);
            }
            y = end;
        }
        // Few shapes are that large.
        self.edges.clear();
        self.edges.shrink_to(KEPT);
        self.active.clear();
        self.active.shrink_to(KEPT);
    }

    /// Activates the edges that start in a row, or above it if it is the first visible one. Those that also end in it are
    /// added to the cells at once. Returns whether there were any.
    fn enter(&mut self, y: i32, mut first: u32) -> bool {
        let row = y * ONE;
        let mut has_ends = false;
        while first != NONE {
            let edge = self.edges[first as usize];
            first = edge.next;
            if edge.y0 >= row && edge.y1 <= row + ONE {
                add_line(
                    &mut self.cells,
                    &mut self.touched,
                    self.clip.width() as i32,
                    [edge.x0, edge.y0 - row],
                    [edge.x1, edge.y1 - row],
                    edge.direction,
                );
                has_ends = true;
                continue;
            }
            let (dx, dy) = (
                i64::from(edge.x1) - i64::from(edge.x0),
                i64::from(edge.y1) - i64::from(edge.y0),
            );
            // Every x is computed as the start plus a rounded-down fraction of the whole line, by keeping remainders.
            let at = |rows: i64| divide(rows * dx, dy);
            let (step, rest) = if edge.x0 != edge.x1 && edge.y1 > row + ONE {
                at(ONE.into())
            } else {
                (0, 0)
            };
            // Up to the first row boundary at or after the start; `add_row` deals with the part before it.
            let (moved, error) = if edge.y0 < row {
                at(i64::from(row) - i64::from(edge.y0))
            } else {
                (0, 0)
            };
            self.active.push(Active {
                x: edge.x0 + moved as i32,
                step: step as i32,
                rest,
                error,
                edge,
            });
        }
        has_ends
    }

    /// The end of the rows from `y` on in which every active edge is vertical and passes through whole rows.
    fn unchanged_until(&self, y: i32, bottom: i32) -> i32 {
        let mut end = bottom;
        for a in &self.active {
            let e = &a.edge;
            if e.x0 != e.x1 || e.y0 > y * ONE || e.y1 < (y + 1) * ONE {
                return y + 1;
            }
            end = end.min(e.y1 >> 8);
        }
        end
    }

    /// Adds the active edges' part in row `y` to the cells, and moves them on to row `end`.
    fn add_row(&mut self, y: i32, end: i32) {
        let row = y * ONE;
        let mut i = 0;
        while i < self.active.len() {
            let a = &mut self.active[i];
            let e = a.edge;
            let (y0, y1) = ((e.y0 - row).max(0), (e.y1 - row).min(ONE));
            let x0 = a.x;
            if e.y1 - row <= ONE {
                a.x = e.x1;
            } else if e.x0 != e.x1 {
                if y0 > 0 {
                    // The first boundary is less than a row away.
                    let dy = i64::from(e.y1) - i64::from(e.y0);
                    let part = i64::from(ONE - y0) * (i64::from(e.x1) - i64::from(e.x0));
                    let (moved, error) = divide(part, dy);
                    a.x = e.x0 + moved as i32;
                    a.error = error;
                } else {
                    a.x += a.step;
                    a.error += a.rest;
                    let dy = i64::from(e.y1) - i64::from(e.y0);
                    if a.error >= dy {
                        a.error -= dy;
                        a.x += 1;
                    }
                }
            }
            let x1 = a.x;
            add_line(
                &mut self.cells,
                &mut self.touched,
                self.clip.width() as i32,
                [x0, y0],
                [x1, y1],
                e.direction,
            );
            if e.y1 <= end * ONE {
                self.active.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Turns the cells of a row into runs and clears them. Returns the number of bytes.
    fn sweep(&mut self, width: i32, rule: FillRule) -> usize {
        self.runs.clear();
        let mut row = Row {
            runs: &mut self.runs,
            bytes: &mut self.bytes,
            left: self.clip.left,
            len: 0,
            first: 0,
        };
        // Height crossed so far, and the first pixel that isn't in the row yet.
        let (mut height, mut x) = (0_i32, 0);
        let words = (width as usize).div_ceil(64);
        for (w, word) in self.touched[..words].iter_mut().enumerate() {
            let mut bits = std::mem::take(word);
            while bits != 0 {
                let at = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let cell = std::mem::take(&mut self.cells[at]);
                let at = at as i32;
                if at > x {
                    row.even(x, at, coverage(height.wrapping_mul(2 * ONE), rule));
                    x = at;
                }
                height = height.wrapping_add(cell.height);
                // Without an area the lines are exactly between two pixels, and this one is like those that follow.
                if cell.area != 0 {
                    let area = height.wrapping_mul(2 * ONE).wrapping_sub(cell.area);
                    row.byte(coverage(area, rule));
                    x += 1;
                }
            }
        }
        if height != 0 && x < width {
            row.even(x, width, coverage(height.wrapping_mul(2 * ONE), rule));
            x = width;
        }
        row.close(x);
        row.len
    }
}

impl Outline for Raster {
    fn start(&mut self, p: Pos) {
        self.start = self.place(p);
        self.last = self.start;
    }

    fn line(&mut self, p: Pos, _smooth: bool) {
        let to = self.place(p);
        self.go(to);
    }

    fn end(&mut self, _closed: bool) {
        self.go(self.start);
    }

    fn is_hidden(&self, a: Pos, b: Pos, off: f64) -> bool {
        is_beside(&self.clip, self.m.apply(a), self.m.apply(b), off + 1.0)
    }
}

/// Whether everything within a distance from a line is above, below, to the left or to the right of an area. Otherwise it
/// may still be outside.
pub(crate) fn is_beside(area: &IRect, a: Pos, b: Pos, distance: f64) -> bool {
    a.x.max(b.x) + distance < f64::from(area.left)
        || a.x.min(b.x) - distance > f64::from(area.right)
        || a.y.max(b.y) + distance < f64::from(area.top)
        || a.y.min(b.y) - distance > f64::from(area.bottom)
}

/// Quotient, rounded down, and remainder for a positive `b`.
#[inline]
fn divide(a: i64, b: i64) -> (i64, i64) {
    // Dividing smaller numbers is much faster on many processors, and these nearly always are small.
    match (i32::try_from(a), i32::try_from(b)) {
        (Ok(a), Ok(b)) => (a.div_euclid(b).into(), a.rem_euclid(b).into()),
        _ => (a.div_euclid(b), a.rem_euclid(b)),
    }
}

/// The runs of a row, put together from left to right.
struct Row<'a> {
    runs: &'a mut Vec<Run>,
    bytes: &'a mut [u8],
    /// Where pixels are counted from.
    left: i32,
    /// Number of bytes so far.
    len: usize,
    /// The first of those that aren't in a run yet. They are for the last pixels.
    first: usize,
}

impl Row<'_> {
    /// Appends a pixel.
    #[inline]
    fn byte(&mut self, cover: u8) {
        self.bytes[self.len] = cover;
        self.len += 1;
    }

    /// Makes a run of the last bytes, which end before `x`.
    #[inline]
    fn close(&mut self, x: i32) {
        if self.len > self.first {
            let x1 = self.left + x;
            self.runs.push(Run {
                x0: x1 - (self.len - self.first) as i32,
                x1,
                cover: Cover::Bytes(self.first as u32),
            });
            self.first = self.len;
        }
    }

    /// Appends pixels with the same coverage.
    #[inline]
    fn even(&mut self, x0: i32, x1: i32, cover: u8) {
        if cover != 0 && x1 - x0 < SHORT && self.len > self.first {
            for _ in x0..x1 {
                self.byte(cover);
            }
            return;
        }
        self.close(x0);
        if cover == 0 {
            return;
        }
        let (x0, x1) = (self.left + x0, self.left + x1);
        let cover = Cover::Even(cover);
        match self.runs.last_mut() {
            Some(run) if run.x1 == x0 && run.cover == cover => run.x1 = x1,
            _ => self.runs.push(Run { x0, x1, cover }),
        }
    }
}

/// From an area, positive or negative and possibly counted several times, to `0..=255`.
#[inline]
fn coverage(area: i32, rule: FillRule) -> u8 {
    let area = match rule {
        FillRule::NonZero => area.unsigned_abs().min(FULL as u32),
        FillRule::EvenOdd => {
            // Up for the first time around, down for the second, and so on.
            let area = area as u32 & (2 * FULL as u32 - 1);
            area.min(2 * FULL as u32 - area)
        }
    };
    ((area * 255 + FULL as u32 / 2) / FULL as u32) as u8
}

/// Adds a line within one row, `y` in `0..=256`, to the cells it passes.
#[inline(always)]
fn add_line(
    cells: &mut [Cell],
    touched: &mut [u64],
    width: i32,
    from: [i32; 2],
    to: [i32; 2],
    direction: i32,
) {
    let mut add = |column: i32, height: i32, area: i32| {
        if height != 0 {
            let cell = &mut cells[column as usize];
            cell.height = cell.height.wrapping_add(height * direction);
            cell.area = cell.area.wrapping_add(area * direction);
            touched[column as usize / 64] |= 1 << (column % 64);
        }
    };
    let ([x0, y0], [x1, y1]) = (from, to);
    let (c0, c1) = (x0 >> 8, x1 >> 8);
    if c0 == c1 {
        if c0 >= width {
        } else if c0 < 0 {
            add(0, y1 - y0, 0);
        } else {
            add(c0, y1 - y0, (y1 - y0) * ((x0 & 255) + (x1 & 255)));
        }
        return;
    }
    // From left to right; the sign of the heights then tells whether that is up or down.
    let ([x0, y0], [x1, y1]) = if x0 < x1 { (from, to) } else { (to, from) };
    let sign = if from == [x0, y0] { 1 } else { -1 };
    let (c0, c1) = (x0 >> 8, x1 >> 8);
    let (dx, dy) = (i64::from(x1) - i64::from(x0), i64::from(y1 - y0));
    // Heights at the boundaries between cells, computed like the x at the boundaries between rows.
    let at = |x: i32| {
        let (height, error) = divide((i64::from(x) - i64::from(x0)) * dy, dx);
        (height as i32, error)
    };
    let (mut column, mut enter, mut y) = (c0, x0 & 255, y0);
    if c0 < 0 {
        if x1 <= 0 {
            return add(0, sign * (y1 - y0), 0);
        }
        let (height, _) = at(0);
        add(0, sign * height, 0);
        y = y0 + height;
        (column, enter) = (0, 0);
    }
    if column >= width {
        return;
    }
    let limit = c1.min(width);
    if column < limit {
        let (height, mut error) = at((column + 1) * ONE);
        let next = y0 + height;
        add(column, sign * (next - y), sign * (next - y) * (enter + ONE));
        y = next;
        column += 1;
        enter = 0;
        let (step, rest) = divide(256 * dy, dx);
        let step = step as i32;
        while column < limit {
            let mut part = step;
            error += rest;
            if error >= dx {
                error -= dx;
                part += 1;
            }
            add(column, sign * part, sign * part * ONE);
            y += part;
            column += 1;
        }
    }
    if column < width {
        let part = sign * (y1 - y);
        add(column, part, part * (enter + (x1 & 255)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Point, Rect};
    use crate::path::Path;
    use crate::test_util::Random;

    /// Coverage as a picture, checking what sinks may rely on.
    pub(crate) struct Picture {
        pub area: IRect,
        pub bytes: Vec<u8>,
        last: i32,
    }

    impl Picture {
        pub fn new(area: IRect) -> Self {
            Self {
                area,
                bytes: vec![0; area.width() * area.height()],
                last: i32::MIN,
            }
        }

        fn get(&self, x: i32, y: i32) -> u8 {
            let width = self.area.width() as i32;
            self.bytes[((y - self.area.top) * width + x - self.area.left) as usize]
        }
    }

    impl Sink for Picture {
        fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
            assert!(y0 < y1 && y0 >= self.last && y0 >= self.area.top && y1 <= self.area.bottom);
            self.last = y1;
            let mut x = self.area.left;
            for run in runs {
                assert!(run.x0 >= x && run.x0 < run.x1 && run.x1 <= self.area.right);
                x = run.x1;
                for y in y0..y1 {
                    for x in run.x0..run.x1 {
                        let v = match run.cover {
                            Cover::Even(v) => v,
                            Cover::Bytes(at) => bytes[at as usize + (x - run.x0) as usize],
                        };
                        let i = (y - self.area.top) as usize * self.area.width()
                            + (x - self.area.left) as usize;
                        self.bytes[i] = v;
                    }
                }
            }
        }
    }

    fn draw(path: &Path, clip: IRect, rule: FillRule) -> Picture {
        let mut raster = Raster::default();
        let mut picture = Picture::new(clip);
        // The second time finds the memory used by the first.
        for _ in 0..2 {
            picture = Picture::new(clip);
            raster.begin(clip, &Affine::IDENTITY);
            path.flatten(&Map::new(&Affine::IDENTITY), &mut raster);
            raster.finish(rule, &mut picture);
        }
        picture
    }

    fn polygon(points: &[(f32, f32)]) -> Path {
        let mut path = Path::new();
        for (i, &(x, y)) in points.iter().enumerate() {
            let p = Point::new(x, y);
            if i == 0 {
                path.move_to(p)
            } else {
                path.line_to(p)
            }
        }
        path.close();
        path
    }

    #[test]
    fn rectangles_cover_exactly() {
        let mut path = Path::new();
        path.rect(Rect::new(1.25, 2.0, 3.5, 2.75));
        let p = draw(&path, IRect::new(0, 0, 8, 8), FillRule::NonZero);
        let row = |y| (0..8).map(|x| p.get(x, y)).collect::<Vec<_>>();
        assert_eq!(row(1), [0; 8]);
        assert_eq!(row(2), [0, 191, 255, 255, 191, 0, 0, 0]);
        assert_eq!(row(3), row(2));
        assert_eq!(row(4), [0, 143, 191, 191, 143, 0, 0, 0]);
        assert_eq!(row(5), [0; 8]);
    }

    #[test]
    fn whole_pixels_have_no_partial_coverage() {
        struct Whole(usize);
        impl Sink for Whole {
            fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], _: &[u8]) {
                assert_eq!((y0, y1), (3, 90));
                assert_eq!(
                    runs,
                    [Run {
                        x0: 2,
                        x1: 70,
                        cover: Cover::Even(255)
                    }]
                );
                self.0 += 1;
            }
        }
        let mut raster = Raster::default();
        raster.begin(IRect::new(0, 0, 100, 100), &Affine::IDENTITY);
        let mut path = Path::new();
        path.rect(Rect::new(2.0, 3.0, 68.0, 87.0));
        path.flatten(&Map::new(&Affine::IDENTITY), &mut raster);
        let mut sink = Whole(0);
        raster.finish(FillRule::NonZero, &mut sink);
        assert_eq!(sink.0, 1);
    }

    #[test]
    fn rules_for_crossings() {
        // A square around a square, both clockwise.
        let mut path = Path::new();
        path.rect(Rect::new(0.0, 0.0, 9.0, 9.0));
        path.rect(Rect::new(3.0, 3.0, 3.0, 3.0));
        let clip = IRect::new(0, 0, 9, 9);
        assert_eq!(draw(&path, clip, FillRule::NonZero).get(4, 4), 255);
        assert_eq!(draw(&path, clip, FillRule::EvenOdd).get(4, 4), 0);
        assert_eq!(draw(&path, clip, FillRule::EvenOdd).get(1, 4), 255);
        // Three times around is inside again.
        path.rect(Rect::new(4.0, 4.0, 1.0, 1.0));
        assert_eq!(draw(&path, clip, FillRule::EvenOdd).get(4, 4), 255);
    }

    /// Area of a polygon within a pixel, by cutting it off at the four sides.
    fn cut_area(points: &[(f64, f64)], x: f64, y: f64) -> f64 {
        let mut points = points.to_vec();
        for side in 0..4 {
            let distance = |p: (f64, f64)| match side {
                0 => p.0 - x,
                1 => x + 1.0 - p.0,
                2 => p.1 - y,
                _ => y + 1.0 - p.1,
            };
            let mut next = Vec::new();
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                let (da, db) = (distance(a), distance(b));
                if da >= 0.0 {
                    next.push(a);
                }
                if (da < 0.0) != (db < 0.0) {
                    let t = da / (da - db);
                    next.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                }
            }
            points = next;
        }
        let sum: f64 = (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                a.0 * b.1 - a.1 * b.0
            })
            .sum();
        sum.abs() / 2.0
    }

    #[test]
    fn triangles_match_their_area() {
        let mut random = Random::new(1);
        for round in 0..200 {
            let size = [3.0, 12.0, 60.0][round % 3];
            let points: [(f32, f32); 3] = std::array::from_fn(|_| {
                // Representable in 1/256 pixel, so that rounding doesn't matter.
                let mut c = || (random.range(-size, 12.0 + size) * 256.0).round() / 256.0;
                (c(), c())
            });
            let picture = draw(
                &polygon(&points),
                IRect::new(0, 0, 12, 12),
                FillRule::NonZero,
            );
            let exact = points.map(|(x, y)| (f64::from(x), f64::from(y)));
            for y in 0..12 {
                for x in 0..12 {
                    let area = cut_area(&exact, x.into(), y.into());
                    let off = area * 255.0 - f64::from(picture.get(x, y));
                    assert!(off.abs() < 2.2, "{points:?} {x} {y}: {area} {off}");
                }
            }
        }
    }

    /// Shapes with straight, slanted and curved outlines, some far outside.
    fn random_path(random: &mut Random) -> Path {
        let mut path = Path::new();
        for _ in 0..1 + random.below(4) {
            let mut p = || Point::new(random.range(-20.0, 90.0), random.range(-20.0, 90.0));
            path.move_to(p());
            for _ in 0..3 {
                path.line_to(p());
                path.quad_to(p(), p());
                path.cubic_to(p(), p(), p());
            }
            let r = Rect::new(
                random.range(-9.0, 60.0),
                random.range(-9.0, 60.0),
                20.0,
                30.0,
            );
            path.rect(r);
        }
        path
    }

    #[test]
    fn parts_equal_the_whole() {
        let mut random = Random::new(2);
        let whole = IRect::new(-10, -10, 90, 90);
        for _ in 0..60 {
            let path = random_path(&mut random);
            for rule in [FillRule::NonZero, FillRule::EvenOdd] {
                let picture = draw(&path, whole, rule);
                let part = IRect::new(
                    random.below(80) as i32 - 10,
                    random.below(80) as i32 - 10,
                    1 + random.below(70) as i32,
                    1 + random.below(70) as i32,
                )
                .intersect(&whole);
                let small = draw(&path, part, rule);
                for y in part.top..part.bottom {
                    for x in part.left..part.right {
                        assert_eq!(small.get(x, y), picture.get(x, y), "{x} {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn order_and_direction_do_not_matter() {
        let mut random = Random::new(3);
        let clip = IRect::new(0, 0, 40, 40);
        for _ in 0..50 {
            let mut points: Vec<(f32, f32)> = (0..7)
                .map(|_| (random.range(-5.0, 45.0), random.range(-5.0, 45.0)))
                .collect();
            let a = draw(&polygon(&points), clip, FillRule::NonZero);
            points.rotate_left(3);
            let b = draw(&polygon(&points), clip, FillRule::NonZero);
            points.reverse();
            let c = draw(&polygon(&points), clip, FillRule::NonZero);
            assert!(a.bytes == b.bytes && a.bytes == c.bytes);
        }
    }

    #[test]
    fn neighbors_share_edges_without_gaps() {
        // Two triangles that together are a rectangle: along the diagonal their coverage adds up to one.
        let mut random = Random::new(4);
        for _ in 0..100 {
            let (w, h) = (
                random.range(1.0, 30.0).round(),
                random.range(1.0, 30.0).round(),
            );
            let clip = IRect::new(0, 0, w as i32, h as i32);
            let a = polygon(&[(0.0, 0.0), (w, 0.0), (0.0, h)]);
            let b = polygon(&[(w, 0.0), (w, h), (0.0, h)]);
            let (a, b) = (
                draw(&a, clip, FillRule::NonZero),
                draw(&b, clip, FillRule::NonZero),
            );
            for (a, b) in a.bytes.iter().zip(&b.bytes) {
                assert!((255..=256).contains(&(u32::from(*a) + u32::from(*b))));
            }
        }
    }

    #[test]
    fn extreme_coordinates() {
        let clip = IRect::new(0, 0, 20, 20);
        for v in [1e6, 1e12, f32::MAX] {
            let path = polygon(&[(-v, -v), (v, -v), (v, v), (-v, v)]);
            let picture = draw(&path, clip, FillRule::NonZero);
            assert!(picture.bytes.iter().all(|&c| c == 255));
        }
        // Whatever these mean, they must not stop the program.
        for v in [1e6, f32::MAX, f32::INFINITY] {
            draw(
                &polygon(&[(0.0, 0.0), (v, 3.0), (-v, 9.0)]),
                clip,
                FillRule::NonZero,
            );
        }
        let path = polygon(&[(f32::NAN, 0.0), (5.0, f32::NAN), (3.0, 9.0)]);
        draw(&path, clip, FillRule::NonZero);
        draw(&path, IRect::EMPTY, FillRule::NonZero);
        draw(&Path::new(), clip, FillRule::NonZero);
    }
}
