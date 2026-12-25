//! A terminal that understands what this crate sends, and nothing else: anything unknown is a mistake.

use std::collections::{BTreeSet, HashMap};

use super::widths::{NONE, WIDE};

/// A color of a cell.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Color {
    /// Whatever the terminal has.
    #[default]
    Own,
    /// One of the 256.
    Number(u8),
    /// `0xRRGGBB`
    Rgb(u32),
}

/// How letters look.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Pen {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub reverse: bool,
    pub hidden: bool,
    pub link: Option<String>,
}

/// A cell of the screen.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Cell {
    /// A character with everything that belongs to it. Empty for the second half of a wide one.
    pub text: String,
    pub pen: Pen,
    pub wide: bool,
}

impl Cell {
    fn blank(bg: Color) -> Self {
        Self {
            text: " ".into(),
            pen: Pen {
                bg,
                ..Pen::default()
            },
            wide: false,
        }
    }
}

/// Stands for a part of a picture.
const PLACE: char = '\u{10EEEE}';

/// A picture that was sent, with straight R, G, B, A.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// What the emulated terminal can do.
#[derive(Clone, Copy, Debug)]
pub struct Abilities {
    /// One character for a person is one for the terminal.
    pub joins: bool,
    /// Erases with the color that is on.
    pub erases_in_color: bool,
    pub repeats: bool,
    pub margins: bool,
    /// While lines don't wrap, marks for the letter in the last column go to the one before, as in tmux.
    pub slips: bool,
}

impl Default for Abilities {
    fn default() -> Self {
        Self {
            joins: true,
            erases_in_color: true,
            repeats: true,
            margins: true,
            slips: false,
        }
    }
}

#[derive(Clone)]
struct Page {
    cells: Vec<Cell>,
    cursor: (usize, usize),
}

/// The terminal.
#[derive(Clone)]
pub struct Emulator {
    pub width: usize,
    pub height: usize,
    pub can: Abilities,
    page: Page,
    /// The normal screen while the other one is shown.
    other: Option<Page>,
    /// Lines that went over the top of the normal screen.
    pub history: Vec<Vec<Cell>>,
    pub pen: Pen,
    rows: (usize, usize),
    columns: (usize, usize),
    pub modes: BTreeSet<u32>,
    pub title: String,
    titles: Vec<String>,
    pub cursor_style: u32,
    /// Flags for the keyboard that were pushed.
    pub keyboard: Vec<u32>,
    pub other_keys: u32,
    pub images: HashMap<u32, Image>,
    /// Pictures of iTerm2 or sixel: column, row, and their bytes.
    pub pictures: Vec<(usize, usize, Vec<u8>)>,
    pub bells: usize,
    pub clipboard: Vec<u8>,
    /// Questions that were asked.
    pub asked: Vec<String>,
    last: Option<char>,
    /// The column of the last letter, if the cursor is still behind it.
    written: Option<usize>,
    /// The next letter goes to the next line.
    is_full: bool,
    rest: Vec<u8>,
    transfer: Option<(u32, Image, Vec<u8>)>,
    /// Its size changes while a program writes, which can't know it at once.
    pub is_changing: bool,
}

impl Emulator {
    pub fn new(width: usize, height: usize) -> Self {
        Self::with(width, height, Abilities::default())
    }

    pub fn with(width: usize, height: usize, can: Abilities) -> Self {
        Self {
            width,
            height,
            can,
            page: Page {
                cells: vec![Cell::blank(Color::Own); width * height],
                cursor: (0, 0),
            },
            other: None,
            history: Vec::new(),
            pen: Pen::default(),
            rows: (0, height),
            columns: (0, width),
            modes: BTreeSet::from([7, 25]),
            title: String::new(),
            titles: Vec::new(),
            cursor_style: 0,
            keyboard: Vec::new(),
            other_keys: 0,
            images: HashMap::new(),
            pictures: Vec::new(),
            bells: 0,
            clipboard: Vec::new(),
            asked: Vec::new(),
            last: None,
            written: None,
            is_full: false,
            rest: Vec::new(),
            transfer: None,
            is_changing: false,
        }
    }

    pub fn cell(&self, x: usize, y: usize) -> &Cell {
        &self.page.cells[y * self.width + x]
    }

    pub fn cells(&self) -> &[Cell] {
        &self.page.cells
    }

    /// Where the cursor is, if it is shown.
    pub fn cursor(&self) -> Option<(usize, usize)> {
        self.modes.contains(&25).then_some(self.page.cursor)
    }

    pub fn position(&self) -> (usize, usize) {
        self.page.cursor
    }

    pub fn is_on_other_page(&self) -> bool {
        self.other.is_some()
    }

    /// A line, without the blank cells at its end.
    pub fn line(&self, y: usize) -> String {
        line_of(&self.page.cells[y * self.width..(y + 1) * self.width])
    }

    /// All lines, without the blank ones at the end.
    pub fn text(&self) -> String {
        let lines: Vec<String> = (0..self.height).map(|y| self.line(y)).collect();
        lines.join("\n").trim_end().to_owned()
    }

    /// The first place where something is written.
    pub fn find(&self, what: &str) -> Option<(usize, usize)> {
        (0..self.height).find_map(|y| {
            let line = &self.page.cells[y * self.width..(y + 1) * self.width];
            (0..self.width)
                .find(|x| line_of(&line[*x..]).starts_with(what))
                .map(|x| (x, y))
        })
    }

    /// What differs from another one, if anything.
    pub fn difference(&self, other: &Self) -> Option<String> {
        if self.cursor() != other.cursor() {
            return Some(format!(
                "cursors {:?} and {:?}",
                self.cursor(),
                other.cursor()
            ));
        }
        self.same_cells(other)
    }

    /// Fills in what real terminals don't print: some links, blank cells at the end of lines, and, in xterm, that a cell
    /// has no style if the one before it has one.
    #[cfg(unix)]
    pub fn take_unprinted(&mut self, other: &Self, is_xterm: bool) {
        let rows = self.page.cells.chunks_mut(self.width);
        for (row, theirs) in rows.zip(other.page.cells.chunks(self.width)) {
            let end = row.iter().rposition(|c| *c != Cell::blank(Color::Own));
            let end = end.map_or(0, |at| at + 1);
            for (at, (cell, theirs)) in row.iter_mut().zip(theirs).enumerate() {
                if at >= end && theirs.text == " " {
                    *cell = theirs.clone();
                } else if is_xterm
                    && theirs.pen
                        == (Pen {
                            link: theirs.pen.link.clone(),
                            ..Pen::default()
                        })
                {
                    cell.pen = theirs.pen.clone();
                } else if cell.pen.link.is_none() {
                    cell.pen.link.clone_from(&theirs.pen.link);
                }
            }
        }
    }

    /// The same without looking at the cursors.
    pub fn same_cells(&self, other: &Self) -> Option<String> {
        let pairs = self.page.cells.iter().zip(&other.page.cells);
        // The same picture can have another number.
        let is_same = |a: &Cell, b: &Cell| {
            a == b
                || a.text.starts_with(PLACE)
                    && (&a.text, a.pen.bg) == (&b.text, b.pen.bg)
                    && self.picture(a).is_some()
                    && self.picture(a) == other.picture(b)
        };
        let different: Vec<_> = pairs
            .enumerate()
            .filter(|(_, (a, b))| !is_same(a, b))
            .collect();
        let (at, (a, b)) = different.first()?;
        let (x, y) = (at % self.width, at / self.width);
        Some(format!(
            "{} cells differ, the first in column {x} of row {y}:\n{a:?}\n{b:?}\n\n{}\n\n{}",
            different.len(),
            self.text(),
            other.text()
        ))
    }

    /// The picture that a cell has a part of.
    fn picture(&self, cell: &Cell) -> Option<&Image> {
        match cell.pen.fg {
            Color::Number(n) => self.images.get(&n.into()),
            _ => None,
        }
    }

    /// Something else writes all over the screen.
    pub fn spoil(&mut self) {
        self.page.cells.fill(Cell {
            text: "#".into(),
            ..Cell::default()
        });
    }

    /// Takes over the cells of another one that differ from those of a third.
    pub fn merge(&mut self, other: &Self, base: &Self) {
        let all = self
            .page
            .cells
            .iter_mut()
            .zip(&other.page.cells)
            .zip(&base.page.cells);
        for ((cell, new), old) in all {
            if new != old {
                cell.clone_from(new);
            }
        }
    }

    /// Changes the size. Cells stay where they are, as in terminals that don't move lines.
    pub fn resize(&mut self, width: usize, height: usize) {
        let resized = |page: &Page, from: (usize, usize)| {
            let mut cells = vec![Cell::blank(Color::Own); width * height];
            for y in 0..height.min(from.1) {
                for x in 0..width.min(from.0) {
                    cells[y * width + x] = page.cells[y * from.0 + x].clone();
                }
            }
            let cursor = (page.cursor.0.min(width - 1), page.cursor.1.min(height - 1));
            Page { cells, cursor }
        };
        let from = (self.width, self.height);
        self.page = resized(&self.page, from);
        self.other = self.other.as_ref().map(|page| resized(page, from));
        (self.width, self.height) = (width, height);
        self.rows = (0, height);
        self.columns = (0, width);
        self.written = None;
    }

    /// Takes in bytes, which may end anywhere.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut bytes = [std::mem::take(&mut self.rest).as_slice(), bytes].concat();
        while !bytes.is_empty() {
            let Some(len) = self.step(&bytes) else {
                self.rest = bytes;
                return;
            };
            bytes.drain(..len);
        }
    }

    /// Whether nothing is unfinished.
    pub fn is_done(&self) -> bool {
        self.rest.is_empty() && self.transfer.is_none()
    }

    /// Takes in one thing. None if its end is missing.
    fn step(&mut self, bytes: &[u8]) -> Option<usize> {
        if bytes[0] < b' ' {
            self.is_full = false;
            self.written = None;
        }
        match bytes[0] {
            0x1b => return self.escape(bytes),
            b'\r' => self.page.cursor.0 = 0,
            b'\n' => self.line_feed(),
            8 => self.page.cursor.0 = self.page.cursor.0.saturating_sub(1),
            7 => self.bells += 1,
            b if b < 0x20 || b == 0x7f => panic!("unexpected control character {b:#x}"),
            // Many at once, as this is slow otherwise.
            0x20..0x7f => {
                let count = bytes
                    .iter()
                    .take_while(|b| (0x20..0x7f).contains(*b))
                    .count();
                bytes[..count].iter().for_each(|b| self.put(char::from(*b)));
                return Some(count);
            }
            b => {
                let len = match b {
                    0xc0..0xe0 => 2,
                    0xe0..0xf0 => 3,
                    0xf0..0xf8 => 4,
                    _ => panic!("not UTF-8: {b:#x}"),
                };
                let text = std::str::from_utf8(bytes.get(..len)?).expect("not UTF-8");
                self.put(text.chars().next()?);
                return Some(len);
            }
        }
        Some(1)
    }

    fn put(&mut self, c: char) {
        let code = c as u32;
        let is_in = |table: &[(u32, u32)]| {
            table.binary_search_by(|(a, b)| match () {
                () if *b < code => std::cmp::Ordering::Less,
                () if *a > code => std::cmp::Ordering::Greater,
                () => std::cmp::Ordering::Equal,
            })
        };
        let (x, y) = self.page.cursor;
        let wraps = self.modes.contains(&7);
        let before = match self.written {
            Some(at) if self.can.slips && !wraps => self.slipped(at, y),
            written => written,
        };
        let joins = self.can.joins || self.modes.contains(&2027);
        let belongs = is_in(NONE).is_ok()
            || joins && {
                let text = before.map_or("", |x| self.cell(x, y).text.as_str());
                let flag = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
                text.ends_with('\u{200D}')
                    || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
                        && WIDE.iter().any(|(a, b)| {
                            let first = text.chars().next().map_or(0, |c| c as u32);
                            (*a..=*b).contains(&first) && first >= 0x2600
                        })
                    || flag(c) && text.chars().count() == 1 && text.chars().all(flag)
            };
        if belongs {
            if let Some(at) = before {
                let was_wide = self.cell(at, y).wide;
                let bg = self.pen.bg;
                let cell = self.cell_mut(at, y);
                cell.text.push(c);
                let grows = joins && (c == '\u{FE0F}' || ('\u{1F1E6}'..='\u{1F1FF}').contains(&c));
                if grows && !was_wide && at + 1 < self.width {
                    self.cell_mut(at, y).wide = true;
                    let pen = self.cell(at, y).pen.clone();
                    self.clear_cell(at + 1, y, bg);
                    *self.cell_mut(at + 1, y) = Cell {
                        text: String::new(),
                        pen,
                        wide: false,
                    };
                    self.page.cursor.0 = (at + 2).min(self.width - 1);
                }
            }
            return;
        }
        let wide = is_in(WIDE).is_ok();
        if wraps && std::mem::take(&mut self.is_full) {
            // Only what isn't a program for terminals may count on that.
            assert!(self.other.is_none(), "letters that wrap");
            self.page.cursor.0 = 0;
            self.line_feed();
            return self.put(c);
        }
        self.is_full = wraps && x + 1 + usize::from(wide) == self.width;
        if wide && x + 1 >= self.width && self.is_changing {
            return;
        }
        if wide && x + 1 >= self.width {
            // There is no room for it, and terminals do different things.
            panic!("a wide character in the last column");
        }
        let mut pen = self.pen.clone();
        if c == ' ' && !(pen.underline || pen.strike || pen.reverse) {
            // Nobody sees the rest.
            pen = Pen {
                bg: pen.bg,
                link: pen.link,
                ..Pen::default()
            };
        }
        self.clear_cell(x, y, Color::Own);
        if wide {
            self.clear_cell(x + 1, y, Color::Own);
            *self.cell_mut(x + 1, y) = Cell {
                text: String::new(),
                pen: pen.clone(),
                wide: false,
            };
        }
        *self.cell_mut(x, y) = Cell {
            text: c.into(),
            pen,
            wide,
        };
        self.page.cursor.0 = (x + 1 + usize::from(wide)).min(self.width - 1);
        self.last = Some(c);
        self.written = Some(x);
    }

    /// Where the marks for a letter go in tmux: to the cell before the cursor, which stays in the last column.
    fn slipped(&self, at: usize, y: usize) -> Option<usize> {
        let is_wide = self.cell(at, y).wide;
        match at + 1 + usize::from(is_wide) == self.width {
            false => Some(at),
            // The cell before is the first half of the letter, and only the second one would do.
            true if is_wide => None,
            true => {
                let before = at.checked_sub(1)?;
                let is_half = self.cell(before, y).text.is_empty();
                before.checked_sub(usize::from(is_half))
            }
        }
    }

    fn cell_mut(&mut self, x: usize, y: usize) -> &mut Cell {
        &mut self.page.cells[y * self.width + x]
    }

    /// Clears a cell. Terminals don't agree on what is left of a wide character whose other half it was, so that has to
    /// be written again.
    fn clear_cell(&mut self, x: usize, y: usize, bg: Color) {
        if self.cell(x, y).text.is_empty() && x > 0 {
            self.cell_mut(x - 1, y).text = "?".into();
            self.cell_mut(x - 1, y).wide = false;
        }
        if self.cell(x, y).wide && x + 1 < self.width {
            self.cell_mut(x + 1, y).text = "?".into();
        }
        *self.cell_mut(x, y) = Cell::blank(bg);
    }

    fn erase(&mut self, from: usize, to: usize, y: usize) {
        let bg = if self.can.erases_in_color {
            self.pen.bg
        } else {
            Color::Own
        };
        (from..to.min(self.width)).for_each(|x| self.clear_cell(x, y, bg));
    }

    fn line_feed(&mut self) {
        self.is_full = false;
        if self.page.cursor.1 + 1 < self.rows.1 {
            self.page.cursor.1 += 1;
        } else {
            self.scroll(1);
        }
    }

    /// Up, or down if it is negative.
    fn scroll(&mut self, by: isize) {
        let (top, bottom) = self.rows;
        let (left, right) = self.columns;
        if self.other.is_none() && by > 0 && top == 0 && self.columns == (0, self.width) {
            for y in 0..(by as usize).min(bottom) {
                self.history
                    .push(self.page.cells[y * self.width..(y + 1) * self.width].to_vec());
            }
        }
        let bg = if self.can.erases_in_color {
            self.pen.bg
        } else {
            Color::Own
        };
        let old = self.page.cells.clone();
        for y in top..bottom {
            let from = y as isize + by;
            for x in left..right {
                *self.cell_mut(x, y) = match (top as isize..bottom as isize).contains(&from) {
                    true => old[from as usize * self.width + x].clone(),
                    false => Cell::blank(bg),
                };
            }
        }
    }

    fn escape(&mut self, bytes: &[u8]) -> Option<usize> {
        match bytes.get(1)? {
            b'[' => {
                let end = 2 + bytes[2..].iter().position(|b| (0x40..0x7f).contains(b))?;
                let body = std::str::from_utf8(&bytes[2..end]).expect("a broken sequence");
                self.control(body, bytes[end]);
                Some(end + 1)
            }
            kind @ (b']' | b'P' | b'_') => {
                let mut ends = (2..bytes.len()).filter(|n| {
                    bytes[*n..].starts_with(b"\x1b\\") || *kind == b']' && bytes[*n] == 7
                });
                let end = ends.next()?;
                self.string(*kind, &bytes[2..end]);
                Some(end + if bytes[end] == 7 { 1 } else { 2 })
            }
            b'\\' => Some(2),
            other => panic!("unexpected Escape and {:?}", char::from(*other)),
        }
    }

    fn control(&mut self, body: &str, last: u8) {
        let mut name: String = body
            .chars()
            .filter(|c| !c.is_ascii_digit() && !matches!(c, ';' | ':'))
            .collect();
        name.push(char::from(last));
        let params: Vec<usize> = body
            .trim_start_matches(['?', '>', '<', '='])
            .trim_end_matches([' ', '$', '!'])
            .split(';')
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        let one = params[0].max(1);
        let (x, y) = self.page.cursor;
        match name.as_str() {
            "A" => self.page.cursor.1 = y.saturating_sub(one),
            "B" => self.page.cursor.1 = (y + one).min(self.height - 1),
            "C" => self.page.cursor.0 = (x + one).min(self.width - 1),
            "D" => self.page.cursor.0 = x.saturating_sub(one),
            "H" => {
                let column = params.get(1).copied().unwrap_or(1).max(1);
                assert!(
                    self.is_changing || one <= self.height && column <= self.width,
                    "outside: {body}H"
                );
                self.page.cursor = (column.min(self.width) - 1, one.min(self.height) - 1);
            }
            "J" if params[0] == 2 => (0..self.height).for_each(|y| self.erase(0, self.width, y)),
            "J" if params[0] == 0 => {
                self.erase(x, self.width, y);
                (y + 1..self.height).for_each(|y| self.erase(0, self.width, y));
            }
            "K" if params[0] == 0 => self.erase(x, self.width, y),
            "X" => self.erase(x, x + one, y),
            "b" => {
                assert!(self.can.repeats);
                let last = self.last.expect("nothing to repeat");
                (0..one).for_each(|_| self.put(last));
            }
            "r" => {
                let bottom = params.get(1).copied().unwrap_or(0);
                self.rows = (one - 1, if bottom == 0 { self.height } else { bottom });
                if self.is_changing && (self.rows.1 > self.height || one >= self.rows.1) {
                    self.rows = (0, self.height);
                }
                assert!(self.rows.0 + 1 < self.rows.1 && self.rows.1 <= self.height);
                self.page.cursor = (0, 0);
            }
            "s" => {
                assert!(self.modes.contains(&69));
                self.columns = (params[0] - 1, params[1]);
                if self.is_changing && self.columns.1 > self.width {
                    self.columns = (0, self.width);
                }
                self.page.cursor = (0, 0);
            }
            "S" => self.scroll(one as isize),
            "T" => self.scroll(-(one as isize)),
            "m" => self.style(body),
            "?h" | "?l" => {
                for mode in params {
                    self.mode(mode as u32, last == b'h');
                }
            }
            " q" => self.cursor_style = params[0] as u32,
            ">u" => self.keyboard.push(params[0] as u32),
            "<u" => drop(self.keyboard.pop().expect("nothing to pop")),
            ">m" => self.other_keys = params.get(1).map_or(0, |n| *n as u32),
            "t" if params[0] == 22 => self.titles.push(self.title.clone()),
            "t" if params[0] == 23 => self.title = self.titles.pop().expect("no title"),
            "c" | "n" | "?u" | ">q" | "?$p" | "t" => {
                self.asked.push(format!("{body}{}", char::from(last)));
            }
            _ => panic!("unexpected sequence {body:?} {:?}", char::from(last)),
        }
    }

    fn mode(&mut self, mode: u32, on: bool) {
        // 1034 only comes from the shell of macOS.
        const KNOWN: [u32; 15] = [
            7, 25, 69, 1000, 1002, 1003, 1004, 1006, 1016, 1034, 1049, 2004, 2026, 2027, 2031,
        ];
        assert!(KNOWN.contains(&mode), "unknown mode {mode}");
        assert!(mode != 69 || self.can.margins);
        if on {
            self.modes.insert(mode);
        } else {
            self.modes.remove(&mode);
        }
        if mode == 69 {
            self.columns = (0, self.width);
        }
        if mode == 1049 && on != self.other.is_some() {
            if let Some(page) = self.other.take() {
                self.page = page;
            } else {
                let blank = Page {
                    cells: vec![Cell::blank(Color::Own); self.width * self.height],
                    cursor: self.page.cursor,
                };
                self.other = Some(std::mem::replace(&mut self.page, blank));
            }
        }
    }

    fn style(&mut self, body: &str) {
        // Our programs only send semicolons, but some terminals print both.
        let numbers: Vec<u32> = body
            .split([';', ':'])
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        let mut rest = &numbers[..];
        while let [n, tail @ ..] = rest {
            rest = tail;
            let color = |rest: &mut &[u32]| match **rest {
                [5, n, ref tail @ ..] => {
                    *rest = tail;
                    Color::Number(n as u8)
                }
                [2, r, g, b, ref tail @ ..] => {
                    *rest = tail;
                    Color::Rgb(r << 16 | g << 8 | b)
                }
                _ => panic!("unexpected color {body:?}"),
            };
            let pen = &mut self.pen;
            match n {
                0 => {
                    let link = pen.link.take();
                    *pen = Pen {
                        link,
                        ..Pen::default()
                    };
                }
                1 => pen.bold = true,
                2 => pen.dim = true,
                3 => pen.italic = true,
                4 => pen.underline = true,
                7 => pen.reverse = true,
                8 => pen.hidden = true,
                9 => pen.strike = true,
                22 => (pen.bold, pen.dim) = (false, false),
                23 => pen.italic = false,
                24 => pen.underline = false,
                27 => pen.reverse = false,
                29 => pen.strike = false,
                30..=37 => pen.fg = Color::Number(*n as u8 - 30),
                38 => pen.fg = color(&mut rest),
                39 => pen.fg = Color::Own,
                40..=47 => pen.bg = Color::Number(*n as u8 - 40),
                48 => pen.bg = color(&mut rest),
                49 => pen.bg = Color::Own,
                90..=97 => pen.fg = Color::Number(*n as u8 - 82),
                100..=107 => pen.bg = Color::Number(*n as u8 - 92),
                _ => panic!("unexpected style {body:?}"),
            }
        }
    }

    fn string(&mut self, kind: u8, content: &[u8]) {
        let text = String::from_utf8_lossy(content).into_owned();
        match (kind, text.split_once(';')) {
            (b']', Some(("8", rest))) => {
                let (_, to) = rest.split_once(';').expect("a broken link");
                self.pen.link = (!to.is_empty()).then(|| to.to_owned());
            }
            (b']', Some(("2", title))) => self.title = title.to_owned(),
            (b']', Some((n, "?"))) => self.asked.push(format!("]{n}")),
            (b']', Some(("52", data))) => match data.split_once(';') {
                Some((_, "?")) => self.asked.push("]52".into()),
                Some((_, data)) => self.clipboard = decode(data),
                None => panic!("a broken clipboard"),
            },
            (b']', Some(("1337", _))) => {
                self.pictures
                    .push((self.page.cursor.0, self.page.cursor.1, content.to_vec()));
            }
            (b'P', _) if text == "$qm" => self.asked.push("P$qm".into()),
            (b'P', _) if text.starts_with("0;1q") => {
                self.pictures
                    .push((self.page.cursor.0, self.page.cursor.1, content.to_vec()));
            }
            (b'_', Some((head, data))) => self.graphics(head, data),
            (b'_', None) => self.graphics(&text, ""),
            _ => panic!("unexpected string {text:?}"),
        }
    }

    /// The protocol of Kitty.
    fn graphics(&mut self, head: &str, data: &str) {
        let head = head.strip_prefix('G').expect("not graphics");
        let keys: HashMap<&str, &str> = head
            .split(',')
            .filter_map(|part| part.split_once('='))
            .collect();
        let number = |key: &str| {
            keys.get(key)
                .map_or(0, |v| v.parse().expect("not a number"))
        };
        match keys.get("a").copied() {
            Some("p") => {
                assert!(self.images.contains_key(&number("i")), "no such picture");
                assert!(number("U") == 1 && number("c") > 0 && number("r") > 0);
                return;
            }
            Some("d") => {
                self.images.remove(&number("i"));
                return;
            }
            Some("t") => {
                assert!(self.transfer.is_none() && number("f") == 32);
                let image = Image {
                    width: number("s"),
                    height: number("v"),
                    pixels: Vec::new(),
                };
                self.transfer = Some((number("i"), image, Vec::new()));
            }
            None => {}
            other => panic!("unexpected action {other:?}"),
        }
        let transfer = self.transfer.as_mut().expect("nothing was started");
        assert!(data.len() <= 4096);
        transfer.2.extend_from_slice(data.as_bytes());
        if number("m") == 0 {
            let (id, mut image, data) = self.transfer.take().expect("just used");
            image.pixels = decode(&String::from_utf8(data).expect("not base64"));
            assert_eq!(
                image.pixels.len(),
                (image.width * image.height * 4) as usize
            );
            self.images.insert(id, image);
        }
    }
}

fn line_of(cells: &[Cell]) -> String {
    let text: String = cells.iter().map(|cell| cell.text.as_str()).collect();
    text.trim_end().to_owned()
}

fn decode(text: &str) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut bits, mut count) = (0_u32, 0);
    for b in text.bytes().filter(|b| *b != b'=') {
        let n = LETTERS.iter().position(|l| *l == b).expect("not base64");
        bits = bits << 6 | n as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}
