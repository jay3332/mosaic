//! Combining coverage: clips, and shapes cut out of others.

use std::rc::Rc;

use crate::geom::IRect;
use crate::kernels::{Kernels, div255};
use crate::raster::{Cover, Run, Sink};

/// The coverage of a row.
#[derive(Clone, Copy)]
pub(crate) struct Row<'a> {
    pub runs: &'a [Run],
    pub bytes: &'a [u8],
}

/// A row being put together.
#[derive(Default)]
pub(crate) struct RowBuf {
    pub runs: Vec<Run>,
    pub bytes: Vec<u8>,
}

impl RowBuf {
    pub fn clear(&mut self) {
        self.runs.clear();
        self.bytes.clear();
    }

    pub fn row(&self) -> Row<'_> {
        Row {
            runs: &self.runs,
            bytes: &self.bytes,
        }
    }

    /// Adds pixels with the same coverage.
    pub fn even(&mut self, x0: i32, x1: i32, cover: u8) {
        if x0 < x1 && cover != 0 {
            let cover = Cover::Even(cover);
            self.runs.push(Run { x0, x1, cover });
        }
    }

    /// Adds pixels and returns their bytes, which are zero.
    pub fn bytes(&mut self, x0: i32, x1: i32) -> &mut [u8] {
        let at = self.bytes.len();
        if x0 < x1 {
            let cover = Cover::Bytes(at as u32);
            self.runs.push(Run { x0, x1, cover });
            self.bytes.resize(at + (x1 - x0) as usize, 0);
        }
        &mut self.bytes[at..]
    }

    /// Adds the part of `run` from `x0` to `x1`, multiplied by that part of `by`, or by what `by` leaves uncovered.
    fn product(&mut self, k: &Kernels, x: (i32, i32), a: Part, by: Part, invert: bool) {
        let (x0, x1) = x;
        if x0 >= x1 {
            return;
        }
        let value = |v: u8| if invert { 255 - v } else { v };
        match (a.slice(x0, x1), by.slice(x0, x1)) {
            (Err(a), Err(b)) => {
                let v = div255(u32::from(a) * u32::from(value(b))) as u8;
                self.even(x0, x1, v);
            }
            (Ok(a), Err(b)) => {
                let v = value(b);
                if v != 0 {
                    let out = self.bytes(x0, x1);
                    out.copy_from_slice(a);
                    if v != 255 {
                        k.mask_scale(out, v);
                    }
                }
            }
            (a, Ok(b)) => {
                if a == Err(0) {
                    return;
                }
                let out = self.bytes(x0, x1);
                out.copy_from_slice(b);
                if invert {
                    out.iter_mut().for_each(|v| *v = !*v);
                }
                match a {
                    Ok(a) => k.mask_mul(out, a),
                    Err(255) => {}
                    Err(v) => k.mask_scale(out, v),
                }
            }
        }
    }

    /// Adds what two rows both cover: the product of their coverage.
    pub fn intersect(&mut self, k: &Kernels, a: Row, b: Row) {
        let mut first = 0;
        for run in a.runs {
            while first < b.runs.len() && b.runs[first].x1 <= run.x0 {
                first += 1;
            }
            for by in &b.runs[first..] {
                if by.x0 >= run.x1 {
                    break;
                }
                let x = (run.x0.max(by.x0), run.x1.min(by.x1));
                self.product(k, x, Part(run, a.bytes), Part(by, b.bytes), false);
            }
        }
    }

    /// Adds what `a` covers and `b` does not.
    pub fn subtract(&mut self, k: &Kernels, a: Row, b: Row) {
        let mut first = 0;
        for run in a.runs {
            while first < b.runs.len() && b.runs[first].x1 <= run.x0 {
                first += 1;
            }
            let mut x = run.x0;
            let part = Part(run, a.bytes);
            let nothing = Part(&NOTHING, &[]);
            for by in &b.runs[first..] {
                if by.x0 >= run.x1 {
                    break;
                }
                self.product(k, (x, by.x0), part, nothing, true);
                let to = by.x1.min(run.x1);
                let from = by.x0.max(run.x0);
                self.product(k, (from, to), part, Part(by, b.bytes), true);
                x = to;
            }
            self.product(k, (x, run.x1), part, nothing, true);
        }
    }
}

const NOTHING: Run = Run {
    x0: i32::MIN,
    x1: i32::MAX,
    cover: Cover::Even(0),
};

/// A run with the bytes it refers to.
#[derive(Clone, Copy)]
struct Part<'a>(&'a Run, &'a [u8]);

impl<'a> Part<'a> {
    /// The bytes of some of its pixels, or the coverage they share.
    fn slice(&self, x0: i32, x1: i32) -> Result<&'a [u8], u8> {
        match self.0.cover {
            Cover::Even(v) => Err(v),
            Cover::Bytes(at) => {
                let from = at as usize + (x0 - self.0.x0) as usize;
                Ok(&self.1[from..from + (x1 - x0) as usize])
            }
        }
    }
}

/// Rows with the same runs.
#[derive(Clone, Copy)]
struct Block {
    y0: i32,
    y1: i32,
    first: u32,
    last: u32,
}

/// The coverage of a shape, stored in little space: long runs of equal pixels and equal rows take no more than short
/// ones.
#[derive(Default)]
pub(crate) struct Mask {
    blocks: Vec<Block>,
    runs: Vec<Run>,
    bytes: Vec<u8>,
}

impl Mask {
    pub fn clear(&mut self) {
        self.blocks.clear();
        self.runs.clear();
        self.bytes.clear();
    }

    fn push(&mut self, y0: i32, y1: i32, row: Row) {
        let first = self.runs.len() as u32;
        let shift = self.bytes.len() as u32;
        self.bytes.extend_from_slice(row.bytes);
        self.runs.extend(row.runs.iter().map(|r| Run {
            cover: match r.cover {
                Cover::Bytes(at) => Cover::Bytes(at + shift),
                even => even,
            },
            ..*r
        }));
        self.blocks.push(Block {
            y0,
            y1,
            first,
            last: self.runs.len() as u32,
        });
    }

    /// Calls `each` for the blocks of rows between `y0` and `y1`, including empty ones: first row, last row, coverage.
    pub fn rows(&self, y0: i32, y1: i32, mut each: impl FnMut(i32, i32, Row)) {
        let from = self.blocks.partition_point(|b| b.y1 <= y0);
        let mut y = y0;
        let none = Row {
            runs: &[],
            bytes: &[],
        };
        for b in &self.blocks[from..] {
            if b.y0 >= y1 {
                break;
            }
            if b.y0 > y {
                each(y, b.y0, none);
            }
            let row = Row {
                runs: &self.runs[b.first as usize..b.last as usize],
                bytes: &self.bytes,
            };
            each(b.y0.max(y0), b.y1.min(y1), row);
            y = b.y1;
        }
        if y < y1 {
            each(y, y1, none);
        }
    }

    /// The smallest rectangle around everything covered.
    fn bounds(&self) -> IRect {
        let mut out = IRect::EMPTY;
        for b in &self.blocks {
            let runs = &self.runs[b.first as usize..b.last as usize];
            if let (Some(a), Some(z)) = (runs.first(), runs.last()) {
                out = out.union(&IRect {
                    left: a.x0,
                    top: b.y0,
                    right: z.x1,
                    bottom: b.y1,
                });
            }
        }
        out
    }

    /// A large rectangle that is fully covered.
    fn solid(&self) -> IRect {
        let (mut out, mut most) = (IRect::EMPTY, 0);
        for b in &self.blocks {
            for run in &self.runs[b.first as usize..b.last as usize] {
                let area = i64::from(run.x1 - run.x0) * i64::from(b.y1 - b.y0);
                if run.cover == Cover::Even(255) && area > most {
                    most = area;
                    out = IRect {
                        left: run.x0,
                        top: b.y0,
                        right: run.x1,
                        bottom: b.y1,
                    };
                }
            }
        }
        out
    }
}

impl Sink for Mask {
    fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
        self.push(y0, y1, Row { runs, bytes });
    }
}

/// Where painting has an effect.
#[derive(Clone)]
pub(crate) struct Clip {
    /// Nothing outside is painted.
    pub bounds: IRect,
    /// What the bounds would be if shapes covered the whole rectangle around them. When only a part of a picture is
    /// painted, `bounds` can get smaller than that part of the bounds for the whole picture; this doesn't.
    pub outer: IRect,
    shape: Option<Rc<Shape>>,
}

struct Shape {
    mask: Mask,
    /// Painting inside this rectangle needs no mask.
    solid: IRect,
}

impl Clip {
    /// A rectangle.
    pub fn rect(bounds: IRect) -> Self {
        Self {
            bounds,
            outer: bounds,
            shape: None,
        }
    }

    /// The mask for painting inside `area`, if one is needed.
    pub fn mask(&self, area: &IRect) -> Option<&Mask> {
        let shape = self.shape.as_ref()?;
        (!shape.solid.contains(area)).then_some(&shape.mask)
    }

    /// Reduces the clip to a rectangle.
    pub fn intersect_rect(&mut self, r: &IRect) {
        self.bounds = self.bounds.intersect(r);
        self.outer = self.outer.intersect(r);
    }

    /// Reduces the clip to a shape. `draw` passes its coverage within the bounds to a sink.
    pub fn intersect_shape(&mut self, k: &Kernels, draw: impl FnOnce(IRect, &mut dyn Sink)) {
        let mut mask = Mask::default();
        match self.mask(&self.bounds) {
            None => draw(self.bounds, &mut mask),
            Some(outer) => draw(
                self.bounds,
                &mut Clipped {
                    k,
                    mask: outer,
                    invert: false,
                    row: RowBuf::default(),
                    out: &mut mask,
                },
            ),
        }
        self.bounds = mask.bounds();
        let solid = mask.solid();
        self.shape = (!solid.contains(&self.bounds)).then(|| Rc::new(Shape { mask, solid }));
    }
}

/// Passes on the part of what it receives that is inside a mask, or outside if `invert`.
pub(crate) struct Clipped<'a> {
    pub k: &'a Kernels,
    pub mask: &'a Mask,
    pub invert: bool,
    pub row: RowBuf,
    pub out: &'a mut dyn Sink,
}

impl Sink for Clipped<'_> {
    fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
        let Self {
            k,
            mask,
            invert,
            row,
            out,
        } = self;
        mask.rows(y0, y1, |y0, y1, by| {
            row.clear();
            if *invert {
                row.subtract(k, Row { runs, bytes }, by);
            } else {
                row.intersect(k, Row { runs, bytes }, by);
            }
            if !row.runs.is_empty() {
                out.rows(y0, y1, &row.runs, &row.bytes);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    const WIDTH: i32 = 60;

    fn random_row(random: &mut Random) -> RowBuf {
        let mut row = RowBuf::default();
        let mut x = random.below(20) as i32;
        while x < WIDTH {
            let end = (x + 1 + random.below(20) as i32).min(WIDTH);
            match random.below(4) {
                0 => row.even(x, end, 255),
                1 => row.even(x, end, random.next() as u8),
                2 => row.bytes(x, end).fill_with(|| random.next() as u8),
                _ => {}
            }
            x = end;
        }
        row
    }

    fn pixels(row: Row) -> Vec<u8> {
        let mut out = vec![0; WIDTH as usize];
        let mut last = 0;
        for run in row.runs {
            assert!(run.x0 >= last && run.x0 < run.x1);
            last = run.x1;
            for x in run.x0..run.x1 {
                out[x as usize] = match run.cover {
                    Cover::Even(v) => v,
                    Cover::Bytes(at) => row.bytes[at as usize + (x - run.x0) as usize],
                };
            }
        }
        out
    }

    #[test]
    fn rows_combine_pixel_by_pixel() {
        let mut random = Random::new(1);
        let k = Kernels::best();
        for _ in 0..2000 {
            let (a, b) = (random_row(&mut random), random_row(&mut random));
            let (pa, pb) = (pixels(a.row()), pixels(b.row()));
            let product = |a: u8, b: u8| div255(u32::from(a) * u32::from(b)) as u8;
            let mut out = RowBuf::default();
            out.intersect(k, a.row(), b.row());
            let expected: Vec<u8> = pa.iter().zip(&pb).map(|(&a, &b)| product(a, b)).collect();
            assert_eq!(pixels(out.row()), expected);
            out.clear();
            out.subtract(k, a.row(), b.row());
            let expected: Vec<u8> = pa.iter().zip(&pb).map(|(&a, &b)| product(a, !b)).collect();
            assert_eq!(pixels(out.row()), expected);
        }
    }

    #[test]
    fn masks_give_back_rows() {
        let mut random = Random::new(2);
        let mut mask = Mask::default();
        let mut expected = vec![vec![0; WIDTH as usize]; 100];
        let mut y = 0;
        while y < 90 {
            y += random.below(5) as usize;
            let row = random_row(&mut random);
            let end = y + 1 + random.below(4) as usize;
            mask.rows(y as i32, end as i32, |_, _, r| assert!(r.runs.is_empty()));
            Sink::rows(&mut mask, y as i32, end as i32, &row.runs, &row.bytes);
            expected[y..end].fill(pixels(row.row()));
            y = end;
        }
        for (from, to) in [(0, 100), (13, 14), (40, 77)] {
            let mut next = from;
            mask.rows(from, to, |y0, y1, row| {
                assert_eq!(y0, next);
                next = y1;
                let row = pixels(row);
                assert!((y0..y1).all(|y| expected[y as usize] == row));
            });
            assert_eq!(next, to);
        }
        let covered = |x: i32, y: i32| expected[y as usize][x as usize];
        let (bounds, solid) = (mask.bounds(), mask.solid());
        for y in 0..100 {
            for x in 0..WIDTH {
                let inside = |r: &IRect| r.contains(&IRect::new(x, y, 1, 1));
                assert!(inside(&bounds) || covered(x, y) == 0);
                assert!(!inside(&solid) || covered(x, y) == 255);
            }
        }
    }
}
