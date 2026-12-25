//! Bytes for a terminal, as few as possible.

use crate::color::{
    Depth, OWN, ansi, brightness, indexed, is_dark, is_near, is_tinted, readable, stands_out,
};
use crate::draw::Look;
use crate::grid::{Cell, attr, text};

/// A color of the 256 or 16 in a cell: its number, and this. Others end with `ff`.
const NUMBERED: u32 = 1;

/// Whether one of the 16 colors isn't black, gray or white.
fn has_hue(n: u32) -> bool {
    !matches!(n, 0 | 7 | 8 | 15)
}

/// What a cell looks like in the end, with the colors that the terminal has.
pub(super) fn reduce(cell: &Cell, look: &Look, page: u32) -> Cell {
    let mut out = *cell;
    out.attrs &= attr::SHOWN;
    match look.depth {
        Depth::True => {}
        Depth::Indexed => {
            out.fg = numbered(out.fg, indexed);
            out.bg = numbered(out.bg, indexed);
        }
        Depth::Ansi => {
            let is_area = cell.attrs & attr::AREA != 0;
            let page_color = if page == OWN { look.bg } else { page };
            out.bg = if out.text == '▀' as u32 && !is_area {
                // A part of a picture.
                numbered(out.bg, ansi)
            } else {
                filled(cell, cell.bg, look)
            };
            out.fg = match is_area {
                true => filled(cell, cell.fg, look),
                false => numbered(cell.fg, ansi),
            };
            let page = numbered(page_color, ansi);
            // The inside of a gray bar has to be as visible as its end.
            let is_inside = is_area
                && out.text == text::BLANK
                && cell.bg != OWN
                && !is_near(cell.bg, page_color);
            let is_marked = cell.attrs & attr::MARK != 0 || is_inside;
            if is_marked && (out.bg == OWN || out.bg == page) {
                // So few colors have none for something a little lighter or darker.
                let n = if is_dark(look.bg) { 8 } else { 7 };
                out.bg = n << 8 | NUMBERED;
            }
            let behind = if out.bg == OWN {
                numbered(look.bg, ansi)
            } else {
                out.bg
            };
            if out.fg == OWN || cell.fg == cell.bg {
                // It is made for what is behind it, or not meant to be seen.
            } else if is_area && (has_hue(out.fg >> 8) || cell.attrs & attr::MARK != 0) {
                // A part that is as good as the same as the rest of it, or the end of something that is as gray as what is
                // marked around it. Its middle can't be told from that either.
            } else if is_shape(out.text) && matches!((out.fg >> 8, behind >> 8), (3 | 11, 7 | 15)) {
                // Nobody has to read a dot, so it doesn't become black, but a light yellow could be overlooked.
                out.fg = 3 << 8 | NUMBERED;
            } else if !is_block(out.text) {
                out.fg =
                    u32::from(readable((out.fg >> 8) as u8, (behind >> 8) as u8)) << 8 | NUMBERED;
            } else if out.fg == behind {
                // A line that can hardly be told from what is behind it has to stay visible, but doesn't become loud.
                let n = match behind >> 8 {
                    0 | 7 => 8,
                    15 => 7,
                    _ => 0,
                };
                out.fg = n << 8 | NUMBERED;
            }
        }
        Depth::None => {
            let bg = if cell.bg == OWN { look.bg } else { cell.bg };
            let page = if page == OWN { look.bg } else { page };
            let is_chosen = cell.attrs & attr::MARK != 0
                || cell.bg != OWN && !is_block(cell.text) && is_tinted(bg, look.surface);
            if stands_out(bg, page) || is_chosen {
                out.attrs |= attr::REVERSE;
            } else if cell.fg != OWN && (brightness(cell.fg) - brightness(bg)).abs() < 100 {
                out.attrs |= attr::DIM;
            }
            (out.fg, out.bg) = (OWN, OWN);
        }
    }
    if out.text == text::BLANK {
        // Only what is behind it can be seen, or a line under it.
        out.attrs &= attr::UNDERLINE | attr::STRIKE | attr::REVERSE;
        if out.attrs & !attr::REVERSE == 0 {
            out.fg = OWN;
        }
    }
    out
}

/// Whether what is behind the letters of two cells looks the same with the colors that the terminal has.
pub(crate) fn is_same_behind(a: &Cell, b: &Cell, look: &Look, page: u32) -> bool {
    let behind = |cell| {
        let cell = reduce(cell, look, page);
        (cell.bg, cell.attrs & attr::REVERSE)
    };
    behind(a) == behind(b)
}

/// The one of the 16 colors for something that is filled.
fn filled(cell: &Cell, color: u32, look: &Look) -> u32 {
    let out = numbered(color, ansi);
    let quiet = if is_dark(look.bg) { 8 } else { 7 };
    match out >> 8 {
        // The nearest color would be the same as if it wasn't faded.
        n if cell.attrs & attr::FADED != 0 && has_hue(n) => quiet << 8 | NUMBERED,
        // Letters are easier to read on the darker form of a color.
        9..15 => out - (8 << 8),
        // What is chosen on white must not be white.
        15 if is_tinted(color, look.surface) => 7 << 8 | NUMBERED,
        _ => out,
    }
}

/// Whether a character is a small shape that has a meaning by its color, such as a dot.
fn is_shape(text: u32) -> bool {
    matches!(text, 0x25A0..0x2600 | 0x2605 | 0x2022 | 0xB7)
}

/// Whether a character is a line or an area, which doesn't have to be read.
fn is_block(text: u32) -> bool {
    matches!(text, 0x2500..0x25A0 | 0x2800..0x2900)
}

fn numbered(color: u32, find: impl Fn(u32) -> u8) -> u32 {
    if color == OWN {
        OWN
    } else {
        u32::from(find(color)) << 8 | NUMBERED
    }
}

/// How the next letter will look.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Pen {
    fg: u32,
    bg: u32,
    attrs: u16,
    link: u16,
}

/// Collects bytes. Knows where the cursor is and how letters look, so that only changes are sent.
#[derive(Default)]
pub(super) struct Out {
    pub bytes: Vec<u8>,
    pen: Pen,
    /// The cursor: column and row. None if nobody knows.
    pub at: Option<(i32, i32)>,
    /// Rows count from where the program started, so the cursor can only be moved from where it is.
    pub is_relative: bool,
}

impl Out {
    pub fn new(is_relative: bool) -> Self {
        Self {
            is_relative,
            ..Self::default()
        }
    }

    pub fn text(&mut self, text: &str) {
        self.bytes.extend_from_slice(text.as_bytes());
    }

    pub fn number(&mut self, n: u32) {
        let mut digits = [0; 10];
        let mut at = digits.len();
        let mut n = n;
        loop {
            at -= 1;
            digits[at] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        self.bytes.extend_from_slice(&digits[at..]);
    }

    /// `ESC [ number letter`. One is left out.
    pub fn control(&mut self, n: i32, letter: u8) {
        self.text("\x1b[");
        if n != 1 {
            self.number(n as u32);
        }
        self.bytes.push(letter);
    }

    /// Moves the cursor in the cheapest way.
    pub fn go(&mut self, x: i32, y: i32) {
        if self.at == Some((x, y)) {
            return;
        }
        match self.at {
            Some((from, row)) if row == y => {
                if x == 0 {
                    self.bytes.push(b'\r');
                } else if x == from - 1 {
                    self.bytes.push(8);
                } else if x > from {
                    self.control(x - from, b'C');
                } else {
                    self.control(from - x, b'D');
                }
            }
            Some((from, row)) if y == row + 1 && (x == 0 || x == from) => {
                self.text(if x == 0 { "\r\n" } else { "\n" });
            }
            Some((from, row)) if self.is_relative => {
                if y > row {
                    self.control(y - row, b'B');
                } else {
                    self.control(row - y, b'A');
                }
                self.at = Some((from, y));
                self.go(x, y);
            }
            // Nothing else says where it is.
            _ if self.is_relative => self.bytes.push(b'\r'),
            _ => {
                self.text("\x1b[");
                if (x, y) != (0, 0) {
                    self.number(y as u32 + 1);
                    if x != 0 {
                        self.bytes.push(b';');
                        self.number(x as u32 + 1);
                    }
                }
                self.bytes.push(b'H');
            }
        }
        self.at = Some((x, y));
    }

    /// Lets the next letters look as in a cell. `links` has the addresses.
    pub fn look(&mut self, cell: &Cell, links: impl Fn(u16) -> String) {
        let blank = cell.text == text::BLANK;
        let pen = Pen {
            // What isn't seen needn't be changed.
            fg: if blank && cell.attrs == 0 {
                self.pen.fg
            } else {
                cell.fg
            },
            bg: cell.bg,
            attrs: match blank && cell.attrs == 0 {
                true => self.pen.attrs & (attr::BOLD | attr::ITALIC | attr::DIM),
                false => cell.attrs,
            },
            link: cell.link,
        };
        if pen == self.pen {
            return;
        }
        if pen.link != self.pen.link {
            self.text("\x1b]8;");
            if pen.link != 0 {
                // The parts of one that goes over two lines belong together.
                self.text("id=");
                self.number(pen.link.into());
            }
            self.text(";");
            if pen.link != 0 {
                let to = links(pen.link);
                self.bytes
                    .extend(to.bytes().filter(|b| (0x21..0x7f).contains(b)));
            }
            self.text("\x1b\\");
            self.pen.link = pen.link;
        }
        self.style(pen);
    }

    fn style(&mut self, pen: Pen) {
        let old = self.pen;
        if (pen.fg, pen.bg, pen.attrs) == (old.fg, old.bg, old.attrs) {
            return;
        }
        self.pen = pen;
        if (pen.fg, pen.bg, pen.attrs) == (OWN, OWN, 0) {
            return self.text("\x1b[m");
        }
        self.text("\x1b[");
        let start = self.bytes.len();
        let gone = old.attrs & !pen.attrs;
        let mut new = pen.attrs & !old.attrs;
        // Bold and faint end together.
        if gone & (attr::BOLD | attr::DIM) != 0 {
            self.text("22;");
            new |= pen.attrs & (attr::BOLD | attr::DIM);
        }
        for (what, on, off) in [
            (attr::BOLD, "1;", ""),
            (attr::DIM, "2;", ""),
            (attr::ITALIC, "3;", "23;"),
            (attr::UNDERLINE, "4;", "24;"),
            (attr::REVERSE, "7;", "27;"),
            (attr::STRIKE, "9;", "29;"),
        ] {
            if gone & what != 0 {
                self.text(off);
            }
            if new & what != 0 {
                self.text(on);
            }
        }
        if pen.fg != old.fg {
            self.color(pen.fg, 30);
        }
        if pen.bg != old.bg {
            self.color(pen.bg, 40);
        }
        if self.bytes.len() > start {
            self.bytes.pop();
        }
        self.bytes.push(b'm');
    }

    /// The numbers for a color, each with a `;` after it. 30 is for letters, 40 for what is behind them.
    fn color(&mut self, color: u32, base: u32) {
        if color == OWN {
            self.number(base + 9);
        } else if color & 0xff == NUMBERED {
            let n = color >> 8;
            match n {
                0..8 => self.number(base + n),
                8..16 => self.number(base + 60 + n - 8),
                _ => {
                    self.number(base + 8);
                    self.text(";5;");
                    self.number(n);
                }
            }
        } else {
            self.number(base + 8);
            self.text(";2");
            for shift in [24, 16, 8] {
                self.bytes.push(b';');
                self.number(color >> shift & 0xff);
            }
        }
        self.bytes.push(b';');
    }

    /// Lets letters look as they do in the terminal itself.
    pub fn plain(&mut self) {
        if self.pen.link != 0 {
            self.text("\x1b]8;;\x1b\\");
            self.pen.link = 0;
        }
        self.style(Pen::default());
    }

    /// A color for letters as a number, which Kitty takes as that of a picture.
    pub fn picture_color(&mut self, number: u8, bg: u32) {
        let fg = u32::from(number) << 8 | NUMBERED;
        // Numbers below 16 would be sent in another way, which is a different color to it.
        self.style(Pen {
            fg: OWN,
            bg,
            attrs: 0,
            link: self.pen.link,
        });
        self.text("\x1b[38;5;");
        self.number(number.into());
        self.text("m");
        self.pen.fg = fg;
    }
}

impl Out {
    /// Whether letters of a cell can be sent without changing how they look.
    pub fn has_look(&self, cell: &Cell) -> bool {
        let pen = &self.pen;
        let shown = match cell.text == text::BLANK && cell.attrs == 0 {
            true => pen.attrs & !(attr::BOLD | attr::ITALIC | attr::DIM) == 0,
            false => (pen.fg, pen.attrs) == (cell.fg, cell.attrs),
        };
        shown && (pen.bg, pen.link) == (cell.bg, cell.link)
    }
}
