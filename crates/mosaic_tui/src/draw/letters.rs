//! Text, which can be anything: it comes from people, files and networks. Nothing in it may do something to the terminal.

use mosaic_abi::Address;
use mosaic_scene::{CellsText, Underline};

use super::Drawer;
use crate::color::{OWN, alpha, mix};
use crate::grid::{Cell, attr, cut, text};

/// The most that is joined with the first character of a cell. A family of four has six, and a flag of a region as well.
const MOST_JOINED: usize = 24;

/// The black flag, which with tags is that of a region.
const FLAG: char = '\u{1F3F4}';

/// The longest address that all terminals take.
const LONGEST_ADDRESS: usize = 2000;

/// Whether a terminal can be given a character without being confused by it. Those that aren't harmless do something instead
/// of being letters: they change the direction, end lines, or stand for pictures (`U+10EEEE`). A soft hyphen is one or
/// none, depending on the terminal.
fn is_harmless(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}' | '\u{10EEEE}')
}

/// Joins a character with the next one.
const JOINER: char = '\u{200D}';

/// Whether a character may follow the first one of a cell, or two if that is `wide`. `joins` says whether the terminal
/// takes all of them as one.
fn can_join(first: char, next: char, wide: bool, joins: bool) -> bool {
    match next {
        // The region of a flag. Tmux has no room for all of it, and then it means nothing.
        '\u{E0020}'..='\u{E007F}' => first == FLAG && joins,
        // Some terminals make everything narrow or wide that has one of these, even a space.
        '\u{FE0E}' => !wide,
        '\u{FE0F}' => wide,
        _ => is_harmless(next),
    }
}

/// Where a link leads, as terminals want it: anything but plain letters as `%` and two digits. None if nobody should go
/// there with a click, just as with [`Shell::open_url`](crate::Shell::open_url).
fn address(to: &str) -> Option<String> {
    let Some(Address::Outside(to)) = Address::read(to) else {
        return None;
    };
    let mut out = String::with_capacity(to.len());
    for byte in to.bytes() {
        if matches!(byte, b'!'..=b'~') {
            out.push(char::from(byte));
        } else {
            let digit = |n: u8| char::from(b"0123456789ABCDEF"[usize::from(n)]);
            out.extend(['%', digit(byte >> 4), digit(byte & 15)]);
        }
    }
    (out.len() <= LONGEST_ADDRESS).then_some(out)
}

impl Drawer<'_> {
    pub(super) fn draw_text(&mut self, line: &CellsText<'_>) {
        let clip = line.clip.intersect(&self.grid.bounds());
        let a = alpha(line.color, line.opacity);
        if a == 0 || line.row < clip.top || line.row >= clip.bottom {
            return;
        }
        let mut attrs = 0;
        let mut add = |on, what| attrs |= if on { what } else { 0 };
        add(line.weight >= 600, attr::BOLD);
        add(line.italic, attr::ITALIC);
        add(line.underline != Underline::None, attr::UNDERLINE);
        add(line.underline == Underline::Strong, attr::BOLD);
        add(line.strikethrough, attr::STRIKE);
        let link = line.link.and_then(address).map_or(0, |to| {
            u16::try_from(self.links.number(&to) + 1).unwrap_or(0)
        });
        // A space can be seen if something is under it.
        let space_shows = attrs & (attr::UNDERLINE | attr::STRIKE) != 0 || link != 0;
        let own = self.look.bg;
        let width = self.grid.width;
        let row = self.grid.row_mut(line.row, 0, width);
        // Most letters of a line are in front of the same color.
        let mut mixed = (own, mix(own, line.color, a));
        let mut letters = line.letters().peekable();
        while let Some(first) = letters.next() {
            let start = match is_harmless(first.letter) {
                true => first.letter,
                false => '\u{FFFD}',
            };
            let mut letter = start as u32;
            if letters.peek().is_some_and(|next| next.joined) {
                self.letters.clear();
                self.letters.push(start);
                let mut room = MOST_JOINED;
                while let Some(next) = letters.next_if(|next| next.joined) {
                    if room > 0 && can_join(start, next.letter, first.wide, self.look.joins) {
                        self.letters.push(next.letter);
                        room -= 1;
                    }
                }
                // The letter of the next cell isn't one of this.
                self.letters
                    .truncate(self.letters.trim_end_matches(JOINER).len());
                if self.letters.len() > start.len_utf8() {
                    letter = text::CLUSTER | self.clusters.number(&self.letters);
                }
            }
            if letter == ' ' as u32 || letter == 0xA0 {
                letter = text::BLANK;
            }
            let mut width = 1 + i32::from(first.wide);
            let x = first.column;
            if letter == text::BLANK
                && let Some(next) = letters.peek()
            {
                // Those in justified text can be as wide as they like.
                width = (next.column - x).max(1);
            }
            if letter == text::BLANK && !space_shows || x + width <= clip.left || x >= clip.right {
                continue;
            }
            // Half a character can't be shown.
            let whole = x >= clip.left && x + width <= clip.right;
            let (from, to) = (x.max(clip.left), (x + width).min(clip.right));
            cut(row, from as usize, to as usize);
            for (n, cell) in row[from as usize..to as usize].iter_mut().enumerate() {
                let behind = if cell.bg == OWN { own } else { cell.bg };
                if behind != mixed.0 {
                    mixed = (behind, mix(behind, line.color, a));
                }
                *cell = Cell {
                    text: match (whole, n) {
                        (false, _) => text::BLANK,
                        (true, 0) => letter,
                        (true, _) if letter == text::BLANK => text::BLANK,
                        (true, _) => text::REST,
                    },
                    fg: mixed.1,
                    bg: cell.bg,
                    attrs: cell.attrs & attr::MARK | attrs,
                    link,
                };
            }
        }
    }
}
