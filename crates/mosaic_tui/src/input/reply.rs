//! Answers of the terminal.

use super::{Sequence, decode};

/// An answer of the terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// What it is like, as numbers. Every terminal answers this, so nothing that was asked before is answered later.
    Attributes(Vec<u32>),
    /// Whether it has a mode: 0 no, 1 and 3 on, 2 and 4 off.
    Mode(u32, u32),
    /// It has the keyboard protocol of Kitty, with these flags on.
    Keyboard(u32),
    /// Where the cursor is, from 1.
    Position {
        /// The row.
        row: u32,
        /// The column.
        column: u32,
    },
    /// It has seen everything that was sent before the question (`ESC [ 5 n`).
    Ready,
    /// The color of letters (10) or what is behind them (11), `0xRRGGBBff`.
    Color(u32, u32),
    /// Its name and version.
    Name(String),
    /// The attributes of letters that are on, as it understood them.
    Style(String),
    /// Pixels of a cell: width and height.
    Cell(u32, u32),
    /// Whether it shows pictures with the protocol of Kitty.
    Graphics(bool),
    /// What is on the clipboard.
    Clipboard(String),
    /// Whether its colors are dark, now that they changed.
    Dark(bool),
}

pub(super) fn sequence(found: &Sequence<'_>) -> Option<Reply> {
    match (found.lead, found.middle, found.last) {
        (b'?', b"", b'c') => {
            let all = (0..found.count().min(64)).map(|n| found.number(n));
            Some(Reply::Attributes(all.collect()))
        }
        (b'?', b"$", b'y') => Some(Reply::Mode(found.number(0), found.number(1))),
        (b'?', b"", b'u') => Some(Reply::Keyboard(found.number(0))),
        (b'?', b"", b'n') if found.number(0) == 997 => Some(Reply::Dark(found.number(1) == 1)),
        (0, b"", b'n') if found.count() == 1 && found.number(0) == 0 => Some(Reply::Ready),
        (0, b"", b't') if found.number(0) == 6 => {
            Some(Reply::Cell(found.number(2), found.number(1)))
        }
        _ => None,
    }
}

/// `kind` is the letter after Escape.
pub(super) fn string(kind: u8, content: &[u8]) -> Option<Reply> {
    if content.len() > super::LONGEST_STRING {
        return None;
    }
    match kind {
        b']' => {
            let (number, rest) = split(content, b';')?;
            match number {
                b"10" => Some(Reply::Color(10, color(rest)?)),
                b"11" => Some(Reply::Color(11, color(rest)?)),
                b"52" => {
                    let (_, data) = split(rest, b';')?;
                    let text = String::from_utf8(decode(data)?).ok()?;
                    Some(Reply::Clipboard(text))
                }
                _ => None,
            }
        }
        b'P' => {
            if let Some(name) = content.strip_prefix(b">|") {
                let name = String::from_utf8_lossy(name);
                return Some(Reply::Name(
                    name.chars().filter(|c| !c.is_control()).collect(),
                ));
            }
            let style = content.strip_prefix(b"1$r")?;
            Some(Reply::Style(String::from_utf8_lossy(style).into_owned()))
        }
        b'_' => {
            let (_, answer) = split(content.strip_prefix(b"G")?, b';')?;
            Some(Reply::Graphics(answer == b"OK"))
        }
        _ => None,
    }
}

fn split(bytes: &[u8], at: u8) -> Option<(&[u8], &[u8])> {
    let at = bytes.iter().position(|b| *b == at)?;
    Some((&bytes[..at], &bytes[at + 1..]))
}

/// `rgb:RRRR/GGGG/BBBB` with one to four digits each, or `#RRGGBB`.
fn color(text: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(text).ok()?;
    if let Some(hex) = text.strip_prefix('#') {
        let all = u32::from_str_radix(hex, 16).ok()?;
        return (hex.len() == 6).then_some(all << 8 | 0xff);
    }
    let parts = text.strip_prefix("rgb:").or(text.strip_prefix("rgba:"))?;
    let mut channels = parts.split('/').map(|part| {
        let value = u32::from_str_radix(part, 16).ok()?;
        let most = (1_u32 << (4 * u32::try_from(part.len()).ok()?.min(4))) - 1;
        (part.len() <= 4).then(|| (value * 255 + most / 2) / most)
    });
    let mut next = || channels.next().flatten();
    Some(next()? << 24 | next()? << 16 | next()? << 8 | 0xff)
}
