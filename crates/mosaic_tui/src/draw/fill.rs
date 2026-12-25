//! Filling boxes: whole cells, parts of cells, thin lines, dots and gradients.

use mosaic_paint::IRect;
use mosaic_scene::{CellsBox, Paint, Stop};

use super::border::{BLOCKS, is_flat, is_mark, strongest};
use super::lines::{Arms, THICK, THIN};
use super::{Drawer, common, contains};
use crate::color::{Depth, OWN, alpha, hue_apart, is_faint, is_quiet, is_tinted, mix, stands_out};
use crate::grid::{Cell, attr, text};
use crate::screen::{CELL_HEIGHT as HEIGHT, CELL_WIDTH as WIDTH};

/// Eighths of a cell from the left, and from the bottom.
const FROM_LEFT: [char; 9] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];
const FROM_BOTTOM: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// Something between two cells is at an edge if it is this near.
const NEAR: f32 = 1.0 / 16.0;

impl Drawer<'_> {
    pub(super) fn fill_box(&mut self, area: &CellsBox, paint: &Paint) {
        let is_new = std::mem::take(&mut self.is_new);
        self.filled = area.edges;
        match paint {
            // It is drawn with its border.
            Paint::Solid(color) if is_mark(area) => self.fill_cells(area, *color),
            Paint::Solid(color) if is_chip(area) => self.fill_chip(area, *color),
            Paint::Solid(color) if is_knob(area) => self.draw_knob(area, *color, area.opacity),
            Paint::Solid(color) if is_frame(area) && self.fill_frame(area, *color, is_new) => {}
            Paint::Solid(color) => {
                if !self.fill_thin(area, *color) && !(area.leaf && self.fill_parts(area, *color)) {
                    self.fill_lined(area, *color);
                }
            }
            paint => self.fill_gradient(area, paint),
        }
    }

    /// A line goes through the middle of its cells, so a color would be seen outside of the border as well. Where the border
    /// says enough, because the color is nearly that of what is behind it, there is none. False if it has to be there.
    fn fill_frame(&mut self, area: &CellsBox, color: u32, is_new: bool) -> bool {
        let part = common(&area.edges, &area.clip, self.grid.bounds());
        if alpha(color, area.opacity) != 255 || part.is_empty() {
            return false;
        }
        let own = self.look.bg;
        let is_plain = |cell: &Cell| {
            let behind = if cell.bg == OWN { own } else { cell.bg };
            is_quiet(color, behind) && !is_tinted(color, behind)
        };
        // A layer is in front of other things, so it is as the page is.
        let page = Cell::blank(*self.page);
        let corners = [
            (part.left, part.top),
            (part.right - 1, part.top),
            (part.left, part.bottom - 1),
            (part.right - 1, part.bottom - 1),
        ];
        let is_like_it = match is_new {
            true => is_plain(&page),
            false => corners
                .iter()
                .all(|&(x, y)| self.grid.get(x, y).is_some_and(is_plain)),
        };
        if !is_like_it {
            return false;
        }
        // It must not depend on other cells, as often only a part of a box is painted again.
        let around = if is_new {
            page
        } else {
            Cell::blank(self.around)
        };
        let e = area.edges;
        for y in part.top..part.bottom {
            self.grid.cut(y, part.left, part.right);
            let is_end = y == e.top || y == e.bottom - 1;
            let row = self.grid.row_mut(y, part.left, part.right);
            for (cell, x) in row.iter_mut().zip(part.left..) {
                // Half of the cells of its border are outside of it. Nothing else that is behind it is to be seen, not even
                // colors that a dialog has made dark.
                let is_border = is_end || x == e.left || x == e.right - 1;
                let behind = if cell.bg == OWN { own } else { cell.bg };
                let is_kept =
                    !is_new && is_plain(cell) && (is_border || hue_apart(color, behind) < 6);
                *cell = if is_kept {
                    Cell::blank(cell.bg)
                } else {
                    around
                };
            }
        }
        true
    }

    /// Fills a box that may have hairlines at some of its sides. They go through the middle of their cells, and half a cell of
    /// the color beyond a line would look like a mistake: such cells keep what is behind them.
    fn fill_lined(&mut self, area: &CellsBox, color: u32) {
        let inner = inside_of_lines(area);
        if inner == area.edges || inner.is_empty() {
            return self.fill_cells(area, color);
        }
        if area.blurs || alpha(color, area.opacity) == 255 {
            // Nothing of the letters that are behind it is left.
            let part = common(&area.edges, &area.clip, self.grid.bounds());
            for y in part.top..part.bottom {
                self.grid.cut(y, part.left, part.right);
                for cell in self.grid.row_mut(y, part.left, part.right) {
                    *cell = Cell::blank(cell.bg);
                }
            }
        }
        let inner = CellsBox {
            edges: inner,
            ..*area
        };
        self.fill_cells(&inner, color);
    }

    /// Fills whole cells.
    fn fill_cells(&mut self, area: &CellsBox, color: u32) {
        let bounds = self.grid.bounds();
        let part = common(&area.edges, &area.clip, bounds);
        let a = alpha(color, area.opacity);
        if a == 0 || part.is_empty() {
            return;
        }
        if common(&area.edges, &bounds, bounds) == bounds && self.groups.is_empty() {
            let own = self.look.bg;
            let behind = if self.around == OWN { own } else { self.around };
            self.around = mix(behind, color, a);
            if a == 255 {
                *self.page = color;
            }
        }
        if area.leaf && self.look.depth == Depth::None && self.fill_shaded(part, color, a) {
            return;
        }
        if a == 255 {
            // Most of a screen is painted like this.
            for y in part.top..part.bottom {
                self.grid.cut(y, part.left, part.right);
                self.grid
                    .row_mut(y, part.left, part.right)
                    .fill(Cell::blank(color));
            }
        } else {
            self.each_cell(part, area.blurs, |_| (color, a));
            // A little of a color over one line says that it is chosen, or under the pointer.
            if !area.blurs && area.edges.bottom - area.edges.top <= 3 {
                for y in part.top..part.bottom {
                    let row = self.grid.row_mut(y, part.left, part.right);
                    row.iter_mut().for_each(|cell| cell.attrs |= attr::MARK);
                }
            }
        }
    }

    /// Without colors, a box on another one that stands out as well, such as the thumb of a switch, would be lost. False if
    /// it isn't like that.
    fn fill_shaded(&mut self, part: IRect, color: u32, a: u32) -> bool {
        let page = if *self.page == OWN {
            self.look.bg
        } else {
            *self.page
        };
        let differs = |cell: &Cell| {
            cell.bg != OWN && stands_out(cell.bg, page) && stands_out(mix(cell.bg, color, a), page)
        };
        let is_on_other = (part.top..part.bottom)
            .all(|y| self.grid.row(y, part.left, part.right).iter().all(differs));
        if is_on_other {
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    self.put(x, y, '▒' as u32, color, 1.0);
                }
            }
        }
        is_on_other
    }

    /// Fills a box that is one line high, which has no room for all of its border. Where mostly that would tell it from what
    /// is behind it, it is filled with more of the color of the border: nearly all of a faint one, as that of a button, and a
    /// little of a strong one, as that of a field.
    fn fill_chip(&mut self, area: &CellsBox, color: u32) {
        let part = common(&area.edges, &area.clip, self.grid.bounds());
        let line = area.lines.map_or(0, |lines| strongest(&lines));
        let own = self.look.bg;
        self.each_cell(part, area.blurs, |cell| {
            let behind = if cell.bg == OWN { own } else { cell.bg };
            let filled = mix(behind, color, alpha(color, area.opacity));
            let color = if !is_quiet(filled, behind) {
                color
            } else if is_faint(line, filled) {
                // Still lighter or darker as that of the box is, under the pointer.
                mix(filled, line, 190)
            } else {
                mix(filled, line, 60)
            };
            (color, alpha(color, area.opacity))
        });
    }

    /// Paints something over cells. If it is opaque or blurs, nothing of the letters is left.
    fn each_cell(&mut self, part: IRect, blurs: bool, color: impl Fn(&Cell) -> (u32, u32)) {
        self.each_place(part, blurs, |_, _, cell| color(cell));
    }

    fn each_place(
        &mut self,
        part: IRect,
        blurs: bool,
        color: impl Fn(i32, i32, &Cell) -> (u32, u32),
    ) {
        let look = self.look;
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                let Some(&before) = self.grid.get(x, y) else {
                    continue;
                };
                let (color, a) = color(x, y, &before);
                if a == 0 && !blurs {
                    continue;
                }
                let behind = if before.bg == OWN { look.bg } else { before.bg };
                let bg = mix(behind, color, a);
                let mut cell = Cell::blank(bg);
                if a == 255 || blurs {
                    self.grid.cut(y, x, x + 1);
                } else if before.text != text::BLANK || before.attrs != 0 {
                    let fg = if before.fg == OWN { look.fg } else { before.fg };
                    cell = Cell {
                        fg: mix(fg, color, a),
                        bg,
                        attrs: before.attrs & !attr::MARK,
                        ..before
                    };
                }
                if let Some(place) = self.grid.get_mut(x, y) {
                    *place = cell;
                }
            }
        }
    }

    /// A round thing in two cells takes the middle of them, so that what it is on is seen at both sides.
    pub(super) fn draw_knob(&mut self, area: &CellsBox, color: u32, opacity: f32) {
        let e = area.edges;
        for (x, half) in [(e.left, '▐'), (e.left + 1, '▌')] {
            if contains(&area.clip, x, e.top) {
                self.put(x, e.top, half as u32, color, opacity);
            }
        }
    }

    /// Fills what is thinner than a cell as the program means it: a line, or a dot.
    fn fill_thin(&mut self, area: &CellsBox, color: u32) -> bool {
        let [width, height] = area.meant;
        let e = area.edges;
        let size = [
            if width > 0.0 {
                width
            } else {
                (e.right - e.left) as f32 * WIDTH
            },
            if height > 0.0 {
                height
            } else {
                (e.bottom - e.top) as f32 * HEIGHT
            },
        ];
        let is_round = area
            .radii
            .iter()
            .all(|r| *r >= size[0].min(size[1]) / 2.0 - 0.1);
        if is_round && size[0].max(size[1]) < HEIGHT && (size[0] - size[1]).abs() <= 4.0 {
            let letter = match size[0].max(size[1]) {
                ..4.5 => '·',
                ..7.5 => '•',
                _ => '●',
            };
            if contains(&area.clip, e.left, e.top) {
                self.put(e.left, e.top, letter as u32, color, area.opacity);
            }
            return true;
        }
        let part = common(&e, &area.clip, self.grid.bounds());
        if height > 0.0 && height < 8.0 && e.bottom - e.top == 1 {
            let weight = if height >= 3.0 { THICK } else { THIN };
            // Halves of cells, for a part of a whole.
            let from = (area.exact[0] * 2.0).round() as i32;
            let to = ((area.exact[2] * 2.0).round() as i32).max(from + 1);
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    // Without colors, what is done of something is a thicker line on that for all of it.
                    let has_line = |c: &Cell| matches!(c.text, 0x2500..0x2580);
                    let is_plain = self.look.depth == Depth::None
                        && !self.grid.get(x, y).is_some_and(has_line);
                    let mut arms = Arms::sideways(if is_plain { THIN } else { weight });
                    if from > x * 2 {
                        arms = arms.with(super::lines::LEFT, 0);
                    }
                    if to < x * 2 + 2 {
                        arms = arms.with(super::lines::RIGHT, 0);
                    }
                    if weight == THIN {
                        self.put_line(x, y, arms, arms.letter(), color, area.opacity);
                    } else if arms != Arms::default() {
                        self.put(x, y, arms.letter(), color, area.opacity);
                    }
                }
            }
            return true;
        }
        if width > 0.0 && width < 6.0 && e.right - e.left == 1 {
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    if width < 1.75 {
                        let arms = Arms::upright(THIN);
                        self.put_line(x, y, arms, arms.letter(), color, area.opacity);
                    } else {
                        let letter = FROM_LEFT[width.round() as usize];
                        self.put(x, y, letter as u32, color, area.opacity);
                    }
                }
            }
            return true;
        }
        false
    }

    /// Fills a box that starts or ends between cells with characters for parts of them. False if it doesn't.
    fn fill_parts(&mut self, area: &CellsBox, color: u32) -> bool {
        let [left, top, right, bottom] = area.exact;
        let is_between = |v: f32| (v - v.round()).abs() > NEAR;
        let upright = is_between(top) || is_between(bottom);
        if !upright && !is_between(left) && !is_between(right) {
            return false;
        }
        let (from, to) = if upright {
            (top, bottom)
        } else {
            (left, right)
        };
        let (first, end) = (
            from.floor() as i32,
            (to.ceil() as i32).max(from.floor() as i32 + 1),
        );
        let e = area.edges;
        for at in first..end {
            // How much of the cell is before it, and how much is up to its end, in eighths.
            let eighths = |v: f32| ((v - at as f32).clamp(0.0, 1.0) * 8.0).round() as usize;
            let (before, until) = (eighths(from), eighths(to));
            let cells = match upright {
                true => IRect {
                    top: at,
                    bottom: at + 1,
                    ..e
                },
                false => IRect {
                    left: at,
                    right: at + 1,
                    ..e
                },
            };
            if before == 0 && until == 8 {
                let whole = CellsBox {
                    edges: cells,
                    exact: [0.0; 4],
                    ..*area
                };
                self.fill_cells(&whole, color);
                continue;
            }
            // Something is always seen of it.
            let least = usize::from(first + 1 == end);
            let part = common(&cells, &area.clip, self.grid.bounds());
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    match (upright, before == 0) {
                        (false, true) => {
                            self.put_part(x, y, FROM_LEFT[until.max(least)], color, area.opacity)
                        }
                        (false, false) => {
                            self.put_rest(x, y, FROM_LEFT[before], color, area.opacity)
                        }
                        // From the bottom, the other way round.
                        (true, false) => {
                            let part = FROM_BOTTOM[(8 - before).max(least)];
                            self.put_part(x, y, part, color, area.opacity);
                        }
                        (true, true) => {
                            self.put_rest(x, y, FROM_BOTTOM[8 - until], color, area.opacity)
                        }
                    }
                }
            }
        }
        true
    }

    pub(super) fn put_part(&mut self, x: i32, y: i32, letter: char, color: u32, opacity: f32) {
        if letter != ' ' {
            self.put(x, y, letter as u32, color, opacity);
            if let Some(cell) = self.grid.get_mut(x, y) {
                cell.attrs |= attr::AREA;
            }
        }
    }

    /// Fills what a character leaves free: the character has the color that was there, or that of the neighbor whose
    /// end it already is.
    fn put_rest(&mut self, x: i32, y: i32, letter: char, color: u32, opacity: f32) {
        let a = alpha(color, opacity);
        let own = self.look.bg;
        self.grid.cut(y, x, x + 1);
        let Some(cell) = self.grid.get_mut(x, y) else {
            return;
        };
        let behind = if cell.bg == OWN { own } else { cell.bg };
        let is_end = FROM_LEFT
            .iter()
            .chain(&FROM_BOTTOM)
            .any(|c| *c as u32 == cell.text);
        if !is_end && matches!(letter, '▌' | '▄') {
            // The other half is there as a character too, which looks like the first half of the same thing.
            let other = if letter == '▌' { '▐' } else { '▀' };
            *cell = Cell {
                fg: mix(behind, color, a),
                text: other as u32,
                attrs: attr::AREA,
                ..Cell::blank(cell.bg)
            };
            return;
        }
        let fg = if is_end { cell.fg } else { behind };
        *cell = Cell {
            fg,
            text: if letter == ' ' {
                text::BLANK
            } else {
                letter as u32
            },
            attrs: attr::AREA,
            ..Cell::blank(mix(behind, color, a))
        };
    }

    fn fill_gradient(&mut self, area: &CellsBox, paint: &Paint) {
        let e = area.edges;
        let part = common(&e, &area.clip, self.grid.bounds());
        if part.is_empty() {
            return;
        }
        let size = (
            (e.right - e.left) as f32 * WIDTH,
            (e.bottom - e.top) as f32 * HEIGHT,
        );
        let opacity = area.opacity;
        self.each_place(part, area.blurs, |x, y, _| {
            let at = (
                ((x - e.left) as f32 + 0.5) * WIDTH,
                ((y - e.top) as f32 + 0.5) * HEIGHT,
            );
            let color = color_at(paint, at, size);
            (color, alpha(color, opacity))
        });
    }
}

/// Whether a box has thin lines all around, with room for what is in it.
fn is_frame(area: &CellsBox) -> bool {
    area.lines.as_ref().is_some_and(|lines| {
        let is_thin = lines.widths.iter().all(|w| *w > 0.0 && *w < BLOCKS);
        is_thin && lines.room == [true; 4]
    })
}

/// The cells of a box without those of hairlines that it has at some of its sides, but not at all of them.
fn inside_of_lines(area: &CellsBox) -> IRect {
    let e = area.edges;
    let Some(lines) = &area.lines else {
        return e;
    };
    let is_line = |n: usize| {
        lines.room[n]
            && lines.widths[n] > 0.0
            && lines.widths[n] < 2.0
            && lines.colors[n] & 0xff != 0
    };
    if (0..4).all(is_line) {
        return e;
    }
    let [top, right, bottom, left] = [0, 1, 2, 3].map(|n| i32::from(is_line(n)));
    IRect {
        left: e.left + left,
        top: e.top + top,
        right: e.right - right,
        bottom: e.bottom - bottom,
    }
}

/// Whether a box is a button or something like that: one line high, with a border that has no room above and below.
fn is_chip(area: &CellsBox) -> bool {
    let e = &area.edges;
    e.right - e.left > 3
        && area
            .lines
            .as_ref()
            .is_some_and(|lines| is_flat(area, lines))
}

/// Whether a box is round, and as high as a line: what is moved in a switch.
fn is_knob(area: &CellsBox) -> bool {
    let e = &area.edges;
    let is_round = area.radii.iter().all(|r| *r >= WIDTH);
    area.leaf && area.lines.is_none() && is_round && (e.right - e.left, e.bottom - e.top) == (2, 1)
}

/// The color of a gradient somewhere in a box of a size.
fn color_at(paint: &Paint, (x, y): (f32, f32), (width, height): (f32, f32)) -> u32 {
    match paint {
        Paint::Solid(color) => *color,
        Paint::Linear { angle, stops } => {
            let (sin, cos) = angle.to_radians().sin_cos();
            let length = (width * sin).abs() + (height * cos).abs();
            let along = (x - width / 2.0) * sin - (y - height / 2.0) * cos;
            along_stops(stops, along / length.max(1.0) + 0.5)
        }
        Paint::Radial {
            x: cx,
            y: cy,
            radius,
            stops,
        } => {
            let far = (x - cx * width).hypot(y - cy * height);
            along_stops(stops, far / (radius * width.max(height)).max(0.01))
        }
        Paint::Conic {
            x: cx,
            y: cy,
            angle,
            stops,
        } => {
            let turn = (x - cx * width).atan2(cy * height - y).to_degrees() - angle;
            along_stops(stops, turn.rem_euclid(360.0) / 360.0)
        }
        Paint::Layers(_) | Paint::Picture(_) => 0,
    }
}

fn along_stops(stops: &[Stop], at: f32) -> u32 {
    let next = stops.partition_point(|stop| stop.at <= at);
    let (Some(a), Some(b)) = (stops.get(next.max(1) - 1), stops.get(next)) else {
        return stops.last().map_or(0, |stop| stop.color);
    };
    if next == 0 {
        return a.color;
    }
    let part = (at - a.at) / (b.at - a.at).max(1e-6);
    let channel = |color: u32, shift: u32| (color >> shift & 0xff) as f32;
    let opacity = channel(a.color, 0) * (1.0 - part) + channel(b.color, 0) * part;
    if opacity < 0.5 {
        return 0;
    }
    // Colors count as much as they can be seen.
    let part = channel(b.color, 0) * part / opacity;
    [24, 16, 8]
        .iter()
        .fold(opacity.round() as u32, |sum, &shift| {
            let mixed = channel(a.color, shift) * (1.0 - part) + channel(b.color, shift) * part;
            sum | (mixed.round() as u32) << shift
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradients() {
        let stops = vec![
            Stop {
                color: 0xff00_00ff,
                at: 0.0,
            },
            Stop {
                color: 0x0000_ffff,
                at: 1.0,
            },
        ];
        let size = (100.0, 40.0);
        let linear = |angle| Paint::Linear {
            angle,
            stops: stops.clone(),
        };
        assert_eq!(color_at(&linear(90.0), (0.0, 5.0), size), 0xff00_00ff);
        assert_eq!(color_at(&linear(90.0), (100.0, 5.0), size), 0x0000_ffff);
        assert_eq!(color_at(&linear(90.0), (50.0, 30.0), size), 0x8000_80ff);
        assert_eq!(color_at(&linear(0.0), (50.0, 40.0), size), 0xff00_00ff);
        assert_eq!(color_at(&linear(180.0), (50.0, 40.0), size), 0x0000_ffff);
        let radial = Paint::Radial {
            x: 0.5,
            y: 0.5,
            radius: 0.5,
            stops: stops.clone(),
        };
        assert_eq!(color_at(&radial, (50.0, 20.0), size), 0xff00_00ff);
        assert_eq!(color_at(&radial, (0.0, 20.0), size), 0x0000_ffff);
        let conic = Paint::Conic {
            x: 0.5,
            y: 0.5,
            angle: 0.0,
            stops,
        };
        assert_eq!(color_at(&conic, (50.0, 40.0), size), 0x8000_80ff);
    }

    #[test]
    fn stops_without_opacity_have_no_color() {
        let stops = [
            Stop {
                color: 0x0000_0000,
                at: 0.25,
            },
            Stop {
                color: 0xffff_ffff,
                at: 0.75,
            },
        ];
        assert_eq!(along_stops(&stops, 0.1), 0);
        assert_eq!(along_stops(&stops, 0.5), 0xffff_ff80);
        assert_eq!(along_stops(&stops, 0.9), 0xffff_ffff);
        assert_eq!(along_stops(&[], 0.9), 0);
    }
}
