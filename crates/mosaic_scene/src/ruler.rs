//! How much room texts take, for programs that ask before there is a node: `Font.measure` of the library.

use std::cell::RefCell;
use std::hash::Hasher as _;
use std::rc::Rc;

use mosaic_layout::Cell;
use mosaic_text::{FontDb, Paragraph, ParagraphStyle, Span, TextStyle};

use crate::glyphs::{QuickHasher, QuickMap};
use crate::look::text_style;
use crate::{Font, Scene};

/// How many of the last answers are kept at least. There are twice as many at most.
const ANSWERS: usize = 4096;
/// How many bytes the texts of these may have. When there are more, fewer answers are kept.
const BYTES: usize = 512 * 1024;

/// The room that a text has.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Room {
    /// The width that its lines have in px. Without one, only line breaks in the text count.
    pub width: Option<f32>,
    /// How many lines there are at most. 0 is no limit.
    pub max_lines: u32,
}

/// How large a text is.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct TextSize {
    /// The width of its widest line in px.
    pub width: f32,
    /// The height of all lines in px.
    pub height: f32,
    /// How many lines there are.
    pub lines: u32,
}

/// Measures texts with the fonts of a scene, in the same way as a `Text` node of that scene.
///
/// It keeps the last few thousand answers, because programs ask for the same texts again and again.
///
/// ```
/// use mosaic_scene::{Room, Scene, Value};
///
/// let scene = Scene::new(mosaic_text::FontDb::bundled());
/// let mut ruler = scene.ruler();
/// let Value::Font(font) = Value::default_of(mosaic_abi::PropId::Font) else { return };
/// let one = ruler.measure("Some words", &font, Room::default());
/// let two = ruler.measure("Some words", &font, Room { width: Some(one.width - 1.0), ..Room::default() });
/// assert_eq!((one.lines, two.lines), (1, 2));
/// ```
pub struct Ruler {
    fonts: Rc<RefCell<FontDb>>,
    /// The state of the fonts that the answers belong to.
    generation: u32,
    /// Once there are enough new answers, they become the old ones, and the old ones that nobody has asked for since are gone.
    new: Answers,
    old: Answers,
    /// Used again for each text.
    paragraph: Paragraph,
}

/// Answers by the hash of the question. Of two questions with the same hash, the last one is kept.
#[derive(Default)]
struct Answers {
    list: QuickMap<u64, Answer>,
    bytes: usize,
}

struct Answer {
    text: Box<str>,
    style: TextStyle,
    room: Room,
    size: TextSize,
}

impl Answers {
    fn is_full(&self) -> bool {
        self.list.len() >= ANSWERS || self.bytes >= BYTES
    }

    fn find(&self, key: u64, text: &str, style: &TextStyle, room: &Room) -> Option<TextSize> {
        let known = self.list.get(&key)?;
        let same = *known.text == *text && known.style == *style && known.room == *room;
        same.then_some(known.size)
    }
}

fn hash(text: &str, style: &TextStyle, room: &Room) -> u64 {
    let mut hasher = QuickHasher::default();
    let mut words = text.as_bytes().chunks_exact(8);
    for word in words.by_ref() {
        hasher.write_u64(u64::from_le_bytes(word.try_into().unwrap_or_default()));
    }
    hasher.write(words.remainder());
    hasher.write_usize(text.len());
    // What most often differs between two questions about the same text. The answer has the rest.
    hasher.write_u32(style.size.to_bits());
    hasher.write_u16(style.weight);
    hasher.write_u32(room.width.map_or(u32::MAX, f32::to_bits));
    hasher.write_u32(room.max_lines);
    hasher.finish()
}

impl Scene {
    /// Something that measures texts with the fonts of this scene. It can be asked while the scene calls the program.
    pub fn ruler(&self) -> Ruler {
        Ruler {
            fonts: self.fonts.clone(),
            generation: self.fonts.borrow().generation(),
            new: Answers::default(),
            old: Answers::default(),
            paragraph: Paragraph::default(),
        }
    }
}

impl Ruler {
    /// How large a `Text` is that shows this without a size of its own.
    pub fn measure(&mut self, text: &str, font: &Font, room: Room) -> TextSize {
        let fonts = &mut *self.fonts.borrow_mut();
        // As every length: 0 if it is below 0 or not a number, and whole cells in a terminal.
        let cell = fonts.as_cells().map(|cells| Cell {
            width: cells.width,
            height: cells.height,
        });
        let whole = |width: f32| cell.map_or(width, |cell| cell.whole_width(width));
        let room = Room {
            width: room.width.map(|width| whole(width.max(0.0))),
            ..room
        };
        if self.generation != fonts.generation() {
            self.generation = fonts.generation();
            (self.new, self.old) = (Answers::default(), Answers::default());
        }
        let style = text_style(font, fonts);
        let key = hash(text, &style, &room);
        if let Some(size) = self.new.find(key, text, &style, &room) {
            return size;
        }
        let size = self.old.find(key, text, &style, &room).unwrap_or_else(|| {
            let span = Span { text, style };
            let look = ParagraphStyle {
                text: style,
                max_lines: room.max_lines,
                ..ParagraphStyle::default()
            };
            self.paragraph.update(&[span], look);
            let most = room.width.unwrap_or(f32::INFINITY);
            // That of a `Text` that isn't broken. The sum over its lines can be another one in the last digit.
            let natural = self.paragraph.natural_width(fonts);
            let size = self.paragraph.layout(fonts, most);
            TextSize {
                width: if natural <= most { natural } else { size.width },
                height: size.height,
                lines: self.paragraph.lines().len() as u32,
            }
        });
        if self.new.is_full() {
            self.old = std::mem::take(&mut self.new);
        }
        // One text without an end would take the place of all others.
        if text.len() < BYTES / 8 {
            self.new.bytes += text.len();
            let answer = Answer {
                text: text.into(),
                style,
                room,
                size,
            };
            self.new.list.insert(key, answer);
        }
        size
    }

    /// A number that is another one after the fonts have changed, and with them the answers.
    pub fn generation(&self) -> u32 {
        self.fonts.borrow().generation()
    }
}
