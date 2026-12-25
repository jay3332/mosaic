//! From outlines to how much of each pixel they cover.

use std::ops::Range;

use super::budget::Budget;
use super::path::Lines;
use super::values::{Point, Transform};
use crate::{Error, filled};

/// `a * b / 255`, rounded to nearest. With numbers of 16 bits, processors do more at once than with others.
#[inline]
pub(super) fn mul255(a: u8, b: u8) -> u8 {
    let t = u16::from(a) * u16::from(b) + 128;
    ((t + (t >> 8)) >> 8) as u8
}

/// How much of each pixel in a rectangle is covered. Nothing is covered outside.
#[derive(Default)]
pub(super) struct Mask {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    /// 255 for a pixel that is covered completely.
    pub data: Vec<u8>,
}

impl Mask {
    /// A mask for these pixels that covers nothing.
    pub fn new(area: Area, budget: &mut Budget) -> Result<Mask, Error> {
        if area.is_empty() {
            return Ok(Mask::default());
        }
        budget.take_memory(area.pixels() / 4)?;
        budget.spend(area.pixels() / 16)?;
        Ok(Mask {
            x: area.left,
            y: area.top,
            width: area.width(),
            height: area.height(),
            data: filled(area.width() * area.height(), 0)?,
        })
    }

    pub fn free(self, budget: &mut Budget) {
        budget.give_memory_back(self.data.len() as u64 / 4);
    }

    /// The part of row `y` from `x` on, up to its end. Empty outside.
    pub fn row(&self, x: usize, y: usize) -> &[u8] {
        let row = y.wrapping_sub(self.y);
        if row >= self.height || x < self.x {
            return &[];
        }
        &self.data[(row * self.width + (x - self.x).min(self.width))..(row + 1) * self.width]
    }

    /// The same part to change, for a row that is there.
    pub fn row_mut(&mut self, x: usize, y: usize) -> &mut [u8] {
        let row = (y - self.y) * self.width;
        &mut self.data[row + x - self.x..row + self.width]
    }

    /// Reduces values for the pixels from `x` on by what is covered here.
    pub fn reduce(&self, x: usize, y: usize, values: &mut [u8]) {
        // What is left of this mask and what is right of it.
        let outside = self.x.saturating_sub(x).min(values.len());
        let (before, values) = values.split_at_mut(outside);
        before.fill(0);
        let row = self.row(x.max(self.x), y);
        let (inside, after) = values.split_at_mut(row.len().min(values.len()));
        after.fill(0);
        for (v, covered) in inside.iter_mut().zip(row) {
            *v = mul255(*v, *covered);
        }
    }
}

/// Pixels from `left` to `right` and `top` to `bottom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl Area {
    /// The pixels that something with these bounds touches, inside of this area.
    pub fn around(&self, [left, top, right, bottom]: [f32; 4]) -> Area {
        // Numbers outside of the range of `usize` become its limits.
        let result = Area {
            left: self.left.max(left as usize),
            top: self.top.max(top as usize),
            right: self.right.min(right.ceil() as usize),
            bottom: self.bottom.min(bottom.ceil() as usize),
        };
        if result.is_empty() {
            Area {
                right: result.left,
                bottom: result.top,
                ..result
            }
        } else {
            result
        }
    }

    pub fn of(mask: &Mask) -> Area {
        Area {
            left: mask.x,
            top: mask.y,
            right: mask.x + mask.width,
            bottom: mask.y + mask.height,
        }
    }

    pub fn width(&self) -> usize {
        self.right - self.left
    }

    pub fn height(&self) -> usize {
        self.bottom - self.top
    }

    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    pub fn pixels(&self) -> u64 {
        if self.is_empty() {
            0
        } else {
            (self.width() * self.height()) as u64
        }
    }
}

/// The number of cells that are kept at once, unless the lines have more points or one row is longer. They fit into the
/// cache of a processor.
const CELLS: usize = 1 << 18;

/// How many pixels are looked at together, as most of them are the same as their neighbors.
pub(super) const RUN: usize = 16;

/// Finds how much of each pixel in an area is inside of lines, a number of rows at a time.
pub(super) struct Cells {
    area: Area,
    /// The rows that are there, counted from the top of the area.
    rows: Range<usize>,
    /// By how much the covered part changes from the pixel to the left. Each row has two more on the right, for what is
    /// outside.
    data: Vec<f32>,
    /// The first of the cells in each row that aren't 0, and the one after the last. All pixels outside are not covered,
    /// so rows with lines that go on to the right have no such end.
    changed: Vec<[usize; 2]>,
}

/// Gets the place in the picture and the coverage of pixels that are next to each other, and returns how many steps it
/// took.
pub(super) type Take<'t> = &'t mut dyn FnMut(usize, usize, &mut [u8]) -> u64;

const UNCHANGED: [usize; 2] = [usize::MAX, 0];

impl Cells {
    /// Cells for the first rows of an area that is not empty, and for all of them if there are many points. `data` can be
    /// what `free` returned, which saves some time.
    pub fn new(
        area: Area,
        points: usize,
        mut data: Vec<f32>,
        budget: &mut Budget,
    ) -> Result<Cells, Error> {
        let stride = area.width() + 2;
        // All lines are looked at again for the next rows. That must not take longer than the pixels do.
        let cells = CELLS.max(points.saturating_mul(4));
        let rows = (cells / stride).clamp(1, area.height());
        let len = stride * rows;
        if data.len() < len {
            budget.take_memory(Cells::memory(len))?;
            budget.spend(len as u64 / 4)?;
            data = filled(len, 0.0)?;
        }
        Ok(Cells {
            area,
            rows: 0..rows,
            data,
            changed: filled(rows, UNCHANGED)?,
        })
    }

    /// What cells take in units of colored pixels. A small number is always possible.
    fn memory(len: usize) -> u64 {
        len.saturating_sub(CELLS) as u64
    }

    /// Returns the cells for others, unless they are many.
    pub fn free(self, budget: &mut Budget) -> Vec<f32> {
        if self.data.len() <= CELLS {
            return self.data;
        }
        budget.give_memory_back(Cells::memory(self.data.len()));
        Vec::new()
    }

    /// Adds the inside of lines, which `transform` maps to pixels.
    pub fn add(
        &mut self,
        lines: &Lines,
        transform: &Transform,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.spend(3 * lines.points.len() as u64)?;
        let origin = [self.area.left as f32, self.area.top as f32];
        let place = |p: Point| {
            let p = transform.apply(p);
            [p[0] - origin[0], p[1] - origin[1]]
        };
        for (points, _) in lines.parts() {
            let Some(last) = points.last() else { continue };
            let mut from = place(*last);
            for &to in points {
                let to = place(to);
                self.line(from, to, budget)?;
                from = to;
            }
        }
        Ok(())
    }

    /// Adds the area to the right of a line. It counts as negative for lines that go up.
    fn line(&mut self, from: Point, to: Point, budget: &mut Budget) -> Result<(), Error> {
        let (sign, top, bottom) = if from[1] < to[1] {
            (1.0, from, to)
        } else {
            (-1.0, to, from)
        };
        let Range { start, end } = self.rows;
        if top[1] == bottom[1] || bottom[1] <= start as f32 || top[1] >= end as f32 {
            return Ok(());
        }
        let slope = (bottom[0] - top[0]) / (bottom[1] - top[1]);
        let stride = self.area.width() + 2;
        let last = (stride - 2) as f32;
        let first_row = top[1].max(start as f32) as usize;
        let end_row = (bottom[1].ceil() as usize).min(end);
        let rows = end_row.saturating_sub(first_row);
        // Flat lines change many cells of a row.
        budget.spend(rows as u64 * (10 + 3 * slope.abs().min(last) as u64))?;
        let cells = self.data.chunks_exact_mut(stride).zip(&mut self.changed);
        for (i, (cells, changed)) in cells.skip(first_row - start).take(rows).enumerate() {
            let row = first_row + i;
            let y0 = top[1].max(row as f32);
            let y1 = bottom[1].min((row + 1) as f32);
            let mut part = (y1 - y0) * sign;
            let x = |y: f32| top[0] + (y - top[1]) * slope;
            let (a, b) = (x(y0), x(y1));
            let (mut left, mut right) = (a.min(b), a.max(b));
            if left < 0.0 || right > last {
                // Where the line is further left, all pixels are to the right of it. Where it is further right, none are.
                let width = (right - left).max(1e-6);
                let before = (-left / width).clamp(0.0, 1.0);
                let after = ((right - last) / width).clamp(0.0, 1.0);
                cells[0] += part * before;
                part *= (1.0 - before - after).max(0.0);
                if right > last {
                    changed[1] = stride;
                }
                (left, right) = (left.clamp(0.0, last), right.clamp(0.0, last));
            }
            let first = left as usize;
            let start = left - first as f32;
            let end = right.ceil() as usize;
            changed[0] = changed[0].min(first);
            changed[1] = changed[1].max(end.max(first + 1) + 1);
            if end <= first + 1 {
                // Inside of one pixel, on average in the middle.
                let covered = part * (1.0 - (start + right - first as f32) * 0.5);
                cells[first] += covered;
                cells[first + 1] += part - covered;
                continue;
            }
            // By how much the area to the right grows per pixel.
            let step = part / (right - left);
            // Up to the end of the first pixel, and from the start of the last one, there is a triangle.
            let first_part = 0.5 * step * (1.0 - start) * (1.0 - start);
            cells[first] += first_part;
            let mut before = first_part;
            let mut total = step * (1.0 - start);
            for cell in &mut cells[first + 1..end - 1] {
                let covered = total + 0.5 * step;
                *cell += covered - before;
                before = covered;
                total += step;
            }
            let rest = right - (end - 1) as f32;
            let covered = part - 0.5 * step * rest * rest;
            cells[end - 1] += covered - before;
            cells[end] += part - covered;
        }
        Ok(())
    }

    /// Passes on how much of each pixel is covered, for all rows that are there, and goes on to the rows below. Leaves out
    /// pixels at both ends of a row that aren't covered.
    fn finish(&mut self, even_odd: bool, budget: &mut Budget, take: Take<'_>) -> Result<(), Error> {
        let width = self.area.width();
        let covered = |sum: f32| {
            let covered = if even_odd {
                let rest = sum.abs() % 2.0;
                rest.min(2.0 - rest)
            } else {
                sum.abs().min(1.0)
            };
            (covered * 255.0 + 0.5) as u8
        };
        let mut result = filled(width, 0)?;
        let rows = self.data.chunks_exact_mut(width + 2);
        for (y, (cells, changed)) in self.rows.clone().zip(rows.zip(&mut self.changed)) {
            let [first, end_of_changes] = std::mem::replace(changed, UNCHANGED);
            let end_of_row = end_of_changes.min(width);
            let mut sum = 0.0;
            let mut steps = 40;
            let mut x = first;
            while x < end_of_row {
                // Where nothing changes, everything is covered like the pixel before.
                let is_same = |run: &&[f32; RUN]| run.iter().fold(0, |a, v| a | v.to_bits()) == 0;
                let (runs, _) = cells[x..end_of_row].as_chunks();
                let end = x + RUN * runs.iter().take_while(is_same).count();
                result[x..end].fill(covered(sum));
                steps += (end - x) as u64 / 8 + RUN as u64;
                x = (end + RUN).min(end_of_row);
                for (v, change) in result[end..x].iter_mut().zip(&cells[end..x]) {
                    sum += change;
                    *v = covered(sum);
                }
            }
            if first < end_of_changes {
                cells[first..end_of_changes].fill(0.0);
            }
            if first < end_of_row {
                let result = &mut result[first..end_of_row];
                steps += take(self.area.left + first, self.area.top + y, result);
            }
            budget.spend(steps + (end_of_row.saturating_sub(first)) as u64 / 8)?;
        }
        self.rows = self.rows.end..(2 * self.rows.end - self.rows.start).min(self.area.height());
        Ok(())
    }

    /// Goes through all rows of the area. See `finish`.
    pub fn fill(
        &mut self,
        lines: &Lines,
        transform: &Transform,
        even_odd: bool,
        budget: &mut Budget,
        take: Take<'_>,
    ) -> Result<(), Error> {
        while !self.rows.is_empty() {
            self.add(lines, transform, budget)?;
            self.finish(even_odd, budget, take)?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::test_util::Random;

    const ALL: Area = Area {
        left: 0,
        top: 0,
        right: 12,
        bottom: 10,
    };

    /// The mask that `Cells` give.
    pub fn draw(lines: &Lines, even_odd: bool, area: Area) -> Mask {
        let budget = &mut Budget::small();
        let mut mask = Mask::new(area, budget).unwrap();
        let mut cells = Cells::new(area, lines.points.len(), Vec::new(), budget).unwrap();
        let mut take = |x, y, covered: &mut [u8]| {
            mask.row_mut(x, y)[..covered.len()].copy_from_slice(covered);
            0
        };
        cells
            .fill(lines, &Transform::IDENTITY, even_odd, budget, &mut take)
            .unwrap();
        mask
    }

    fn mask(polygons: &[&[Point]], even_odd: bool, area: Area) -> Mask {
        let mut lines = Lines::default();
        polygons.iter().for_each(|p| lines.push(p.iter().copied()));
        draw(&lines, even_odd, area)
    }

    #[test]
    fn rectangles_cover_their_area() {
        let rect = [[2.25, 1.5], [6.5, 1.5], [6.5, 3.0], [2.25, 3.0]];
        let result = mask(&[&rect], false, ALL);
        assert_eq!(
            result.data[12..24],
            [0, 0, 96, 128, 128, 128, 64, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            result.data[24..36],
            [0, 0, 191, 255, 255, 255, 128, 0, 0, 0, 0, 0]
        );
        assert!(result.data[36..].iter().all(|&v| v == 0));
        // The same again is outside with the other rule.
        let twice = [
            mask(&[&rect, &rect], true, ALL),
            mask(&[&rect, &rect], false, ALL),
        ];
        assert_eq!(twice.map(|mask| mask.row(4, 2)[0]), [0, 255]);
        // Turning the other way takes back.
        let back = [rect[3], rect[2], rect[1], rect[0]];
        assert!(
            mask(&[&rect, &back], false, ALL)
                .data
                .iter()
                .all(|&v| v == 0)
        );
    }

    #[test]
    fn triangles_cover_what_sampling_finds() {
        let mut random = Random::new(9);
        for _ in 0..60 {
            let mut coordinate =
                |size: f32| random.below(1000) as f32 / 1000.0 * (size + 8.0) - 4.0;
            let p: [Point; 3] = std::array::from_fn(|_| [coordinate(12.0), coordinate(10.0)]);
            let area = Area {
                left: 1,
                top: 2,
                right: 11,
                bottom: 9,
            };
            let whole = mask(&[&p], false, ALL);
            let result = mask(&[&p], false, area);
            for y in area.top..area.bottom {
                let same = |(a, b): (&u8, &u8)| a.abs_diff(*b) <= 1;
                assert!(
                    result.row(1, y).iter().zip(whole.row(1, y)).all(same),
                    "the part must be the same"
                );
                for x in area.left..area.right {
                    let side = |a: Point, b: Point, x: f32, y: f32| {
                        (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
                    };
                    let mut inside = 0;
                    for i in 0..400 {
                        let (px, py) = (
                            x as f32 + (i % 20) as f32 / 20.0 + 0.025,
                            y as f32 + (i / 20) as f32 / 20.0 + 0.025,
                        );
                        let sides = [
                            side(p[0], p[1], px, py),
                            side(p[1], p[2], px, py),
                            side(p[2], p[0], px, py),
                        ];
                        inside += i32::from(
                            sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0),
                        );
                    }
                    let got = i32::from(result.row(x, y)[0]);
                    assert!(
                        (got - inside * 255 / 400).abs() < 12,
                        "{p:?} at {x} {y}: {got} {inside}"
                    );
                }
            }
        }
    }

    #[test]
    fn numbers_far_outside_do_no_harm() {
        for v in [1e9, 1e30, f32::MAX, f32::INFINITY, f32::NAN] {
            mask(
                &[
                    &[[-v, -v], [v, 3.0], [5.0, v]],
                    &[[v, v], [1.0, 1.0], [2.0, -v]],
                ],
                false,
                ALL,
            );
        }
        let result = mask(
            &[&[[-1e9, -1e9], [1e9, -1e9], [1e9, 1e9], [-1e9, 1e9]]],
            false,
            ALL,
        );
        assert!(result.data.iter().all(|&v| v == 255));
        assert!(ALL.around([20.0, -5.0, 30.0, 5.0]).is_empty());
        assert_eq!(
            ALL.around([-20.0, 2.5, 3.5, 400.0]),
            Area {
                left: 0,
                top: 2,
                right: 4,
                bottom: 10
            }
        );
    }
}
