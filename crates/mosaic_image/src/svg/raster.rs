//! From outlines to how much of each pixel they cover.

use super::path::Lines;
use super::values::Point;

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
    /// The part of row `y` from `x` on, up to its end. Empty outside.
    pub fn row(&self, x: usize, y: usize) -> &[u8] {
        let row = y.wrapping_sub(self.y);
        if row >= self.height || x < self.x {
            return &[];
        }
        &self.data[(row * self.width + (x - self.x).min(self.width))..(row + 1) * self.width]
    }

    /// What this takes in memory, in units of colored pixels.
    pub fn pixels(&self) -> u64 {
        self.data.len() as u64 / 4
    }

    /// How much of one pixel is covered.
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.row(x, y).first().copied().unwrap_or(0)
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

    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    pub fn pixels(&self) -> u64 {
        if self.is_empty() {
            0
        } else {
            ((self.right - self.left) * (self.bottom - self.top)) as u64
        }
    }
}

/// Finds how much of each pixel in `area` is inside of the lines. With `even_odd`, what is inside twice is outside again.
///
/// `work` goes down by the number of steps. When it is used up, the result is incomplete.
pub(super) fn fill(lines: &Lines, even_odd: bool, area: Area, work: &mut u64) -> Mask {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    // Each cell has by how much the covered part changes from the pixel to its left. The two on the right are for what
    // is outside.
    let stride = width + 2;
    let mut cells = vec![0.0f32; stride * height];
    *work = work.saturating_sub(area.pixels() + lines.points.len() as u64);
    let origin = [area.left as f32, area.top as f32];
    let place = |p: Point| [p[0] - origin[0], p[1] - origin[1]];
    'all: for (points, _) in lines.parts() {
        let Some(last) = points.last() else { continue };
        let mut from = place(*last);
        for &to in points {
            let to = place(to);
            if *work == 0 {
                break 'all;
            }
            line(from, to, &mut cells, stride, height, work);
            from = to;
        }
    }

    let mut data = Vec::with_capacity(width * height);
    for row in cells.chunks_exact(stride) {
        let mut sum = 0.0;
        data.extend(row[..width].iter().map(|change| {
            sum += change;
            let covered = if even_odd {
                let rest = sum.abs() % 2.0;
                rest.min(2.0 - rest)
            } else {
                sum.abs().min(1.0)
            };
            (covered * 255.0 + 0.5) as u8
        }));
    }
    Mask {
        x: area.left,
        y: area.top,
        width,
        height,
        data,
    }
}

/// Adds the area to the right of a line. It counts as negative for lines that go up.
fn line(from: Point, to: Point, cells: &mut [f32], stride: usize, height: usize, work: &mut u64) {
    let (sign, top, bottom) = if from[1] < to[1] {
        (1.0, from, to)
    } else {
        (-1.0, to, from)
    };
    if top[1] == bottom[1] || bottom[1] <= 0.0 || top[1] >= height as f32 {
        return;
    }
    let slope = (bottom[0] - top[0]) / (bottom[1] - top[1]);
    let last = (stride - 2) as f32;
    let first_row = top[1].max(0.0) as usize;
    let end_row = (bottom[1].ceil() as usize).min(height);
    *work = work.saturating_sub(end_row.saturating_sub(first_row) as u64);
    for (row, cells) in cells
        .chunks_exact_mut(stride)
        .enumerate()
        .take(end_row)
        .skip(first_row)
    {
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
            (left, right) = (left.clamp(0.0, last), right.clamp(0.0, last));
        }
        let first = left as usize;
        let start = left - first as f32;
        let end = right.ceil() as usize;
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    const ALL: Area = Area {
        left: 0,
        top: 0,
        right: 12,
        bottom: 10,
    };

    fn mask(polygons: &[&[Point]], even_odd: bool, area: Area) -> Mask {
        let mut lines = Lines::default();
        polygons.iter().for_each(|p| lines.push(p.iter().copied()));
        fill(&lines, even_odd, area, &mut 1_000_000)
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
        assert_eq!(twice.map(|mask| mask.at(4, 2)), [0, 255]);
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
