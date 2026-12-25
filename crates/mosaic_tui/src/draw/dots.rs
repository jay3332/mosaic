//! The dots of a drawing in one cell: braille for lines, and the characters for parts of a cell for areas.

use mosaic_paint::{IRect, Pixmap};

use super::Drawer;
use super::picture::straight;
use crate::color::{Depth, OWN, ansi, mix, unless_pale};
use crate::grid::{Cell, attr};

/// Dots in a cell.
pub(super) const ACROSS: i32 = 2;
pub(super) const DOWN: i32 = 4;

/// How much of a dot a line has to cover, of 255.
const SEEN: u32 = 108;

/// The bits of the dots of a braille character, row by row.
const BRAILLE: [u32; 8] = [0x01, 0x08, 0x02, 0x10, 0x04, 0x20, 0x40, 0x80];

/// Blocks, and the dots that they fill.
const BLOCKS: [(char, u8); 16] = [
    ('▀', 0b0000_1111),
    ('▂', 0b1100_0000),
    ('▆', 0b1111_1100),
    ('▌', 0b0101_0101),
    ('▘', 0b0000_0101),
    ('▝', 0b0000_1010),
    ('▖', 0b0101_0000),
    ('▗', 0b1010_0000),
    ('▚', 0b1010_0101),
    ('▞', 0b0101_1010),
    ('▛', 0b0101_1111),
    ('▜', 0b1010_1111),
    // What is left of others above, for where that has nothing in it.
    ('▄', 0b1111_0000),
    ('▐', 0b1010_1010),
    ('▙', 0b1111_0101),
    ('▟', 0b1111_1010),
];

/// How different the colors of a cell are where nobody would overlook it.
const EDGE: u32 = 40_000;

/// The same where something with a clear edge begins, such as a dark bar on a black page.
const CLEAR_EDGE: u32 = 8_000;

/// How different the colors of each dot are on average where a mixture would be another color rather than one between them.
const APART: u32 = 2_000;

/// A color, and how much of the dot it covers, of 255.
type Dot = (u32, u32);

impl Drawer<'_> {
    pub(super) fn put_dots(
        &mut self,
        x: i32,
        y: i32,
        part: IRect,
        [lines, areas, order]: [&Pixmap; 3],
    ) {
        let own = self.look.bg;
        let at = |pixels: &Pixmap, n: i32| {
            let (x, y) = ((x - part.left) * ACROSS, (y - part.top) * DOWN);
            straight(pixels.get(x + n % ACROSS, y + n / ACROSS))
        };
        let line: [Dot; 8] = std::array::from_fn(|n| match at(order, n as i32) {
            (color, a) if a >= 128 && color >> 24 < 128 => (0, 0),
            _ => at(lines, n as i32),
        });
        let has_few = self.look.depth <= Depth::Ansi;
        let area: [Dot; 8] = std::array::from_fn(|n| {
            let dot = at(areas, n as i32);
            if !has_few {
                return dot;
            }
            let (x, y) = ((x - part.left) * ACROSS, (y - part.top) * DOWN);
            let (color, a) = sharp(dot, areas, x + n as i32 % ACROSS, y + n as i32 / ACROSS);
            match self.look.depth {
                Depth::Ansi => (unless_pale(color), a),
                _ => (color, a),
            }
        });
        let has_line = line.iter().any(|(_, a)| *a >= SEEN);
        let has_area = area.iter().any(|(_, a)| *a > 0);
        if !has_line && !has_area {
            return;
        }
        self.grid.cut(y, x, x + 1);
        let Some(cell) = self.grid.get_mut(x, y) else {
            return;
        };
        let behind = if cell.bg == OWN { own } else { cell.bg };
        let strongest = area.iter().map(|(_, a)| *a).max().unwrap_or(0);
        if has_few && strongest < 128 {
            // Mixed with what is behind it, it would be one of the 16 colors that isn't meant.
            if has_line {
                *cell = braille(&line, cell.bg, behind);
            } else if let Some(letter) = shade(&area) {
                *cell = Cell {
                    text: letter as u32,
                    fg: tone(&area.map(|(color, _)| color), 0xff, false),
                    ..Cell::blank(cell.bg)
                };
            }
            return;
        }
        let dots = area.map(|(color, a)| mix(behind, color, a));
        // The edge of something is more than a line that ends beside it, but not more than one that is in front.
        let is_crossed = (0..8).any(|n| line[n].1 >= SEEN && area[n].1 >= SEEN);
        // Where every dot is either filled or not, no color is between two others.
        let is_sharp = area.iter().all(|(_, a)| matches!(a, 0..5 | 251..));
        let least = if is_sharp { CLEAR_EDGE } else { EDGE };
        let is_edge =
            area.iter().any(|(_, a)| *a < 128) && error(&dots, 0xff, mean(&dots, 0xff)) > least;
        if has_line && (is_crossed || !is_edge) {
            *cell = match has_area {
                true => {
                    let bg = mean(&dots, 0xff);
                    braille(&line, bg, bg)
                }
                false => braille(&line, cell.bg, behind),
            };
            return;
        }
        let whole = tone(&dots, 0xff, is_sharp);
        let mut best = (error(&dots, 0xff, whole), ' ', 0xff);
        for (letter, filled) in BLOCKS {
            let sum = error(&dots, filled, tone(&dots, filled, is_sharp))
                + error(&dots, !filled, tone(&dots, !filled, is_sharp));
            // Something simple is better than something a little nearer.
            if sum * 5 < best.0 * 4 && best.0 > 200 {
                best = (sum, letter, filled);
            }
        }
        let (_, mut letter, mut filled) = best;
        let is_empty = |which: u8| {
            (0..8).all(|n| which >> n & 1 == 0 || area[n].1 == 0)
                || is_sharp && tone(&dots, which, true) == behind
        };
        if letter == ' ' {
            // What looks like its surroundings is not to be painted: with few colors that would be black, not the terminal's.
            *cell = match is_sharp && whole == behind {
                true => Cell::blank(cell.bg),
                false => Cell {
                    attrs: attr::AREA,
                    ..Cell::blank(whole)
                },
            };
            return;
        }
        // What is behind it all may only look like its color, so nothing is painted there.
        if is_empty(filled)
            && let Some(other) = BLOCKS.iter().find(|(_, other)| *other == !filled)
        {
            (letter, filled) = *other;
        }
        if is_empty(filled) && cell.bg == OWN {
            // No character has just the rest of the cell, but letters and what is behind them can change places.
            *cell = Cell {
                text: letter as u32,
                fg: tone(&dots, !filled, is_sharp),
                attrs: attr::AREA | attr::REVERSE,
                ..Cell::blank(OWN)
            };
            return;
        }
        let fg = tone(&dots, filled, is_sharp);
        let bg = if is_empty(!filled) {
            cell.bg
        } else {
            tone(&dots, !filled, is_sharp)
        };
        if self.look.depth == Depth::Ansi && !is_empty(!filled) && ansi(fg) == ansi(bg) {
            // Two parts of the same gray aren't a line that has to be told from what is behind it.
            *cell = Cell {
                attrs: attr::AREA,
                ..Cell::blank(bg)
            };
            return;
        }
        *cell = Cell {
            text: letter as u32,
            fg,
            attrs: attr::AREA,
            ..Cell::blank(bg)
        };
    }
}

/// Lines in a cell, whose background is `bg`, in front of the color `behind`.
fn braille(line: &[Dot; 8], bg: u32, behind: u32) -> Cell {
    let mut letter = 0x2800;
    let mut seen = 0;
    for (n, (_, a)) in line.iter().enumerate() {
        if *a >= SEEN {
            letter |= BRAILLE[n];
            seen |= 1 << n;
        }
    }
    let strongest = line.iter().map(|(_, a)| *a).max().unwrap_or(255);
    // An edge of a line that isn't covered is not a line that can be seen through.
    let strength = if strongest > 160 { 255 } else { strongest };
    let color = mean(&line.map(|(color, _)| color), seen);
    Cell {
        text: letter,
        fg: mix(behind, color, strength),
        ..Cell::blank(bg)
    }
}

/// A dot without the soft edge of what covers it, which only many colors can show: it is in or out. What can be seen through
/// everywhere stays so.
fn sharp((color, a): Dot, areas: &Pixmap, x: i32, y: i32) -> Dot {
    if a == 255 {
        return (color, a);
    }
    let around = (-1..=1).flat_map(|down| (-1..=1).map(move |across| (x + across, y + down)));
    let most = around
        .map(|(x, y)| areas.get(x, y) >> 24)
        .max()
        .unwrap_or(a);
    if a * 2 >= most { (color, most) } else { (0, 0) }
}

/// The character for something that can be seen through, if most of a cell is covered by it.
fn shade(area: &[Dot; 8]) -> Option<char> {
    let covered = area.iter().filter(|(_, a)| *a > 0).count() as u32;
    let sum = area.iter().map(|(_, a)| *a).sum::<u32>();
    match sum.checked_div(covered) {
        Some(24..80) if covered >= 4 => Some('░'),
        Some(80..) if covered >= 4 => Some('▒'),
        _ => None,
    }
}

/// One color for some of them: the mean, or the most frequent one if they are `sharp` and that would be none of them.
fn tone(colors: &[u32; 8], which: u8, is_sharp: bool) -> u32 {
    let mean = mean(colors, which);
    if !is_sharp || error(colors, which, mean) < APART * which.count_ones() {
        return mean;
    }
    let chosen = || (0..8).filter(|n| which >> n & 1 != 0).map(|n| colors[n]);
    let mut best = (0, mean);
    for color in chosen() {
        let count = chosen().filter(|other| *other == color).count();
        if count > best.0 {
            best = (count, color);
        }
    }
    best.1
}

/// The mean of some of the colors.
fn mean(colors: &[u32; 8], which: u8) -> u32 {
    let count = which.count_ones().max(1);
    let sum = |shift: u32| {
        let all = colors
            .iter()
            .enumerate()
            .filter(|(n, _)| which >> n & 1 != 0);
        all.map(|(_, c)| c >> shift & 0xff).sum::<u32>()
    };
    [24, 16, 8].iter().fold(0xff, |out, &shift| {
        out | (((sum(shift) + count / 2) / count) << shift)
    })
}

/// How far some of the colors are from another.
fn error(colors: &[u32; 8], which: u8, from: u32) -> u32 {
    let all = colors
        .iter()
        .enumerate()
        .filter(|(n, _)| which >> n & 1 != 0);
    all.map(|(_, c)| {
        [24, 16, 8]
            .iter()
            .map(|&s| (c >> s & 0xff).abs_diff(from >> s & 0xff).pow(2))
            .sum::<u32>()
    })
    .sum()
}
