//! Groups that are painted as one, and then shown with an opacity or combined with what is behind them.

use mosaic_abi::Blend;
use mosaic_paint::IRect;

use super::Drawer;
use crate::color::{OWN, combine, mix};
use crate::grid::{Cell, attr, text};

/// What was there before.
pub(super) struct Group {
    area: IRect,
    /// 0 to 255.
    opacity: u32,
    blend: Blend,
    cells: Vec<Cell>,
}

/// If letters are in front of others, those that can be seen better are shown.
const HALF: u32 = 128;

/// From here on nothing can be read behind something.
const COVERS: u32 = 216;

/// Up to here something is so faint that it means something: that it is disabled, or on its way.
const FAINT: u32 = 160;

impl Drawer<'_> {
    pub(super) fn open_group(&mut self, area: IRect, opacity: f32, blend: Blend) {
        let mut area = area.intersect(&self.grid.bounds());
        if area.is_empty() {
            area = IRect::default();
        }
        let mut cells =
            Vec::with_capacity(((area.right - area.left) * (area.bottom - area.top)) as usize);
        for y in area.top..area.bottom {
            cells.extend_from_slice(self.grid.row(y, area.left, area.right));
        }
        self.groups.push(Group {
            area,
            opacity: (opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
            blend,
            cells,
        });
    }

    /// What the cells that are painted now get when their groups are closed.
    pub(super) fn faded(&self) -> u16 {
        let is_faint = |group: &Group| group.blend == Blend::Normal && group.opacity <= FAINT;
        match self.groups.iter().any(is_faint) {
            true => attr::FADED,
            false => 0,
        }
    }

    pub(super) fn close_group(&mut self) {
        let Some(group) = self.groups.pop() else {
            return;
        };
        let area = group.area;
        let width = (area.right - area.left) as usize;
        if width == 0 {
            return;
        }
        let look = self.look;
        let faded = match group.opacity <= FAINT {
            true => attr::FADED,
            false => 0,
        };
        for (y, below) in (area.top..area.bottom).zip(group.cells.chunks(width)) {
            let row = self.grid.row_mut(y, area.left, area.right);
            if group.blend != Blend::Normal {
                for (old, new) in below.iter().zip(row).filter(|(old, new)| old != new) {
                    *new = combined(old, new, &group, (look.fg, look.bg));
                }
                continue;
            }
            let is_rest = |row: &[Cell], x: usize| row.get(x).is_some_and(|c| c.text == text::REST);
            let mut x = 0;
            while x < width {
                // Halves of characters stay together.
                let mut end = x + 1;
                while is_rest(row, end) || is_rest(below, end) {
                    end += 1;
                }
                let (old, new) = (&below[x..end], &mut row[x..end]);
                x = end;
                if old == new {
                    continue;
                }
                let is_empty = |cells: &[Cell]| {
                    cells
                        .iter()
                        .all(|c| c.text == text::BLANK && c.attrs & attr::SHOWN == 0)
                };
                let same = old.iter().zip(&*new).all(|(old, new)| old.text == new.text);
                let shows_new = same
                    || !is_empty(new) && (group.opacity >= HALF || is_empty(old))
                    || group.opacity >= COVERS;
                for (old, new) in old.iter().zip(new) {
                    let is_new = old.bg != new.bg || shows_new;
                    *new = blend(old, new, group.opacity, shows_new, same, (look.fg, look.bg));
                    new.attrs |= if is_new { faded } else { 0 };
                }
            }
        }
    }
}

/// What a group that isn't just in front makes of a cell. A color that lies over letters colors them too.
fn combined(old: &Cell, new: &Cell, group: &Group, own: (u32, u32)) -> Cell {
    let bg = |cell: &Cell| if cell.bg == OWN { own.1 } else { cell.bg };
    let fg = |cell: &Cell| if cell.fg == OWN { own.0 } else { cell.fg };
    let both = |below: u32, above: u32| {
        let color = combine(group.blend, below, above);
        mix(below, color, group.opacity)
    };
    let is_same = old.bg == new.bg;
    let behind = if is_same {
        old.bg
    } else {
        both(bg(old), bg(new))
    };
    if new.text != text::BLANK || new.attrs & attr::SHOWN != 0 {
        return Cell {
            bg: behind,
            fg: both(bg(old), fg(new)),
            ..*new
        };
    }
    let is_blank = old.text == text::BLANK && old.attrs & attr::SHOWN == 0;
    Cell {
        bg: behind,
        fg: if is_same || is_blank {
            old.fg
        } else {
            both(fg(old), bg(new))
        },
        ..*old
    }
}

fn blend(
    old: &Cell,
    new: &Cell,
    opacity: u32,
    shows_new: bool,
    same: bool,
    own: (u32, u32),
) -> Cell {
    let bg = |cell: &Cell| if cell.bg == OWN { own.1 } else { cell.bg };
    let fg = |cell: &Cell| if cell.fg == OWN { own.0 } else { cell.fg };
    let behind = match old.bg == new.bg {
        true => old.bg,
        false => mix(bg(old), bg(new), opacity),
    };
    let (shown, color) = if same {
        (new, mix(fg(old), fg(new), opacity))
    } else if shows_new {
        (new, mix(bg(old), fg(new), opacity))
    } else {
        (old, mix(fg(old), bg(new), opacity))
    };
    let is_blank = shown.text == text::BLANK && shown.attrs & attr::SHOWN == 0;
    Cell {
        bg: behind,
        fg: if is_blank { OWN } else { color },
        ..*shown
    }
}
