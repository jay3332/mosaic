//! Showing what has the keyboard focus. A ring around it would need cells that belong to others.

use mosaic_paint::IRect;
use mosaic_scene::{CellsBox, CellsLines};

use super::border::is_flat;
use super::{Drawer, common, contains};
use crate::color::{Depth, OWN, alpha, mix};
use crate::grid::{attr, text};

/// Wider ones than this only get a mark at their start: the other would be too far away to belong to it.
const NARROW: i32 = 24;

/// How much of the color of the focus goes over what has no place for a mark, of 255.
const TINT: f32 = 0.3;

impl Drawer<'_> {
    pub(super) fn draw_focus(&mut self, area: &CellsBox, lines: Option<&CellsLines>, color: u32) {
        let e = area.edges;
        let (width, height) = (e.right - e.left, e.bottom - e.top);
        let seen = common(&e, &area.clip, self.grid.bounds());
        if seen.is_empty() {
            return;
        }
        *self.focus = seen.grow(1);
        let framed = lines.filter(|lines| {
            let sides = lines.room.iter().filter(|room| **room).count();
            sides >= 3 && height >= 2 && !is_flat(area, lines)
        });
        if let Some(lines) = framed {
            let mut lines = *lines;
            if self.look.depth <= Depth::Ansi {
                lines.widths = lines.widths.map(|w| if w > 0.0 { w.max(2.0) } else { w });
            }
            lines.colors = [color; 4];
            return self.draw_border(area, &lines);
        }
        if height == 1 && width <= 3 {
            // Too small for marks inside.
            let ends = [(e.left - 1, '▐'), (e.right, '▌')];
            let free = ends.iter().all(|(x, _)| {
                contains(&area.clip, *x, e.top) && self.is_free(*x, e.top, e.top + 1)
            });
            if free {
                for (x, letter) in ends {
                    self.put(x, e.top, letter as u32, color, area.opacity);
                }
            } else {
                self.tint_box(area, color);
            }
            return;
        }
        let (first, last) = (e.left, e.right - 1);
        // Half of a small box, such as that of a `Checkbox`, whose other half a mark would take away.
        let is_half = |x: i32, letter: char| {
            let mut cells = (e.top..e.bottom).filter_map(|y| self.grid.get(x, y));
            cells.any(|cell| cell.text == letter as u32)
        };
        let near = self.is_free(first, e.top, e.bottom)
            && !is_half(first, '▐')
            && !self.is_other(first, first - 1, &e);
        if !near {
            return self.tint_box(area, color);
        }
        let far = width <= NARROW
            && self.is_free(last, e.top, e.bottom)
            && !is_half(last, '▌')
            && !self.is_other(last, last + 1, &e);
        for (on, x, letter) in [(near, first, '▌'), (far, last, '▐')] {
            for y in e.top..e.bottom {
                if on && contains(&area.clip, x, y) {
                    self.put(x, y, letter as u32, color, area.opacity);
                }
            }
        }
    }

    /// Whether nothing is in some cells of a column, or only a part of a border. What is cut off counts as free, so that
    /// it looks the same whatever part of it is seen.
    pub(super) fn is_free(&self, x: i32, top: i32, bottom: i32) -> bool {
        (top..bottom).all(|y| {
            self.grid.get(x, y).is_none_or(|cell| {
                cell.text == text::BLANK
                    || matches!(char::from_u32(cell.text), Some('▏' | '▕' | '▌' | '▐'))
            })
        })
    }

    /// Whether something with a color of its own is at the end of a line that has none, such as the box of a `Checkbox`:
    /// a mark in there would belong to that.
    fn is_other(&self, end: i32, outside: i32, edges: &IRect) -> bool {
        let is_filled = |x: i32| {
            let cells = (
                self.grid.get(x, edges.top),
                self.grid.get(outside, edges.top),
            );
            matches!(cells, (Some(a), Some(b)) if a.bg != b.bg)
        };
        let middle = (edges.left + edges.right) / 2;
        edges.bottom - edges.top == 1 && is_filled(end) && !is_filled(middle)
    }

    /// Puts some of a color over cells, where there is no room for a mark.
    pub(super) fn tint_box(&mut self, area: &CellsBox, color: u32) {
        let part: IRect = common(&area.edges, &area.clip, self.grid.bounds());
        let a = alpha(color, area.opacity * TINT);
        let own = self.look.bg;
        for y in part.top..part.bottom {
            for cell in self.grid.row_mut(y, part.left, part.right) {
                let behind = if cell.bg == OWN { own } else { cell.bg };
                cell.bg = mix(behind, color, a);
                cell.attrs |= attr::MARK | attr::BOLD;
            }
        }
    }
}
