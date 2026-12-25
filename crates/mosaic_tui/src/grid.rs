//! A screen full of cells.

use std::collections::HashMap;

use mosaic_paint::IRect;

use crate::color::OWN;

/// Bold and the like.
pub(crate) mod attr {
    pub const BOLD: u16 = 1;
    pub const DIM: u16 = 2;
    pub const ITALIC: u16 = 4;
    pub const UNDERLINE: u16 = 8;
    pub const STRIKE: u16 = 16;
    pub const REVERSE: u16 = 32;
    /// Selected: only matters without colors.
    pub const MARK: u16 = 64;
    /// Mostly transparent, as what is disabled: only matters with few colors.
    pub const FADED: u16 = 128;
    /// A part of an area, so that both of its colors are what something is filled with: only matters with few colors.
    pub const AREA: u16 = 256;
    /// What terminals are told.
    pub const SHOWN: u16 = BOLD | DIM | ITALIC | UNDERLINE | STRIKE | REVERSE;
    /// The rest tells which layer a line belongs to, so that only lines of one join. 0: not a line.
    pub const LAYER: u32 = 9;
}

/// What a cell holds.
pub(crate) mod text {
    /// Nothing, or a space.
    pub const BLANK: u32 = 0;
    /// The second half of what is in the cell before.
    pub const REST: u32 = u32::MAX;
    /// A part of a picture: its number, the row and the column.
    pub const PICTURE: u32 = 0x4000_0000;
    /// Several characters, by their number.
    pub const CLUSTER: u32 = 0x8000_0000;

    pub const fn is_picture(text: u32) -> bool {
        text & (PICTURE | CLUSTER) == PICTURE
    }

    pub const fn picture(number: u8, row: u32, column: u32) -> u32 {
        PICTURE | (number as u32) << 22 | (row & 0x3ff) << 12 | column & 0xfff
    }

    /// Number, row and column.
    pub const fn picture_parts(text: u32) -> (u8, u32, u32) {
        ((text >> 22) as u8, text >> 12 & 0x3ff, text & 0xfff)
    }
}

/// One cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Cell {
    /// A character, or one of [`text`].
    pub text: u32,
    /// `0xRRGGBBff`, or [`OWN`].
    pub fg: u32,
    /// The same.
    pub bg: u32,
    /// See [`attr`].
    pub attrs: u16,
    /// Number of the address it leads to, or 0.
    pub link: u16,
}

impl Cell {
    pub const fn blank(bg: u32) -> Self {
        Self {
            text: text::BLANK,
            fg: OWN,
            bg,
            attrs: 0,
            link: 0,
        }
    }

    /// Which layer the line in it belongs to, or 0.
    pub const fn layer(self) -> u8 {
        (self.attrs >> attr::LAYER) as u8
    }
}

/// Strings with numbers.
#[derive(Default)]
pub(crate) struct Names {
    list: Vec<Box<str>>,
    numbers: HashMap<Box<str>, u32>,
}

impl Names {
    /// The number of a string.
    pub fn number(&mut self, name: &str) -> u32 {
        if let Some(&number) = self.numbers.get(name) {
            return number;
        }
        let number = self.list.len() as u32;
        self.list.push(name.into());
        self.numbers.insert(name.into(), number);
        number
    }

    pub fn get(&self, number: u32) -> &str {
        self.list.get(number as usize).map_or("", |name| name)
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }
}

/// Cells in rows.
#[derive(Default)]
pub(crate) struct Grid {
    pub width: i32,
    pub height: i32,
    pub cells: Vec<Cell>,
}

impl Grid {
    /// Changes the size. Everything is blank then.
    pub fn reset(&mut self, width: i32, height: i32) {
        self.width = width.clamp(0, 0xfff);
        self.height = height.clamp(0, 0x3ff);
        self.cells.clear();
        let count = (self.width * self.height) as usize;
        self.cells.resize(count, Cell::blank(OWN));
    }

    pub fn bounds(&self) -> IRect {
        IRect {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        }
    }

    /// Cells of a row. The part must be inside.
    pub fn row(&self, y: i32, left: i32, right: i32) -> &[Cell] {
        let at = (y * self.width) as usize;
        &self.cells[at + left as usize..at + right as usize]
    }

    pub fn row_mut(&mut self, y: i32, left: i32, right: i32) -> &mut [Cell] {
        let at = (y * self.width) as usize;
        &mut self.cells[at + left as usize..at + right as usize]
    }

    pub fn get(&self, x: i32, y: i32) -> Option<&Cell> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        self.cells.get((y * self.width + x) as usize)
    }

    pub fn get_mut(&mut self, x: i32, y: i32) -> Option<&mut Cell> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        self.cells.get_mut((y * self.width + x) as usize)
    }

    /// Whether what is in a cell goes on in the next one.
    pub fn is_wide(&self, x: i32, y: i32) -> bool {
        self.get(x + 1, y).is_some_and(|c| c.text == text::REST)
    }

    /// Something else is going to be in the cells `left..right` of a row: what is only half in them goes away.
    pub fn cut(&mut self, y: i32, left: i32, right: i32) {
        if left >= right {
            return;
        }
        if self.get(left, y).is_some_and(|c| c.text == text::REST)
            && let Some(first) = self.get_mut(left - 1, y)
        {
            first.text = text::BLANK;
        }
        if let Some(rest) = self.get_mut(right, y)
            && rest.text == text::REST
        {
            rest.text = text::BLANK;
        }
    }

    /// Moves what is in an area. Cells that nothing moves to keep what they had. Wide characters that are cut in halves
    /// go away.
    pub fn shift(&mut self, area: IRect, dx: i32, dy: i32) {
        let area = area.intersect(&self.bounds());
        let to = IRect {
            left: (area.left + dx).max(area.left),
            top: (area.top + dy).max(area.top),
            right: (area.right + dx).min(area.right),
            bottom: (area.bottom + dy).min(area.bottom),
        };
        if to.is_empty() {
            return;
        }
        let len = (to.right - to.left) as usize;
        let mut copy = |y: i32| {
            let is_rest = |x, y| self.get(x, y).is_some_and(|c| c.text == text::REST);
            // Halves that stay behind, or lose the other one.
            let halves = [
                (to.left, is_rest(to.left - dx, y - dy)),
                (to.right - 1, is_rest(to.right - dx, y - dy)),
                (to.left - 1, is_rest(to.left, y)),
                (to.right, is_rest(to.right, y)),
            ];
            let from = ((y - dy) * self.width + to.left - dx) as usize;
            self.cells
                .copy_within(from..from + len, (y * self.width + to.left) as usize);
            for (x, is_half) in halves {
                if is_half && let Some(cell) = self.get_mut(x, y) {
                    cell.text = text::BLANK;
                }
            }
        };
        if dy > 0 {
            (to.top..to.bottom).rev().for_each(&mut copy);
        } else {
            (to.top..to.bottom).for_each(&mut copy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(grid: &Grid) -> Vec<String> {
        let letter = |c: &Cell| match c.text {
            text::BLANK => '.',
            text::REST => '-',
            c => char::from_u32(c).unwrap(),
        };
        let rows = grid.cells.chunks(grid.width as usize);
        rows.map(|row| row.iter().map(letter).collect()).collect()
    }

    fn grid(rows: &[&str]) -> Grid {
        let mut grid = Grid::default();
        grid.reset(rows[0].len() as i32, rows.len() as i32);
        for (cell, c) in grid.cells.iter_mut().zip(rows.concat().chars()) {
            cell.text = match c {
                '.' => text::BLANK,
                '-' => text::REST,
                c => c as u32,
            };
        }
        grid
    }

    #[test]
    fn shifting() {
        let area = |left, top, right, bottom| IRect {
            left,
            top,
            right,
            bottom,
        };
        let mut g = grid(&["abcd", "efgh", "ijkl"]);
        g.shift(area(1, 0, 3, 3), 0, -1);
        assert_eq!(letters(&g), ["afgd", "ejkh", "ijkl"]);
        g.shift(area(0, 0, 4, 3), 1, 1);
        assert_eq!(letters(&g), ["afgd", "eafg", "iejk"]);
        // A picture in the first two columns loses its first half, and one that ends outside its second.
        let mut g = grid(&["W-ab", "cdW-"]);
        g.shift(area(0, 0, 4, 2), -1, 0);
        assert_eq!(letters(&g), [".abb", "dW-."]);
    }

    #[test]
    fn cutting() {
        let mut g = grid(&["aW-b"]);
        g.cut(0, 2, 3);
        assert_eq!(letters(&g), ["a.-b"]);
        let mut g = grid(&["aW-b"]);
        g.cut(0, 0, 2);
        assert_eq!(letters(&g), ["aW.b"]);
    }

    #[test]
    fn pictures_fit() {
        let t = text::picture(255, 1023, 4095);
        assert!(text::is_picture(t));
        assert_eq!(text::picture_parts(t), (255, 1023, 4095));
        assert!(!text::is_picture(text::REST));
        assert!(!text::is_picture('😀' as u32));
        assert!(!text::is_picture(text::CLUSTER | 5));
    }
}
