//! Borders of boxes.

use mosaic_abi::LineStyle;
use mosaic_paint::IRect;
use mosaic_scene::{CellsBox, CellsLines};

use super::lines::{Arms, DOUBLE, DOWN, LEFT, RIGHT, THICK, THIN, UP};
use super::{Drawer, common, contains};
use crate::color::{Depth, OWN, brightness, is_near, is_tinted};
use crate::grid::{Cell, attr};
use crate::screen::{CELL_HEIGHT, CELL_WIDTH, is_same_behind};

/// From this thickness in px on, lines are made of blocks.
pub(super) const BLOCKS: f32 = 4.0;

/// How much brighter or darker a small round thing is than what is behind it, if it isn't only an outline.
const SOLID: i32 = 80;

const TOP_SIDE: usize = 0;
const RIGHT_SIDE: usize = 1;
const BOTTOM_SIDE: usize = 2;
const LEFT_SIDE: usize = 3;

fn weight(px: f32) -> u8 {
    match px {
        ..1.75 => THIN,
        ..2.75 => THICK,
        _ => DOUBLE,
    }
}

/// The color of the thickest line, for what stands for all of a border.
pub(super) fn strongest(lines: &CellsLines) -> u32 {
    let seen = (0..4).filter(|&side| lines.colors[side] & 0xff != 0);
    // The first of those that are equally thick.
    let thickest = seen
        .rev()
        .max_by(|&a, &b| lines.widths[a].total_cmp(&lines.widths[b]));
    thickest.map_or(0, |side| lines.colors[side])
}

/// Whether a box is one line high with a border all around, which then has no room above and below.
pub(super) fn is_flat(area: &CellsBox, lines: &CellsLines) -> bool {
    area.edges.bottom - area.edges.top == 1
        && lines.widths[TOP_SIDE] > 0.0
        && lines.widths[BOTTOM_SIDE] > 0.0
        && !lines.room[TOP_SIDE]
}

/// Whether a box is a small one with a border all around, such as that in front of a choice.
pub(super) fn is_mark(area: &CellsBox) -> bool {
    let e = area.edges;
    e.bottom - e.top == 1
        && e.right - e.left <= 3
        && area
            .lines
            .is_some_and(|lines| lines.widths.iter().all(|w| *w > 0.0))
}

impl Drawer<'_> {
    /// Puts a part of a line into a cell. Where there already is one of the same color, they cross.
    pub(super) fn put_line(
        &mut self,
        x: i32,
        y: i32,
        arms: Arms,
        letter: u32,
        color: u32,
        opacity: f32,
    ) {
        let Some(&before) = self.grid.get(x, y) else {
            return;
        };
        self.put(x, y, letter, color, opacity);
        let layer = self.layer;
        let Some(cell) = self.grid.get_mut(x, y) else {
            return;
        };
        cell.attrs |= u16::from(layer) << attr::LAYER;
        if before.layer() == layer
            && is_near(before.fg, cell.fg)
            && let Some(old) = Arms::of(before.text)
        {
            let both = arms.and(old);
            if both != arms {
                cell.text = both.letter();
            }
        }
    }

    pub(super) fn draw_border(&mut self, area: &CellsBox, lines: &CellsLines) {
        let e = area.edges;
        let part = common(&e, &area.clip, self.grid.bounds());
        if part.is_empty() {
            return;
        }
        if is_mark(&CellsBox {
            lines: Some(*lines),
            ..*area
        }) {
            let is_wide = e.right - e.left > 1 && lines.widths.iter().all(|w| *w >= 2.0);
            if is_wide
                && self.filled != e
                && !(e.left..e.right).all(|x| self.is_free(x, e.top, e.bottom))
            {
                // It surrounds something, such as the thumb of a slider with the focus, and isn't a thing of its own.
                return self.tint_box(area, strongest(lines));
            }
            return self.draw_mark(area, lines);
        }
        if is_flat(area, lines) {
            return self.draw_flat(area, lines);
        }
        let is_accent = lines.widths.iter().all(|w| (2.0..BLOCKS).contains(w));
        if e.bottom - e.top == 2 && is_accent && self.filled != e {
            // It surrounds something that is chosen, and its lines would go through what is in there.
            return self.tint_box(area, strongest(lines));
        }
        let has: [bool; 4] = std::array::from_fn(|n| {
            lines.widths[n] > 0.0 && lines.room[n] && lines.colors[n] & 0xff != 0
        });
        let [top, right, bottom, left] = has;
        let sides = usize::from(right) + usize::from(left);
        // A thick line at one side only is a mark rather than a frame.
        let is_mark = !top && !bottom && sides == 1;
        let thickest = lines.widths.iter().fold(0.0, |a: f32, b| a.max(*b));
        if thickest >= if is_mark { BLOCKS - 1.0 } else { BLOCKS } {
            return self.draw_blocks(area, lines, has);
        }
        let mut cell = |x: i32, y: i32| {
            let on = [
                top && y == e.top,
                right && x == e.right - 1,
                bottom && y == e.bottom - 1,
                left && x == e.left,
            ];
            let (arms, letter) = part_of(on, area, lines);
            let color = lines.colors[side_of(on, lines)];
            self.put_line(x, y, arms, letter, color, area.opacity);
        };
        for (on, y) in [(top, e.top), (bottom, e.bottom - 1)] {
            if on && y >= part.top && y < part.bottom {
                (part.left..part.right).for_each(|x| cell(x, y));
            }
        }
        // The corners are done.
        let from = part.top.max(e.top + i32::from(top));
        let to = part.bottom.min(e.bottom - i32::from(bottom));
        for (on, x) in [(left, e.left), (right, e.right - 1)] {
            if on && x >= part.left && x < part.right {
                (from..to).for_each(|y| cell(x, y));
            }
        }
    }

    /// A thick border, of blocks: as many halves of cells as it is thick, but no more cells than the layout has given it.
    fn draw_blocks(&mut self, area: &CellsBox, lines: &CellsLines, has: [bool; 4]) {
        let e = area.edges;
        let part = common(&e, &area.clip, self.grid.bounds());
        let halves = |side: usize| {
            let unit = if side.is_multiple_of(2) {
                CELL_HEIGHT
            } else {
                CELL_WIDTH
            };
            let cells = |px: f32| ((px / unit + 0.5).floor() as i32).max(1);
            match has[side] {
                true => cells(lines.widths[side] * 2.0).min(cells(lines.widths[side]) * 2),
                false => 0,
            }
        };
        // Up to here, and from here on, in halves of cells.
        let (top, bottom) = (
            e.top * 2 + halves(TOP_SIDE),
            e.bottom * 2 - halves(BOTTOM_SIDE),
        );
        let (left, right) = (
            e.left * 2 + halves(LEFT_SIDE),
            e.right * 2 - halves(RIGHT_SIDE),
        );
        for y in part.top..part.bottom {
            let rows = [y * 2, y * 2 + 1].map(|y| y < top || y >= bottom);
            for x in part.left..part.right {
                let columns = [x * 2, x * 2 + 1].map(|x| x < left || x >= right);
                let on = |row: usize, column: usize| rows[row] || columns[column];
                let letter = block([[on(0, 0), on(0, 1)], [on(1, 0), on(1, 1)]]);
                if letter != ' ' {
                    // How far the middle of the cell is from each edge, in halves of cells.
                    let deep = [
                        y * 2 + 1 - e.top * 2,
                        e.right * 2 - x * 2 - 1,
                        e.bottom * 2 - y * 2 - 1,
                        x * 2 + 1 - e.left * 2,
                    ];
                    let sizes = [TOP_SIDE, RIGHT_SIDE, BOTTOM_SIDE, LEFT_SIDE].map(halves);
                    let color = lines.colors[side_near(deep, sizes)];
                    self.put(x, y, letter as u32, color, area.opacity);
                }
            }
        }
    }

    /// The border of a box that is one line high: its ends. A gray one around something with a color of its own says nothing
    /// that the color doesn't. With 16 colors nobody knows how well that one is seen.
    fn draw_flat(&mut self, area: &CellsBox, lines: &CellsLines) {
        let e = area.edges;
        let outside = self.beside(&e);
        if self.filled != e && lines.widths.iter().all(|w| *w >= 2.0) {
            // It surrounds something that is chosen, such as a cell of a table, and lies over it.
            self.tint_box(area, strongest(lines));
        }
        for (side, x, letter) in [(LEFT_SIDE, e.left, '▏'), (RIGHT_SIDE, e.right - 1, '▕')] {
            let color = lines.colors[side];
            let Some(inside) = self.grid.get(x, e.top).map(|cell| self.behind(cell)) else {
                continue;
            };
            let is_needed = self.look.depth <= Depth::Ansi
                || is_near(inside, outside)
                || is_tinted(color, outside);
            if lines.widths[side] > 0.0
                && color & 0xff != 0
                && lines.room[side]
                && is_needed
                && self.is_free(x, e.top, e.top + 1)
                && !is_near(inside, color)
                && contains(&area.clip, x, e.top)
            {
                self.put(x, e.top, letter as u32, color, area.opacity);
            }
        }
    }

    /// The color next to something that is one line high.
    fn beside(&self, e: &IRect) -> u32 {
        match self.beside_cell(e).bg {
            OWN => self.look.bg,
            color => color,
        }
    }

    /// A small box with a border, as in front of a choice: `[ ]` or `○`, and `◉` if the border fills most of it.
    fn draw_mark(&mut self, area: &CellsBox, lines: &CellsLines) {
        let e = area.edges;
        let color = strongest(lines);
        let is_full = lines.widths[TOP_SIDE] >= 3.0;
        let is_round = area.radii.iter().all(|r| *r >= 8.0);
        if !is_round && e.right - e.left > 1 {
            return self.draw_box(area, color);
        }
        let (x, y) = (e.left, e.top);
        if !contains(&area.clip, x, y) {
            return;
        }
        if is_round {
            // It is painted as letters, so what it is filled with would be a square around it.
            let inside = self.grid.get(x, y).map_or(0, |cell| self.behind(cell));
            self.unfill(e, &area.clip);
            let behind = self.grid.get(x, y).map_or(0, |cell| self.behind(cell));
            let is_solid = (brightness(inside) - brightness(behind)).abs() > SOLID;
            // Something to hold on to, as on a slider, has a stronger border than something to choose.
            let slides = lines.widths[TOP_SIDE] >= 1.75;
            // With a border that fills most of it, it is a chosen one, whatever the dot in its middle looks like.
            if !is_full && (is_solid || slides) {
                let (color, opacity) = if is_solid {
                    (inside, 1.0)
                } else {
                    (color, area.opacity)
                };
                match e.right - e.left {
                    1 => return self.put(x, y, '●' as u32, color, opacity),
                    2 => return self.draw_knob(area, color, opacity),
                    _ => {}
                }
            }
        }
        let letter = match (is_round, is_full) {
            (true, true) => '◉',
            (true, false) => '○',
            (false, true) => '■',
            (false, false) => '□',
        };
        self.put(x, y, letter as u32, color, area.opacity);
    }

    /// A small box of two or three cells: `[ ]`, or if it is filled with the color of its border, a square with nothing of that at
    /// its sides.
    fn draw_box(&mut self, area: &CellsBox, color: u32) {
        let e = area.edges;
        let (first, last) = (e.left, e.right - 1);
        let outside = self.beside_cell(&e);
        let mut middle = self.grid.get(first, e.top).copied().unwrap_or_default();
        middle.attrs |= self.faded();
        // A faded one on something that is marked can be the same gray of few colors, and is seen by its brackets then.
        let is_filled = is_near(self.behind(&middle), color)
            && self.look.depth > Depth::None
            && !(self.look.depth == Depth::Ansi
                && is_same_behind(&middle, &outside, &self.look, *self.page));
        if is_filled && last - first < 2 {
            return;
        }
        let ends = match is_filled {
            true => {
                let end = |x: i32| IRect {
                    left: x,
                    right: x + 1,
                    ..e
                };
                for x in [first, last] {
                    let part = common(&end(x), &area.clip, self.grid.bounds());
                    if !part.is_empty() {
                        self.grid
                            .row_mut(e.top, part.left, part.right)
                            .fill(outside);
                    }
                }
                [(first, '▐'), (last, '▌')]
            }
            false => {
                self.unfill(e, &area.clip);
                [(first, '['), (last, ']')]
            }
        };
        for (x, letter) in ends {
            if !contains(&area.clip, x, e.top) {
                continue;
            }
            if is_filled {
                self.put_part(x, e.top, letter, color, area.opacity);
            } else {
                self.put(x, e.top, letter as u32, color, area.opacity);
            }
        }
    }

    /// An empty cell like those next to something.
    fn beside_cell(&self, e: &IRect) -> Cell {
        let next = |x: i32| self.grid.get(x, e.top);
        let beside = next(e.left - 1).or_else(|| next(e.right));
        beside.map_or(Cell::blank(OWN), |cell| Cell {
            attrs: cell.attrs & attr::MARK,
            ..Cell::blank(cell.bg)
        })
    }

    /// Gives cells the color of what is next to them.
    fn unfill(&mut self, e: IRect, clip: &IRect) {
        let outside = self.beside_cell(&e);
        let part = common(&e, clip, self.grid.bounds());
        for y in part.top..part.bottom {
            self.grid.row_mut(y, part.left, part.right).fill(outside);
        }
    }

    /// Where lines end at others of the same layer and color, they join.
    pub fn join_lines(&mut self, area: IRect) {
        let area = area.intersect(&self.grid.bounds());
        for y in area.top..area.bottom {
            let mut from = area.left;
            // Few cells have lines.
            while let Some(at) = self
                .grid
                .row(y, from, area.right)
                .iter()
                .position(|cell| cell.layer() != 0)
            {
                let x = from + at as i32;
                from = x + 1;
                let Some(&cell) = self.grid.get(x, y) else {
                    continue;
                };
                let Some(own) = Arms::of(cell.text) else {
                    continue;
                };
                let mut arms = own;
                for (side, back, dx, dy) in [
                    (UP, DOWN, 0, -1),
                    (RIGHT, LEFT, 1, 0),
                    (DOWN, UP, 0, 1),
                    (LEFT, RIGHT, -1, 0),
                ] {
                    if own.get(side) != 0 {
                        continue;
                    }
                    if let Some(next) = self.grid.get(x + dx, y + dy)
                        && next.layer() == cell.layer()
                        && is_near(next.fg, cell.fg)
                        && let Some(other) = Arms::of(next.text)
                    {
                        arms = arms.with(side, other.get(back));
                    }
                }
                if arms != own
                    && let Some(cell) = self.grid.get_mut(x, y)
                {
                    cell.text = arms.letter();
                }
            }
        }
    }
}

/// The side whose color a cell has where one or two sides have a line: that of the thicker line.
fn side_of(on: [bool; 4], lines: &CellsLines) -> usize {
    let across = if on[TOP_SIDE] { TOP_SIDE } else { BOTTOM_SIDE };
    let up = if on[LEFT_SIDE] { LEFT_SIDE } else { RIGHT_SIDE };
    match (on[across], on[up]) {
        (true, true) if lines.widths[up] > lines.widths[across] => up,
        (true, _) => across,
        _ => up,
    }
}

/// The side to which a place in a border of blocks belongs, by its distance to each edge: corners are divided along the line from the outer to the
/// inner corner.
fn side_near(deep: [i32; 4], sizes: [i32; 4]) -> usize {
    let within = |side: usize| deep[side] <= sizes[side];
    let is_nearer = |a: usize, b: usize| deep[a] * sizes[b] <= deep[b] * sizes[a];
    let across = if within(TOP_SIDE) {
        TOP_SIDE
    } else {
        BOTTOM_SIDE
    };
    let up = if within(LEFT_SIDE) {
        LEFT_SIDE
    } else {
        RIGHT_SIDE
    };
    match (within(across), within(up)) {
        (true, true) if !is_nearer(across, up) => up,
        (true, _) => across,
        _ => up,
    }
}

/// The line in a cell at some sides of a box, and its character.
fn part_of(on: [bool; 4], area: &CellsBox, lines: &CellsLines) -> (Arms, u32) {
    let [top, right, bottom, left] = on;
    let width = |side: usize| weight(lines.widths[side]);
    let sideways = match (top, bottom) {
        (true, _) => width(TOP_SIDE),
        (_, true) => width(BOTTOM_SIDE),
        _ => 0,
    };
    let upright = match (left, right) {
        (true, _) => width(LEFT_SIDE),
        (_, true) => width(RIGHT_SIDE),
        _ => 0,
    };
    let is_corner = sideways != 0 && upright != 0;
    let arms = if is_corner {
        Arms::default()
            .with(UP, if top { 0 } else { upright })
            .with(DOWN, if bottom { 0 } else { upright })
            .with(LEFT, if left { 0 } else { sideways })
            .with(RIGHT, if right { 0 } else { sideways })
    } else if sideways != 0 {
        Arms::sideways(sideways)
    } else {
        Arms::upright(upright)
    };
    let letter = if is_corner && sideways == THIN && upright == THIN {
        let round = |n: usize| area.radii[n] > 0.0;
        match (top, left) {
            (true, true) if round(0) => '╭' as u32,
            (true, false) if round(1) => '╮' as u32,
            (false, false) if round(2) => '╯' as u32,
            (false, true) if round(3) => '╰' as u32,
            _ => arms.letter(),
        }
    } else {
        match (
            is_corner,
            lines.styles[side_of(on, lines)],
            sideways,
            upright,
        ) {
            (false, LineStyle::Dashed, THIN, 0) => '╌' as u32,
            (false, LineStyle::Dashed, THICK, 0) => '╍' as u32,
            (false, LineStyle::Dashed, 0, THIN) => '╎' as u32,
            (false, LineStyle::Dashed, 0, THICK) => '╏' as u32,
            (false, LineStyle::Dotted, THIN, 0) => '┈' as u32,
            (false, LineStyle::Dotted, THICK, 0) => '┉' as u32,
            (false, LineStyle::Dotted, 0, THIN) => '┊' as u32,
            (false, LineStyle::Dotted, 0, THICK) => '┋' as u32,
            _ => arms.letter(),
        }
    };
    (arms, letter)
}

/// The quarters of a cell: the upper row and the lower one.
fn block(on: [[bool; 2]; 2]) -> char {
    match on {
        [[true, true], [true, true]] => '█',
        [[true, true], [true, false]] => '▛',
        [[true, true], [false, true]] => '▜',
        [[true, false], [true, true]] => '▙',
        [[false, true], [true, true]] => '▟',
        [[true, true], [false, false]] => '▀',
        [[false, false], [true, true]] => '▄',
        [[true, false], [true, false]] => '▌',
        [[false, true], [false, true]] => '▐',
        [[true, false], [false, true]] => '▚',
        [[false, true], [true, false]] => '▞',
        [[true, false], [false, false]] => '▘',
        [[false, true], [false, false]] => '▝',
        [[false, false], [true, false]] => '▖',
        [[false, false], [false, true]] => '▗',
        [[false, false], [false, false]] => ' ',
    }
}
