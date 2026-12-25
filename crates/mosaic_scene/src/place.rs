//! Positions in device pixels.

use mosaic_paint::{IRect, Rect as PxRect};

/// Halves, and sums that come out a little below a half, round up.
const ROUND: f32 = 0.5 + 1.0 / 64.0;

/// In cells, halves round down. They are large there: something in the middle of a few cells is often half a cell away from
/// them, and terminal programs have it nearer to the start then.
const ROUND_CELLS: f32 = 0.5 - 1.0 / 64.0;

/// Rounds a position in device pixels to an edge between pixels.
pub(crate) fn round(v: f32) -> i32 {
    (v + ROUND).floor() as i32
}

/// Rounds a position in cells to an edge between cells.
pub(crate) fn round_cells(v: f32) -> i32 {
    (v + ROUND_CELLS).floor() as i32
}

/// What positions are rounded to, in device pixels: 1 by 1, or the cells of a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    pub x: u8,
    pub y: u8,
}

impl Default for Grid {
    fn default() -> Self {
        Self { x: 1, y: 1 }
    }
}

impl Grid {
    /// Whether it is that of a terminal.
    pub fn is_cells(self) -> bool {
        self != Self::default()
    }

    /// Rounds a position from the left.
    pub fn round_x(self, v: f32) -> i32 {
        Self::side(v, self.x)
    }

    /// Rounds a position from the top.
    pub fn round_y(self, v: f32) -> i32 {
        Self::side(v, self.y)
    }

    fn side(v: f32, step: u8) -> i32 {
        match step {
            1 => round(v),
            step => round_cells(v / f32::from(step)).saturating_mul(i32::from(step)),
        }
    }
}

/// A position in device pixels: a whole pixel, and the rest, which is about half a pixel at most.
///
/// Positions of nodes are added up along the tree in this form. That way everything in a scroll keeps its exact shape
/// when it moves by whole pixels, no matter how far down it is.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct Place {
    pub x: i32,
    pub y: i32,
    pub rest_x: f32,
    pub rest_y: f32,
    /// What it is rounded to.
    pub grid: Grid,
}

impl Place {
    /// The corner of a window.
    pub fn corner(grid: Grid) -> Self {
        Self {
            grid,
            ..Self::default()
        }
    }

    /// The place at a distance in device pixels.
    pub fn step(self, x: f32, y: f32) -> Self {
        let (x, y) = (self.rest_x + x, self.rest_y + y);
        let (left, top) = (self.grid.round_x(x), self.grid.round_y(y));
        Self {
            x: self.x.saturating_add(left),
            y: self.y.saturating_add(top),
            rest_x: x - left as f32,
            rest_y: y - top as f32,
            grid: self.grid,
        }
    }

    /// Moved by whole pixels.
    pub fn moved(self, x: i32, y: i32) -> Self {
        Self {
            x: self.x.saturating_add(x),
            y: self.y.saturating_add(y),
            ..self
        }
    }

    /// The pixels of a box given in device pixels relative to this place. Boxes that share an edge still do
    /// afterwards. One that isn't empty keeps at least one pixel.
    pub fn edges(self, left: f32, top: f32, right: f32, bottom: f32) -> IRect {
        let side = |step: u8, rest: f32, from: f32, to: f32| {
            let low = Grid::side(rest + from, step);
            let high = Grid::side(rest + to, step);
            let least = low.saturating_add(i32::from(step));
            (low, if to > from { high.max(least) } else { low })
        };
        let (l, r) = side(self.grid.x, self.rest_x, left, right);
        let (t, b) = side(self.grid.y, self.rest_y, top, bottom);
        IRect {
            left: self.x.saturating_add(l),
            top: self.y.saturating_add(t),
            right: self.x.saturating_add(r),
            bottom: self.y.saturating_add(b),
        }
    }
}

/// How thick a line is in whole device pixels: rounded down, but at least one if it is there at all.
pub(crate) fn thickness(width: f32) -> f32 {
    if width > 0.0 {
        // A little more, so that a thickness meant to be whole isn't rounded down.
        (width + 0.001).floor().max(1.0)
    } else {
        0.0
    }
}

pub(crate) fn to_px(r: IRect) -> PxRect {
    PxRect {
        left: r.left as f32,
        top: r.top as f32,
        right: r.right as f32,
        bottom: r.bottom as f32,
    }
}

pub(crate) fn overlap(a: &IRect, b: &IRect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

pub(crate) fn area(r: &IRect) -> i64 {
    r.width() as i64 * r.height() as i64
}

pub(crate) fn shifted(r: &IRect, x: i32, y: i32) -> IRect {
    IRect {
        left: r.left.saturating_add(x),
        top: r.top.saturating_add(y),
        right: r.right.saturating_add(x),
        bottom: r.bottom.saturating_add(y),
    }
}

/// The smallest rectangle around two.
pub(crate) fn union(a: &PxRect, b: &PxRect) -> PxRect {
    PxRect {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// What is in both rectangles. It may be empty, with its sides the wrong way around.
pub(crate) fn both(a: &PxRect, b: &PxRect) -> PxRect {
    PxRect {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbors_meet_at_any_scale() {
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0, 2.625, 3.0] {
            for count in 1..40 {
                let width = 333.3 / count as f32;
                let parent = Place::default().step(10.7 * scale, 0.0);
                let mut before: Option<i32> = None;
                let mut x = 0.0f32;
                for _ in 0..count {
                    let edges = parent.edges(x * scale, 0.0, (x + width) * scale, 1.0);
                    // What fills the child ends where the child ends.
                    let inside = parent.step(x * scale, 0.0);
                    assert_eq!(inside.edges(0.0, 0.0, width * scale, 1.0), edges);
                    if let Some(before) = before {
                        assert_eq!(before, edges.left);
                    }
                    before = Some(edges.right);
                    x += width;
                }
            }
        }
    }

    #[test]
    fn moving_by_whole_pixels_changes_nothing_else() {
        let far = Place::default().step(0.3, 0.7);
        let there = far.moved(0, -123_456);
        for i in 0..1000 {
            let y = i as f32 * 33.4;
            let (a, b) = (
                far.edges(0.0, y, 1.0, y + 7.2),
                there.edges(0.0, y, 1.0, y + 7.2),
            );
            assert_eq!(shifted(&a, 0, -123_456), b);
        }
    }

    #[test]
    fn hairlines_stay() {
        let edges = Place::default().edges(5.1, 0.0, 5.3, 0.0);
        assert_eq!((edges.width(), edges.height()), (1, 0));
        assert_eq!(thickness(0.2), 1.0);
        assert_eq!(thickness(1.75), 1.0);
        assert_eq!(thickness(1.9999), 2.0);
        assert_eq!(thickness(0.0), 0.0);
    }
}
