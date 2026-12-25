//! Lays text out with both and says what differs.

use super::reference::{self, Look};
use mosaic_text::{
    FontDb, FontId, Generic, OutlineSink, Paragraph, ParagraphStyle, PlacedGlyph, Span, TextStyle,
};
use objc2_core_foundation::CFRetained;
use objc2_core_text::CTFont;
use std::collections::HashMap;

/// Fonts of the machine, and what is known about them.
pub struct Fonts {
    pub db: FontDb,
    names: HashMap<FontId, Name>,
}

/// Tables that are different in every font of a file, and that Core Text returns as they are.
const TABLES: [&[u8; 4]; 3] = [b"head", b"hhea", b"maxp"];

/// Tells a font from others: some of its tables, and the name for messages.
#[derive(Clone, PartialEq)]
pub struct Name {
    pub tables: Vec<u8>,
    pub shown: String,
}

impl Fonts {
    pub fn new(language: &str) -> Self {
        let mut db = FontDb::system();
        db.set_locale(language);
        Self {
            db,
            names: HashMap::new(),
        }
    }

    pub fn name(&mut self, id: FontId) -> Name {
        let db = &self.db;
        self.names
            .entry(id)
            .or_insert_with(|| {
                let Some((path, index)) = db.source(id) else {
                    return Name {
                        tables: Vec::new(),
                        shown: "none".into(),
                    };
                };
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let data = std::fs::read(path).unwrap();
                Name {
                    tables: TABLES.iter().flat_map(|t| table(&data, index, t)).collect(),
                    shown: format!("{file}#{index}"),
                }
            })
            .clone()
    }
}

/// A table of a font in a file.
fn table(data: &[u8], index: u32, tag: &[u8; 4]) -> Vec<u8> {
    let long = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let start = if &data[..4] == b"ttcf" {
        long(12 + index as usize * 4)
    } else {
        0
    };
    (0..long(start + 2) & 0xFFFF)
        .map(|n| start + 12 + n * 16)
        .find(|at| &data[*at..at + 4] == tag)
        .map(|at| data[long(at + 8)..long(at + 8) + long(at + 12)].to_vec())
        .unwrap_or_default()
}

pub fn same(name: &Name, font: &CTFont) -> bool {
    let tables = TABLES.iter().flat_map(|t| reference::table(font, t));
    tables.eq(name.tables.iter().copied())
}

/// The same look for this crate.
pub fn style(db: &mut FontDb, look: &Look) -> TextStyle {
    TextStyle {
        family: db.family(look.family.name()),
        size: look.size,
        line: look.size * 1.5,
        weight: look.weight,
        italic: look.italic,
        tracking: look.tracking,
        ..TextStyle::default()
    }
}

fn paragraph(fonts: &mut Fonts, text: &str, look: &Look) -> Paragraph {
    let style = style(&mut fonts.db, look);
    let whole = ParagraphStyle {
        text: style,
        ..ParagraphStyle::default()
    };
    Paragraph::new(&[Span { text, style }], whole)
}

/// How two layouts of a text differ, worst first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Kind {
    /// Another font.
    Font,
    /// More or fewer glyphs.
    Count,
    /// Another glyph of the same font.
    Glyph,
    /// A glyph is somewhere else.
    Place,
    /// Only the width.
    Width,
}

pub struct Difference {
    pub kind: Kind,
    /// What can be put together with others.
    pub what: String,
    pub detail: String,
}

/// Signs of Chinese and Japanese that are empty on the left, on the right, and on both sides, in the fonts that are used
/// where neither is a language of the user.
const SIGNS: [&str; 3] = ["「『（《〈【〔", "」』）》〉】〕、。，．", "・\u{3000}"];

/// How much of a sign is left out, in em: the empty side, but no more than half, and nothing if less than 40% of the
/// width is empty, if the ink is in the middle, or if the sign isn't as wide as an ideograph.
fn empty(font: &objc2_core_text::CTFont, glyph: u32, opens: bool) -> f32 {
    let mut shape = Shape::default();
    reference::outline(font, glyph, &mut shape);
    let size = reference::size(font);
    let width = reference::natural_width(font, glyph);
    let (left, right) = (shape.left as f32 / size, shape.right as f32 / size);
    let (least, most) = (left.min(width - right), left.max(width - right));
    let is_middle = most < width / 2.0 && least >= width / 4.0;
    let empty = if opens { left } else { width - right }.min(width / 2.0);
    if width >= 0.8 && empty >= 0.4 * width && !is_middle {
        empty
    } else {
        0.0
    }
}

/// Core Text sets each of these signs in full, and we leave out an empty half where two are next to each other. This
/// does the same to its lines, and returns the new width.
fn close_up(runs: &mut [reference::Run], chars: &[char], look: &Look, mut width: f32) -> f32 {
    let is = |at: usize, kind: usize| chars.get(at).is_some_and(|c| SIGNS[kind].contains(*c));
    let mut moved = 0.0;
    for run in runs {
        for glyph in &mut run.glyphs {
            let at = glyph.at;
            let opens = is(at, 0) && at > 0 && (0..3).any(|kind| is(at - 1, kind));
            let closes = is(at, 1) && (1..3).any(|kind| is(at + 1, kind));
            let half = if opens || closes {
                empty(&run.font, glyph.id, opens) * look.size
            } else {
                0.0
            };
            glyph.x -= moved;
            if opens {
                glyph.x -= half;
            }
            moved += half;
        }
    }
    width -= moved;
    width
}

/// Compares a text on one line. Lengths may differ by `tolerance` em.
pub fn line(fonts: &mut Fonts, text: &str, look: &Look, tolerance: f32) -> Option<Difference> {
    let (mut runs, mut width) = reference::line(text, look);
    let chars: Vec<char> = text.chars().collect();
    if ["ja", "zh"].iter().all(|l| !fonts.db.locale().contains(l)) {
        width = close_up(&mut runs, &chars, look, width);
    }
    let mut theirs: Vec<(usize, reference::Glyph)> = Vec::new();
    for (n, run) in runs.iter().enumerate() {
        // Characters that aren't shown have a glyph with this number, or an empty one.
        let shown = |g: &&reference::Glyph| {
            let empty = g.advance == 0.0 && matches!(chars[g.at], '\u{200B}'..='\u{200F}');
            g.id != 0xFFFF && !empty
        };
        theirs.extend(run.glyphs.iter().filter(shown).map(|g| (n, *g)));
    }
    let mut p = paragraph(fonts, text, look);
    p.layout(&mut fonts.db, f32::INFINITY);
    let ours: Vec<(FontId, PlacedGlyph)> = p
        .runs(0)
        .flat_map(|r| r.glyphs().map(move |g| (r.font, g)))
        .collect();
    let baseline = p.first_baseline();
    let full: f32 = p.runs(0).map(|r| r.width).sum();

    let near = |a: f32, b: f32| (a - b).abs() <= tolerance * look.size;
    let pairs = || ours.iter().zip(&theirs);
    let font = pairs().find_map(|((font, _), (run, _))| {
        let (name, font) = (fonts.name(*font), &runs[*run].font);
        (!same(&name, font)).then(|| format!("{} is {}", name.shown, reference::name(font)))
    });
    let glyph = pairs().find(|(a, b)| a.1.id != b.1.id);
    let place = pairs().find(|((_, a), (_, b))| !near(a.x, b.x) || !near(a.y - baseline, b.y));
    let (kind, what) = if let Some(what) = font {
        (Kind::Font, what)
    } else if ours.len() != theirs.len() {
        (Kind::Count, format!("{} is {}", ours.len(), theirs.len()))
    } else if let Some(((font, a), (_, b))) = glyph {
        let font = fonts.name(*font).shown;
        (Kind::Glyph, format!("{font} {} is {}", a.id, b.id))
    } else if let Some(((font, _), _)) = place {
        (Kind::Place, fonts.name(*font).shown)
    } else if !near(full, width) {
        (Kind::Width, String::new())
    } else {
        return None;
    };

    let mut detail = format!("{text:?} {look:?}\n    ours  ");
    let mut last = None;
    for (font, g) in &ours {
        if last.replace(*font) != Some(*font) {
            detail += &format!(" [{}]", fonts.name(*font).shown);
        }
        detail += &format!(" {}@{:.2},{:.2}", g.id, g.x, g.y - baseline);
    }
    detail += "\n    theirs";
    let mut last = None;
    for (run, g) in &theirs {
        if last.replace(*run) != Some(*run) {
            detail += &format!(" [{}]", reference::name(&runs[*run].font));
        }
        detail += &format!(" {}@{:.2},{:.2}", g.id, g.x, g.y);
    }
    detail += &format!("\n    width {full} is {width}");
    Some(Difference { kind, what, detail })
}

/// Compares where lines end, in characters.
pub fn breaks(fonts: &mut Fonts, text: &str, look: &Look, width: f32) -> Option<Difference> {
    let theirs = reference::breaks(text, look, None, width);
    let mut p = paragraph(fonts, text, look);
    p.layout(&mut fonts.db, width);
    let ours: Vec<usize> = p.lines().iter().map(|l| l.range().end).collect();
    if ours == theirs {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let show = |ends: &[usize]| {
        let starts = std::iter::once(0).chain(ends.iter().copied());
        let lines = starts.zip(ends).map(|(a, b)| chars[a..*b].iter().collect());
        lines.collect::<Vec<String>>().join("|")
    };
    let n = ours.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
    let at = |ends: &[usize]| {
        let end = ends.get(n).copied().unwrap_or(0);
        let around = end.saturating_sub(1)..(end + 1).min(chars.len());
        chars[around].iter().collect::<String>()
    };
    Some(Difference {
        kind: Kind::Place,
        what: format!("{:?} is {:?}", at(&ours), at(&theirs)),
        detail: format!(
            "{look:?} in {width}\n    ours   {}\n    theirs {}",
            show(&ours),
            show(&theirs)
        ),
    })
}

/// Area and edges of a shape, which say whether two are the same however they are put together.
#[derive(Default, Clone, Copy, Debug)]
pub struct Shape {
    pub area: f64,
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    any: bool,
    start: (f64, f64),
    at: (f64, f64),
}

impl Shape {
    fn line(&mut self, x: f64, y: f64) {
        self.area += (self.at.0 * y - x * self.at.1) / 2.0;
        self.reach(x, y);
    }
    fn reach(&mut self, x: f64, y: f64) {
        if !self.any {
            (self.left, self.right, self.top, self.bottom) = (x, x, y, y);
            self.any = true;
        }
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
        self.at = (x, y);
    }
    fn curve(&mut self, at: impl Fn(f64) -> (f64, f64)) {
        for n in 1..=16 {
            let (x, y) = at(f64::from(n) / 16.0);
            self.line(x, y);
        }
    }
    /// The largest distance between edges, or what the difference in area comes to.
    pub fn distance(&self, other: &Self) -> f64 {
        let edges = [
            self.left - other.left,
            self.right - other.right,
            self.top - other.top,
            self.bottom - other.bottom,
        ];
        let around = (self.right - self.left + self.bottom - self.top).max(1.0);
        let area = (self.area.abs() - other.area.abs()) / around;
        edges
            .into_iter()
            .chain([area])
            .fold(0.0, |a, b| a.max(b.abs()))
    }
}

impl OutlineSink for Shape {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = (x.into(), y.into());
        self.reach(x.into(), y.into());
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.line(x.into(), y.into());
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let mix = |t: f64, a: f64, b: f32, c: f32| {
            let s = 1.0 - t;
            s * s * a + 2.0 * s * t * f64::from(b) + t * t * f64::from(c)
        };
        let from = self.at;
        self.curve(|t| (mix(t, from.0, cx, x), mix(t, from.1, cy, y)));
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let mix = |t: f64, a: f64, b: f32, c: f32, d: f32| {
            let s = 1.0 - t;
            s * s * s * a
                + 3.0 * s * s * t * f64::from(b)
                + 3.0 * s * t * t * f64::from(c)
                + t * t * t * f64::from(d)
        };
        let from = self.at;
        self.curve(|t| (mix(t, from.0, ax, bx, x), mix(t, from.1, ay, by, y)));
    }
    fn close(&mut self) {
        let (x, y) = self.start;
        self.line(x, y);
    }
}

/// The font that both take for a character, if it is the same one.
pub fn both(fonts: &mut Fonts, c: char, look: &Look) -> Result<(FontId, Theirs), String> {
    let mut p = paragraph(fonts, c.encode_utf8(&mut [0; 4]), look);
    p.layout(&mut fonts.db, f32::INFINITY);
    let id = p.runs(0).next().map(|r| r.font);
    let id = id.ok_or("no glyph")?;
    let theirs = reference::font_for(&reference::font(look), c);
    let theirs = theirs.ok_or_else(|| format!("{} is nothing", fonts.name(id).shown))?;
    let name = fonts.name(id);
    if same(&name, &theirs) || reference::name(&theirs) == "LastResort" {
        // It has a picture for each script, to say that there is no font.
        Ok((id, theirs))
    } else {
        Err(format!("{} is {}", name.shown, reference::name(&theirs)))
    }
}

pub type Theirs = CFRetained<CTFont>;

/// Looks that apps use.
pub fn looks() -> Vec<Look> {
    let mut out = Vec::new();
    for size in [
        9.0, 11.0, 12.0, 13.0, 15.0, 16.0, 17.0, 20.0, 22.5, 28.0, 34.0, 60.0, 96.0,
    ] {
        out.push(Look {
            size,
            ..Look::default()
        });
    }
    for weight in (100..=900).step_by(100) {
        for size in [13.0, 17.0, 34.0] {
            for italic in [false, true] {
                out.push(Look {
                    size,
                    weight,
                    italic,
                    ..Look::default()
                });
            }
        }
    }
    for family in [Generic::Mono, Generic::Serif, Generic::Rounded] {
        for (size, weight, italic) in [
            (13.0, 400, false),
            (16.0, 700, false),
            (24.0, 500, false),
            (40.0, 300, false),
            (17.0, 400, true),
        ] {
            out.push(Look {
                family,
                size,
                weight,
                italic,
                ..Look::default()
            });
        }
    }
    for tracking in [-0.4, 1.0] {
        out.push(Look {
            tracking,
            ..Look::default()
        });
    }
    out
}
