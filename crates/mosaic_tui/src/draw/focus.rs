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
        if common(&e, &area.clip, self.grid.bounds()).is_empty() {
            return;
        }
        let framed = lines.filter(|lines| {
            let sides = lines.room.iter().filter(|room| **room).count();
            sides >= 3 && height >= 2 && !is_flat(area, lines)
        });
        if let Some(lines) = framed {
            let mut lines = *lines;
            if self.look.depth <= Depth::Ansi {
                lines.widths = lines.widths.map(|w| if w > 0.0 { w.max(2.0) } else { w });
            }
            return self.draw_border(area, &lines, color);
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
                self.tint_focus(area, color);
            }
            return;
        }
        let (first, last) = (e.left, e.right - 1);
        let (near, far) = match self.is_free(first, e.top, e.bottom) {
            true => (true, width <= NARROW && self.is_free(last, e.top, e.bottom)),
            false => (false, false),
        };
        if !near {
            return self.tint_focus(area, color);
        }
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
    fn is_free(&self, x: i32, top: i32, bottom: i32) -> bool {
        (top..bottom).all(|y| {
            self.grid.get(x, y).is_none_or(|cell| {
                cell.text == text::BLANK || matches!(char::from_u32(cell.text), Some('▏' | '▕' | '▌' | '▐'))
            })
        })
    }

    fn tint_focus(&mut self, area: &CellsBox, color: u32) {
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
