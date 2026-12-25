//! What is wrong, in front of the program: a sheet at the end of the window that is as high as it needs to be.
//!
//! It is made by hand, because it has to work when nothing that somebody writes does.

use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{Align, EventId, Extent, Justify, NodeKind, Overflow, PropId, Role};
use mosaic_interp::Look;
use mosaic_paint::IRect;
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Font, Frame, Heard, Host, Input, NodeId, Point, Scene, Size,
    StyleDef, StyleValue, Value,
};
use mosaic_text::FontDb;

use super::source::{Excerpt, Trouble};
use crate::style::char_width;

/// As many problems as it has room for. Whoever has more corrects these first.
const SHOWN: usize = 20;

/// Its colors, as `0xRRGGBBAA`.
#[derive(Clone, Copy, Debug)]
struct Colors {
    surface: u32,
    text: u32,
    muted: u32,
    wrong: u32,
    help: u32,
}

const DARK: Colors = Colors {
    surface: 0x2114_16ff,
    text: 0xf1ec_ecff,
    muted: 0xb3a5_a6ff,
    wrong: 0xff7b_7bff,
    help: 0x7fd4_9cff,
};
const LIGHT: Colors = Colors {
    surface: 0xfff6_f5ff,
    text: 0x2517_18ff,
    muted: 0x7058_5aff,
    wrong: 0xc022_2dff,
    help: 0x1770_38ff,
};

/// How it can go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hint {
    /// There is no program yet.
    Nothing,
    /// The program from before the last change still runs.
    Runs,
    /// The program has stopped.
    Stopped,
}

impl Hint {
    fn text(self) -> &'static str {
        match self {
            Self::Nothing => "The program starts when this is corrected.  q ends",
            Self::Runs => "The program from before runs on.  Esc hides this",
            Self::Stopped => "A change goes on from here.  r starts again  q ends",
        }
    }
}

/// What is wrong, as something that can be seen.
pub(super) struct Sheet {
    pub hint: Hint,
    /// How many letters fit into a line.
    columns: usize,
    scene: Scene,
    panel: NodeId,
    colors: Colors,
}

/// It has no code.
struct Nobody;

impl Host for Nobody {
    fn event(&mut self, _: &mut Scene, _: NodeId, _: EventId, _: &EventData) -> bool {
        false
    }
    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        Size::default()
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: Size, again: bool) -> Heard {
        Heard::once(again)
    }
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
}

const ALL_OF_IT: Value = Value::Extent(Extent::Fill(1.0));

impl Sheet {
    /// A sheet with this in it, for a window that is so wide.
    pub fn new(fonts: FontDb, look: Look, troubles: &[Trouble], hint: Hint, width: f32) -> Self {
        let mut scene = Scene::new(fonts);
        scene.set_reduced_motion(true);
        let colors = if look.dark { DARK } else { LIGHT };
        let root = scene.root();
        let mut sheet = Self {
            hint,
            // Without the border and the space at both sides.
            columns: ((width / 8.0) as usize).saturating_sub(4),
            panel: root,
            scene,
            colors,
        };
        sheet.panel = sheet.make(root, troubles);
        sheet
    }

    fn make(&mut self, root: NodeId, troubles: &[Trouble]) -> NodeId {
        let colors = self.colors;
        // Above what still runs, and otherwise where people begin to read.
        let place = if self.hint == Hint::Nothing {
            Justify::Start
        } else {
            Justify::End
        };
        let page = self.add(
            root,
            NodeKind::Column,
            vec![
                (PropId::Width, ALL_OF_IT),
                (PropId::Height, ALL_OF_IT),
                (PropId::Justify, Value::Enum(place as u8)),
            ],
        );
        let edge = |prop: PropId| (prop, Value::F32(1.0));
        let corner = |prop: PropId| (prop, Value::F32(8.0));
        let mut frame = vec![
            (PropId::Role, Value::Enum(Role::Alert as u8)),
            (PropId::Width, ALL_OF_IT),
            (PropId::Background, Value::Color(colors.surface)),
            (PropId::Color, Value::Color(colors.text)),
            edge(PropId::BorderTop),
            edge(PropId::BorderEnd),
            edge(PropId::BorderBottom),
            edge(PropId::BorderStart),
            corner(PropId::RadiusTopStart),
            corner(PropId::RadiusTopEnd),
            corner(PropId::RadiusBottomEnd),
            corner(PropId::RadiusBottomStart),
            (PropId::Clip, Value::Bool(true)),
        ];
        frame.extend(PropId::BORDER_COLORS.map(|prop| (prop, Value::Color(colors.wrong))));
        let panel = self.add(page, NodeKind::Column, frame);
        let scroll = self.add(
            panel,
            NodeKind::Scroll,
            vec![
                (PropId::PadStart, Value::F32(8.0)),
                (PropId::PadEnd, Value::F32(8.0)),
            ],
        );
        let list = self.add(
            scroll,
            NodeKind::Column,
            vec![(PropId::Gap, Value::F32(16.0)), (PropId::Width, ALL_OF_IT)],
        );
        for trouble in troubles.iter().take(SHOWN) {
            self.trouble(list, trouble);
        }
        if troubles.len() > SHOWN {
            let more = format!("And {} more.", troubles.len() - SHOWN);
            self.text(list, &more, colors.muted, 400);
        }
        let foot = self.add(
            panel,
            NodeKind::Row,
            vec![
                (PropId::PadStart, Value::F32(8.0)),
                (PropId::PadEnd, Value::F32(8.0)),
                (PropId::PadTop, Value::F32(16.0)),
            ],
        );
        self.text(foot, self.hint.text(), colors.muted, 400);
        panel
    }

    fn trouble(&mut self, list: NodeId, trouble: &Trouble) {
        let colors = self.colors;
        let block = self.add(list, NodeKind::Column, vec![(PropId::Width, ALL_OF_IT)]);
        let head = vec![
            (PropId::Gap, Value::F32(8.0)),
            (PropId::Align, Value::Enum(Align::Start as u8)),
        ];
        let head = self.add(block, NodeKind::Row, head);
        self.text(head, "✗", colors.wrong, 700);
        self.text(head, &sentence(&trouble.found.message), colors.text, 700);
        let at = trouble.places.first().map(|place| place.at.as_str());
        let mut about = Vec::from_iter(at);
        about.push(trouble.found.code);
        self.indented(block, &about.join("  "), colors.muted);
        for (number, place) in trouble.places.iter().enumerate() {
            let is_elsewhere = number > 0 && file_of(place) != file_of(&trouble.places[0]);
            if is_elsewhere {
                self.indented(block, &place.at, colors.muted);
            }
            self.excerpt(block, place, number == 0);
        }
        for note in &trouble.notes {
            let color = if note.starts_with("Fix: ") {
                colors.help
            } else {
                colors.muted
            };
            self.indented(block, &sentence(note), color);
        }
    }

    /// A line of the source, and below it what is meant.
    fn excerpt(&mut self, block: NodeId, place: &Excerpt, is_wrong: bool) {
        let colors = self.colors;
        let number = place.line.to_string();
        let empty = " ".repeat(number.len());
        let room = self.columns.saturating_sub(number.len() + 5);
        let (text, from, wide) = part_of_line(&place.text, place.mark, room);
        let mark = format!("{}{} {}", " ".repeat(from), "^".repeat(wide), place.message);
        let color = if is_wrong { colors.wrong } else { colors.help };
        let lines = [
            (number, text.as_str(), colors.text),
            (empty, mark.trim_end(), color),
        ];
        for (number, text, color) in lines {
            let row = vec![
                (PropId::PadStart, Value::F32(16.0)),
                (PropId::Gap, Value::F32(8.0)),
            ];
            let row = self.add(block, NodeKind::Row, row);
            self.code(row, &format!("{number} │"), colors.muted);
            self.code(row, text, color);
        }
    }

    fn add(&mut self, parent: NodeId, kind: NodeKind, mut props: Vec<(PropId, Value)>) -> NodeId {
        props.sort_by_key(|(prop, _)| *prop);
        let base = props
            .into_iter()
            .map(|(prop, value)| (prop, StyleValue::Const(value)));
        let style = self.scene.define_style(StyleDef {
            base: base.collect(),
            rules: Vec::new(),
        });
        let node = self.scene.create(kind, style);
        self.scene.insert(parent, node, None);
        node
    }

    fn text(&mut self, parent: NodeId, text: &str, color: u32, weight: u16) {
        let font = Font {
            size: 14.0,
            line: 20.0,
            weight,
            ..Font::default()
        };
        let props = vec![
            (PropId::Text, Value::Str(text.into())),
            (PropId::Color, Value::Color(color)),
            (PropId::Font, Value::Font(Rc::new(font))),
        ];
        self.add(parent, NodeKind::Text, props);
    }

    fn indented(&mut self, parent: NodeId, text: &str, color: u32) {
        let row = self.add(
            parent,
            NodeKind::Row,
            vec![(PropId::PadStart, Value::F32(16.0))],
        );
        self.text(row, text, color, 400);
    }

    fn code(&mut self, parent: NodeId, text: &str, color: u32) {
        let font = Font {
            family: "system_mono".into(),
            size: 13.0,
            line: 20.0,
            ..Font::default()
        };
        let props = vec![
            (PropId::Text, Value::Str(text.into())),
            (PropId::Color, Value::Color(color)),
            (PropId::Font, Value::Font(Rc::new(font))),
            (PropId::Overflow, Value::Enum(Overflow::Clip as u8)),
        ];
        self.add(parent, NodeKind::Text, props);
    }

    /// Something happened to the window.
    pub fn input(&mut self, input: Input) -> bool {
        self.scene.input(input, &mut Nobody)
    }

    /// Whether this place of the window is behind it.
    pub fn covers(&self, at: Point) -> bool {
        let Some((from, size)) = self.scene.rect(self.panel) else {
            return false;
        };
        (from.x..from.x + size.width).contains(&at.x)
            && (from.y..from.y + size.height).contains(&at.y)
    }

    /// Brings it up to date, and says what to paint: all of it, whatever has changed, because the program behind it paints there too.
    pub fn frame(&mut self, time: f64) -> Frame {
        let next = self.scene.frame(time, &mut Nobody).next;
        Frame {
            moves: Vec::new(),
            damage: Vec::from_iter(self.area()),
            next,
        }
    }

    /// Where it is, in device pixels.
    pub fn area(&self) -> Option<IRect> {
        let (at, size) = self.scene.rect(self.panel)?;
        let scale = self.scene.scale();
        let far = |from: f32, side: f32| ((from + side) * scale).ceil() as i32;
        Some(IRect {
            left: (at.x * scale).floor() as i32,
            top: (at.y * scale).floor() as i32,
            right: far(at.x, size.width),
            bottom: far(at.y, size.height),
        })
    }

    pub fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }
}

/// Without what only programs need: an upper-case letter at the start.
fn sentence(message: &str) -> String {
    let mut letters = message.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// The part of a line that shows what is marked, and where the mark is in it: the column and how many of them. The start is left out if there is
/// no room for it.
fn part_of_line(line: &str, (from, count): (usize, usize), room: usize) -> (String, usize, usize) {
    let letters: Vec<char> = line.chars().collect();
    let from = from.min(letters.len());
    let end = (from + count).min(letters.len());
    let wide = |part: &[char]| part.iter().map(|c| char_width(*c)).sum::<usize>();
    let mark = wide(&letters[from..end]).max(1);
    // Of a long mark, its start matters.
    let needed = wide(&letters[..from]) + mark.min(room / 2).max(1);
    if needed <= room {
        return (line.to_owned(), wide(&letters[..from]), mark);
    }
    // Something that is before it helps to find it.
    let mut start = from;
    let mut before = 1;
    while start > 0 && before + char_width(letters[start - 1]) <= room / 3 {
        start -= 1;
        before += char_width(letters[start]);
    }
    let text = std::iter::once('…').chain(letters[start..].iter().copied());
    (text.collect(), before, mark)
}

/// `src/main.mos` of `src/main.mos:12:5`.
fn file_of(place: &Excerpt) -> &str {
    let mut parts = place.at.rsplitn(3, ':');
    parts.nth(2).unwrap_or(&place.at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_stay_in_sight() {
        let line = "let total = price * count + shipping";
        assert_eq!(part_of_line(line, (12, 5), 60), (line.to_owned(), 12, 5));
        assert_eq!(part_of_line(line, (28, 8), 40), (line.to_owned(), 28, 8));
        let cut = ("… + shipping".to_owned(), 4, 8);
        assert_eq!(part_of_line(line, (28, 8), 14), cut);
        // Wide letters take two columns.
        let wide = part_of_line("\"日本\" + 1", (1, 2), 30);
        assert_eq!(wide, ("\"日本\" + 1".to_owned(), 1, 4));
        // Something is at the end, or there is no room at all.
        assert_eq!(part_of_line("ab", (2, 1), 10), ("ab".to_owned(), 2, 1));
        assert_eq!(part_of_line("ab", (5, 9), 0), ("…".to_owned(), 1, 1));
    }

    #[test]
    fn it_is_as_high_as_it_needs_to_be() {
        let fonts = || {
            FontDb::cells(mosaic_text::Cells {
                width: 8.0,
                height: 16.0,
                joins: true,
            })
        };
        let trouble = |message: &str| {
            let found = mosaic_base::Diagnostic::error("int.overflow", Default::default(), message);
            Trouble {
                found,
                is_placed: false,
                places: Vec::new(),
                notes: vec!["it ran because of click".into()],
            }
        };
        let look = Look {
            dark: true,
            reduced_motion: true,
            rtl: false,
        };
        let size = Input::Resize {
            size: Size::new(480.0, 320.0),
            scale: 1.0,
            insets: [0.0; 4],
        };
        let show = |hint, count: usize| {
            let troubles = vec![trouble("too large"); count];
            let mut sheet = Sheet::new(fonts(), look, &troubles, hint, 480.0);
            sheet.input(size.clone());
            sheet.frame(0.0);
            sheet
        };
        // Three lines, an empty one, the hint and the border.
        let below = show(Hint::Runs, 1);
        let area = below.area().unwrap();
        assert_eq!((area.left, area.right, area.bottom), (0, 480, 320));
        assert_eq!(area.top, 320 - 7 * 16);
        assert!(below.covers(Point { x: 10.0, y: 300.0 }));
        assert!(!below.covers(Point { x: 10.0, y: 100.0 }));
        assert_eq!(show(Hint::Nothing, 1).area().unwrap().top, 0);
        // It never needs more than there is, and the hint stays there.
        assert_eq!(show(Hint::Stopped, 50).area().unwrap().top, 0);
    }
}
