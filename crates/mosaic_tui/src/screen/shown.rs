//! What is in the cells, for whoever shows them in another way than a terminal.

use super::Screen;
use crate::color::{OWN, mix};
use crate::grid::{Cell, attr, text};

/// What a terminal shows in one cell, or in two for a wide character.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// How many cells are to the left of it.
    pub column: i32,
    /// How many are above it.
    pub row: i32,
    /// One or two.
    pub columns: i32,
    /// What one sees as one character. Empty if there is only a color.
    pub text: String,
    /// The color of the text, `0xRRGGBBff`.
    pub color: u32,
    /// The color behind it.
    pub behind: u32,
    /// Bold.
    pub bold: bool,
    /// Slanted.
    pub italic: bool,
    /// With a line under it, as links are, too.
    pub underline: bool,
    /// With a line through it.
    pub strike: bool,
}

impl Screen {
    /// All cells, row by row, with the colors of the terminal where the program has none of its own.
    pub fn shown(&self) -> impl Iterator<Item = Shown> + '_ {
        let width = self.back.width;
        (0..self.back.height).flat_map(move |row| {
            let cells = (0..).zip(self.back.row(row, 0, width));
            let cells = cells.filter(|(_, cell)| cell.text != text::REST);
            cells.map(move |(column, cell)| self.look_of(column, row, cell))
        })
    }

    fn look_of(&self, column: i32, row: i32, cell: &Cell) -> Shown {
        let own = |color, own| if color == OWN { own } else { color };
        let mut color = own(cell.fg, self.capabilities.foreground);
        let mut behind = own(cell.bg, self.capabilities.background);
        let has = |attr| cell.attrs & attr != 0;
        if has(attr::REVERSE) {
            (color, behind) = (behind, color);
        }
        if has(attr::DIM) {
            color = mix(behind, color, 153);
        }
        let text = match cell.text {
            text::BLANK => String::new(),
            t if text::is_picture(t) => String::new(),
            t if t & text::CLUSTER != 0 => self.clusters.get(t & !text::CLUSTER).to_owned(),
            t => char::from_u32(t).into_iter().collect(),
        };
        Shown {
            column,
            row,
            columns: 1 + i32::from(self.back.is_wide(column, row)),
            text,
            color,
            behind,
            bold: has(attr::BOLD),
            italic: has(attr::ITALIC),
            underline: has(attr::UNDERLINE) || cell.link != 0,
            strike: has(attr::STRIKE),
        }
    }
}

/// The parts of a cell that a character fills which terminals draw themselves, so that it meets its neighbours: blocks, and the dots of
/// Braille. Each has its left, top, right and bottom, from 0 to 1. None for all others.
pub fn block(letter: char) -> Option<Vec<[f32; 4]>> {
    let n = letter as u32;
    let one = |left, top, right, bottom| Some(vec![[left, top, right, bottom]]);
    match n {
        0x2580 => one(0.0, 0.0, 1.0, 0.5),
        0x2581..=0x2588 => one(0.0, 1.0 - (n - 0x2580) as f32 / 8.0, 1.0, 1.0),
        0x2589..=0x258F => one(0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0),
        0x2590 => one(0.5, 0.0, 1.0, 1.0),
        0x2594 => one(0.0, 0.0, 1.0, 0.125),
        0x2595 => one(0.875, 0.0, 1.0, 1.0),
        0x2596..=0x259F => {
            // Top left, top right, bottom left, bottom right.
            const PARTS: [u8; 10] = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];
            let bits = PARTS[(n - 0x2596) as usize];
            let parts = (0..4).filter(|k| bits >> k & 1 != 0);
            let parts = parts.map(|k| {
                let (left, top) = ((k % 2) as f32 / 2.0, (k / 2) as f32 / 2.0);
                [left, top, left + 0.5, top + 0.5]
            });
            Some(parts.collect())
        }
        0x2800..=0x28FF => {
            const DOTS: [(f32, f32); 8] = [
                (0.0, 0.0),
                (0.0, 1.0),
                (0.0, 2.0),
                (1.0, 0.0),
                (1.0, 1.0),
                (1.0, 2.0),
                (0.0, 3.0),
                (1.0, 3.0),
            ];
            let dots = (0..).zip(DOTS).filter(|(k, _)| (n - 0x2800) >> k & 1 != 0);
            let dots = dots.map(|(_, (left, top))| {
                let (left, top) = (0.15 + left * 0.5, 0.06 + top * 0.25);
                [left, top, left + 0.22, top + 0.1]
            });
            Some(dots.collect())
        }
        _ => None,
    }
}
