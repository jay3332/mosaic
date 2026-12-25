//! Letting the terminal move what is already there.

use mosaic_paint::IRect;

use super::Screen;
use crate::color::{Depth, OWN};
use crate::grid::Cell;

/// Rows that moved within an area.
pub(super) struct Scroll {
    pub area: IRect,
    /// Down.
    pub by: i32,
}

/// Cells that have to be different for it to be worth telling the terminal.
const WORTH: i32 = 24;

impl Screen {
    /// Lets the terminal scroll where that leaves less to send.
    pub(super) fn scroll(&mut self) {
        for scroll in std::mem::take(&mut self.scrolls) {
            let Scroll { mut area, by } = scroll;
            area = area.intersect(&self.back.bounds());
            if area.bottom - area.top <= by.abs() || area.is_empty() {
                continue;
            }
            // Without margins at the sides, whole rows move.
            let is_whole = area.left == 0 && area.right == self.back.width;
            if !self.capabilities.margins && !is_whole {
                (area.left, area.right) = (0, self.back.width);
            }
            let stays = self.different(area, 0);
            let moved = self.different(area, by);
            if stays < moved + WORTH {
                continue;
            }
            self.send_scroll(area, by);
        }
    }

    /// About how many cells would have to be sent if the terminal moved an area. Only a guess, because it has to be quick:
    /// colors of letters aren't looked at, and no colors at all if there are few, as cells have others then.
    fn different(&self, area: IRect, by: i32) -> i32 {
        let has_all = self.capabilities.colors == Depth::True;
        let is_other = |a: &Cell, b: &Cell| (a.text != b.text) | (has_all & (a.bg != b.bg));
        let blank = Cell::blank(OWN);
        let count = |y: i32| {
            let back = self.back.row(y, area.left, area.right);
            let from = y - by;
            if from >= area.top && from < area.bottom {
                let front = self.front.row(from, area.left, area.right);
                let all = back.iter().zip(front);
                all.map(|(b, f)| u32::from(is_other(b, f))).sum::<u32>()
            } else {
                back.iter().map(|b| u32::from(is_other(b, &blank))).sum()
            }
        };
        (area.top..area.bottom).map(count).sum::<u32>() as i32
    }

    fn send_scroll(&mut self, area: IRect, by: i32) {
        // New rows are blank in the color that is on.
        self.out.plain();
        let is_whole = area.left == 0 && area.right == self.back.width;
        if !is_whole {
            self.out.text("\x1b[?69h");
            self.out.text("\x1b[");
            self.out.number(area.left as u32 + 1);
            self.out.text(";");
            self.out.number(area.right as u32);
            self.out.text("s");
        }
        self.out.text("\x1b[");
        self.out.number(area.top as u32 + 1);
        self.out.text(";");
        self.out.number(area.bottom as u32);
        self.out.text("r");
        self.out.control(by.abs(), if by < 0 { b'S' } else { b'T' });
        self.out.text("\x1b[r");
        if !is_whole {
            self.out.text("\x1b[?69l");
        }
        self.out.at = None;
        self.front.shift(area, 0, by);
        let new = match by > 0 {
            true => area.top..area.top + by,
            false => area.bottom + by..area.bottom,
        };
        for y in new {
            self.front
                .row_mut(y, area.left, area.right)
                .fill(Cell::blank(OWN));
        }
        self.touch(area);
    }
}
