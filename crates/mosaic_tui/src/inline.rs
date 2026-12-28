//! A picture between the lines that a program writes, for one that doesn't take over the terminal.

use mosaic_paint::Pixmap;

use crate::app::now;
use crate::caps::{Capabilities, Graphics};
use crate::input::{Item, Parser, Reply, encode};
use crate::screen::graphics::{PART, encode_sixel, part_of};
use crate::sys::{self, Terminal};

/// How long to wait for the terminal to say what it can do, in milliseconds.
const ANSWERS: f64 = 100.0;
const FAR_ANSWERS: f64 = 400.0;

/// Asks its name, the size of its letters, its colors, and what every terminal answers.
const QUESTIONS: &[u8] = b"\x1b[>0q\x1b[16t\x1b]11;?\x1b\\\x1b[c";

/// A terminal that can show pictures between lines.
///
/// ```no_run
/// use std::io::Write;
///
/// # let paint = |_: (i32, i32)| (mosaic_paint::Pixmap::new(1, 1), Vec::new());
/// if let Some(terminal) = mosaic_tui::Inline::ask() {
///     let (picture, png) = paint(terminal.room());
///     std::io::stdout().write_all(&terminal.show(&picture, &png))?;
/// }
/// # Ok::<_, std::io::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inline {
    graphics: Graphics,
    columns: i32,
    rows: i32,
    cell: (i32, i32),
    background: u32,
}

impl Inline {
    /// Asks the terminal that standard output goes to. None if it goes somewhere else, or if the terminal has no pictures or doesn't say
    /// so.
    pub fn ask() -> Option<Self> {
        let mut capabilities = Capabilities::guess(sys::var)?;
        // Another program has the keyboard while this one is in the background, and would be the one to get the answers.
        if !capabilities.can_be_asked || !Terminal::is_there(false) || !sys::is_in_front() {
            return None;
        }
        let mut terminal = Terminal::open(false).ok()?;
        let size = terminal.size();
        capabilities.cell = size.cell;
        let has_answered = converse(&mut terminal, &mut capabilities);
        drop(terminal);
        Self::of(&capabilities, (size.columns, size.rows)).filter(|_| has_answered)
    }

    /// For a terminal that is known, with so many columns and rows. None if it has no pictures.
    pub fn of(capabilities: &Capabilities, (columns, rows): (i32, i32)) -> Option<Self> {
        let (width, height) = capabilities.cell?;
        let has_pictures = capabilities.graphics != Graphics::None;
        (has_pictures && columns > 0 && rows > 0).then_some(Self {
            graphics: capabilities.graphics,
            columns,
            rows,
            cell: (width as i32, height as i32),
            background: capabilities.background,
        })
    }

    /// The pixels that a picture can have from side to side and from top to bottom, so that all of it is seen at once with some lines
    /// below it.
    pub fn room(&self) -> (i32, i32) {
        let rows = (self.rows - 4).max(self.rows / 2).max(1);
        (self.columns * self.cell.0, rows * self.cell.1)
    }

    /// How many pixels there are for each px of an interface, so that its letters are about as large as those of the terminal.
    pub fn scale(&self) -> f32 {
        // Lines are 17 to 20 px high on most displays.
        (self.cell.1 as f32 / 19.0).round().max(1.0)
    }

    /// The bytes that show a picture where the cursor is, which has to be at the start of a line, and go to the line below it. `png` is the
    /// same picture as a file.
    pub fn show(&self, picture: &Pixmap, png: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let size = (picture.width() as i32, picture.height() as i32);
        if size.0 == 0 || size.1 == 0 {
            return out;
        }
        match self.graphics {
            Graphics::None => return out,
            Graphics::Kitty => {
                let mut coded = Vec::new();
                encode(png, &mut coded);
                let count = coded.len().div_ceil(PART);
                for (at, part) in coded.chunks(PART).enumerate() {
                    out.extend_from_slice(b"\x1b_G");
                    if at == 0 {
                        out.extend_from_slice(b"a=T,f=100,q=2,");
                    }
                    let more = u8::from(at + 1 < count);
                    out.extend_from_slice(&[b'm', b'=', b'0' + more, b';']);
                    out.extend_from_slice(part);
                    out.extend_from_slice(b"\x1b\\");
                }
            }
            Graphics::Iterm => {
                let columns = picture.width().div_ceil(self.cell.0.max(1) as u32);
                let columns = columns.min(self.columns as u32);
                let head = format!(
                    "\x1b]1337;File=inline=1;size={};width={columns};preserveAspectRatio=1:",
                    png.len()
                );
                out.extend_from_slice(head.as_bytes());
                encode(png, &mut out);
                out.push(0x07);
            }
            Graphics::Sixel => {
                let pixels = part_of(picture, (0, 0), size, self.background);
                encode_sixel(&pixels, size, true, &mut out);
            }
        }
        out.extend_from_slice(b"\r\n");
        out
    }
}

/// Asks, and takes in what the terminal answers. False if it didn't answer in time.
fn converse(terminal: &mut Terminal, capabilities: &mut Capabilities) -> bool {
    if terminal.enter(QUESTIONS, b"").is_err() {
        return false;
    }
    let wait = if sys::is_here() { ANSWERS } else { FAR_ANSWERS };
    let end = now() + wait;
    let mut parser = Parser::new();
    let mut input = Vec::new();
    loop {
        let left = end - now();
        if left <= 0.0 {
            return false;
        }
        match terminal.wait(Some(left)) {
            Ok(woken) if woken.ended.is_none() => {
                if woken.input && !matches!(terminal.read(&mut input), Ok(true)) {
                    return false;
                }
            }
            _ => return false,
        }
        parser.feed(&input);
        input.clear();
        while let Some(item) = parser.next() {
            if let Item::Reply(reply) = item {
                capabilities.learn(&reply);
                if matches!(reply, Reply::Attributes(_)) {
                    return true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mosaic_paint::png;

    use super::*;
    use crate::input::decode;

    fn terminal(graphics: Graphics) -> Inline {
        let known = Capabilities {
            graphics,
            cell: Some((10, 20)),
            ..Capabilities::default()
        };
        Inline::of(&known, (80, 24)).expect("it has pictures")
    }

    fn picture(width: u32, height: u32) -> Pixmap {
        let mut picture = Pixmap::new(width, height);
        // Nothing that a file could make much smaller.
        let mut last = 7_u32;
        for pixel in picture.pixels_mut() {
            last = last.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *pixel = last | 0xff00_0000;
        }
        picture
    }

    #[test]
    fn room_for_some_lines() {
        let terminal = terminal(Graphics::Kitty);
        assert_eq!(terminal.room(), (800, 400));
        assert_eq!(terminal.scale(), 1.0);
        let known = |cell, graphics| Capabilities {
            graphics,
            cell,
            ..Capabilities::default()
        };
        let fine = Inline::of(&known(Some((18, 38)), Graphics::Kitty), (80, 2)).unwrap();
        assert_eq!((fine.scale(), fine.room()), (2.0, (1440, 38)));
        assert_eq!(Inline::of(&known(None, Graphics::Kitty), (80, 24)), None);
        assert_eq!(
            Inline::of(&known(Some((10, 20)), Graphics::None), (80, 24)),
            None
        );
    }

    #[test]
    fn kitty_gets_the_file_in_parts() {
        let picture = picture(60, 50);
        let file = png::encode(&picture);
        let out = terminal(Graphics::Kitty).show(&picture, &file);
        let text = String::from_utf8(out).unwrap();
        let text = text.strip_suffix("\r\n").expect("the cursor goes on below");
        let parts: Vec<&str> = text.split_terminator("\x1b\\").collect();
        assert!(parts.len() > 2, "{}", parts.len());
        let mut coded = String::new();
        for (at, part) in parts.iter().enumerate() {
            let (head, data) = part.split_once(';').unwrap();
            let first = if at == 0 { "a=T,f=100,q=2," } else { "" };
            let more = u8::from(at + 1 < parts.len());
            assert_eq!(head, format!("\x1b_G{first}m={more}"));
            assert!(data.len() <= PART);
            coded.push_str(data);
        }
        assert_eq!(decode(coded.as_bytes()), Some(file));
    }

    #[test]
    fn iterm_gets_the_file_and_its_size() {
        let picture = picture(305, 10);
        let file = png::encode(&picture);
        let out = String::from_utf8(terminal(Graphics::Iterm).show(&picture, &file)).unwrap();
        let (head, data) = out.split_once(':').unwrap();
        let size = file.len();
        let expected = "\x1b]1337;File=inline=1;size=";
        assert_eq!(
            head,
            format!("{expected}{size};width=31;preserveAspectRatio=1")
        );
        let data = data.strip_suffix("\x07\r\n").unwrap();
        assert_eq!(decode(data.as_bytes()), Some(file));
    }

    #[test]
    fn nothing_for_nothing() {
        let picture = Pixmap::new(0, 10);
        for graphics in [Graphics::Kitty, Graphics::Iterm, Graphics::Sixel] {
            assert!(terminal(graphics).show(&picture, b"").is_empty());
        }
    }
}
