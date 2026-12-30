//! Finding fonts, and what their glyphs look like.

mod common;

use common::*;
use mosaic_text::{
    BitmapPixels, ColorSink, Composite, Family, Fill, FontDb, FontError, Generic, GlyphFormat,
    OutlineSink, PaintedSign, Paragraph, ParagraphStyle, SignPainter, Span, TextStyle, Transform,
};

const PLAIN: TextStyle = TextStyle {
    family: Family::SYSTEM,
    size: 16.0,
    line: 24.0,
    weight: 400,
    italic: false,
    tracking: 0.0,
    words: 0.0,
    tabular: false,
    ligatures: true,
    kept: false,
    raise: 0.0,
    color: 0,
};

#[test]
fn families() {
    let mut db = FontDb::bundled();
    let sans = db.find(&PLAIN);
    let mono = db.find(&TextStyle {
        family: Family::MONO,
        ..PLAIN
    });
    assert_ne!(sans, mono);
    let named = db.family("  jetbrains mono ");
    assert_eq!(
        db.find(&TextStyle {
            family: named,
            ..PLAIN
        }),
        mono
    );
    // The first that exists.
    let list = db.family("Nothing Like This, JetBrains Mono, Inter");
    assert!(db.exists(list));
    assert_eq!(
        db.find(&TextStyle {
            family: list,
            ..PLAIN
        }),
        mono
    );
    // Unknown names get the default.
    let unknown = db.family("Nothing Like This");
    assert!(!db.exists(unknown));
    assert_eq!(
        db.find(&TextStyle {
            family: unknown,
            ..PLAIN
        }),
        sans
    );
    assert_eq!(db.family_name(unknown), "Nothing Like This");
    for name in ["system", "system_mono", "system_serif", "system_rounded"] {
        let family = db.family(name);
        assert!(db.exists(family));
        assert_ne!(db.find(&TextStyle { family, ..PLAIN }).index(), 0);
    }
    // The generic ones can be changed.
    let before = db.generation();
    db.set_generic(Generic::System, "JetBrains Mono");
    assert_ne!(db.generation(), before);
    assert_eq!(db.find(&PLAIN), mono);
}

#[test]
fn text_follows_when_fonts_change() {
    let mut db = FontDb::bundled();
    let mut p = Paragraph::plain("שלום", PLAIN);
    let boxes = p.layout(&mut db, 500.0);
    assert!(p.runs(0).flat_map(|r| r.glyphs()).all(|g| g.id == 0));
    db.register(hebrew()).unwrap();
    assert_ne!(p.layout(&mut db, 500.0), boxes);
    assert!(p.runs(0).flat_map(|r| r.glyphs()).all(|g| g.id != 0));
}

#[test]
fn files_that_are_no_fonts() {
    let mut db = FontDb::bundled();
    for data in [&b""[..], b"hello", b"\0\x01\0\0\0\x05", &[0xFF; 4000]] {
        assert_eq!(db.register(data), Err(FontError::Format));
    }
}

#[test]
fn damaged_fonts_never_panic() {
    let bytes: [&[u8]; 3] = [
        include_bytes!("fonts/arabic.ttf"),
        include_bytes!("fonts/emoji-colr.ttf"),
        include_bytes!("fonts/emoji-cbdt.ttf"),
    ];
    let mut seed = 77u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    // $MOSAIC_ROUNDS tries more.
    let rounds = std::env::var("MOSAIC_ROUNDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(300);
    let mut accepted = 0;
    for round in 0..rounds {
        let mut data = bytes[round % 3].to_vec();
        for _ in 0..1 + random(20) {
            // Mostly in the tables, sometimes in the directory.
            let reach = if random(4) == 0 { 300 } else { data.len() };
            let at = random(reach);
            data[at] = random(256) as u8;
        }
        if random(5) == 0 {
            data.truncate(random(bytes[round % 3].len()));
        }
        let mut db = FontDb::new();
        let Ok(family) = db.register(data) else {
            continue;
        };
        accepted += 1;
        let style = TextStyle { family, ..PLAIN };
        let text = "السلام عليكم 👩\u{200D}👧👍🏽 ١٢٣";
        let mut p = Paragraph::new(&[Span { text, style }], ParagraphStyle::default());
        for width in [500.0, 40.0] {
            p.layout(&mut db, width);
        }
        for line in 0..p.lines().len() {
            for run in p.runs(line) {
                let font = db.font(run.font);
                for glyph in run.glyphs() {
                    font.outline(glyph.id, 16.0, &mut Shape::default());
                    font.paint_color(glyph.id, 16.0, 0xFF, &mut Layers::default());
                    font.bitmap(glyph.id, 16.0);
                }
            }
        }
    }
    assert!(accepted > rounds / 2, "{accepted}");
}

/// Bounds and number of parts of an outline.
#[derive(Debug)]
struct Shape {
    x: (f32, f32),
    y: (f32, f32),
    closed: usize,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            x: (f32::MAX, f32::MIN),
            y: (f32::MAX, f32::MIN),
            closed: 0,
        }
    }
}

impl Shape {
    fn add(&mut self, x: f32, y: f32) {
        self.x = (self.x.0.min(x), self.x.1.max(x));
        self.y = (self.y.0.min(y), self.y.1.max(y));
    }
}

impl OutlineSink for Shape {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
        self.add(x, y);
    }
    fn cubic_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
        self.add(x, y);
    }
    fn close(&mut self) {
        self.closed += 1;
    }
}

/// Keeps track of what is painted.
#[derive(Default, Debug)]
struct Layers {
    clips: usize,
    deepest: usize,
    groups: usize,
    fills: usize,
    gradients: usize,
    shape: Shape,
    drawn: bool,
}

impl OutlineSink for Layers {
    fn move_to(&mut self, x: f32, y: f32) {
        self.shape.move_to(x, y);
        self.drawn = true;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.shape.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.shape.quad_to(a, b, x, y);
    }
    fn cubic_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.shape.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.shape.close();
    }
}

impl ColorSink for Layers {
    fn begin_clip(&mut self) {
        self.clips += 1;
        self.deepest = self.deepest.max(self.clips);
    }
    fn end_clip(&mut self) {}
    fn pop_clip(&mut self) {
        self.clips -= 1;
    }
    fn fill(&mut self, fill: Fill<'_>, transform: &Transform) {
        assert!(self.clips > 0);
        assert!(transform.iter().all(|v| !v.is_nan()));
        self.fills += 1;
        if let Fill::Linear { stops, .. } | Fill::Radial { stops, .. } | Fill::Sweep { stops, .. } =
            fill
        {
            assert!(!stops.is_empty());
            self.gradients += 1;
        }
    }
    fn push_layer(&mut self) {
        self.groups += 1;
    }
    fn pop_layer(&mut self, _: Composite) {}
}

#[test]
fn outlines_are_where_the_metrics_say() {
    let mut db = FontDb::bundled();
    let id = db.find(&PLAIN);
    let font = db.font(id);
    let metrics = font.metrics(100.0);
    let mut shape = Shape::default();
    assert!(font.outline(font.glyph('H').unwrap(), 100.0, &mut shape));
    assert_eq!(shape.closed, 1);
    // Up is negative. The letter stands on the baseline and is as high as capitals are.
    assert!(shape.y.1.abs() < 0.1, "{shape:?}");
    assert!(
        (shape.y.0 + metrics.cap_height).abs() < 0.1,
        "{shape:?} {metrics:?}"
    );
    assert!(!font.outline(font.glyph(' ').unwrap(), 100.0, &mut Shape::default()));
    // An underline is below the baseline, a line through the text in the middle of small letters.
    let lines = font.decoration(100.0);
    assert!(lines.underline > 0.0 && lines.underline < metrics.descent);
    assert!(lines.strikethrough < 0.0 && lines.strikethrough > -metrics.cap_height);
    assert!(lines.underline_thickness > 2.0 && lines.underline_thickness < 12.0);
}

#[test]
fn layered_color_glyphs() {
    let mut db = FontDb::bundled();
    db.register(emoji_layers()).unwrap();
    let mut p = Paragraph::plain(
        "😀",
        TextStyle {
            size: 100.0,
            line: 120.0,
            ..PLAIN
        },
    );
    p.layout(&mut db, 500.0);
    let run = p.runs(0).next().unwrap();
    let glyph = run.glyphs().next().unwrap();
    let font = db.font(run.font);
    assert_eq!(font.format(glyph.id), GlyphFormat::Color);
    let mut layers = Layers::default();
    assert!(font.paint_color(glyph.id, 100.0, 0xFF, &mut layers));
    assert_eq!(layers.clips, 0, "every clip is removed again");
    assert!(
        layers.fills > 3 && layers.gradients > 0 && layers.drawn,
        "{layers:?}"
    );
    // About as large as the text, and standing around the baseline.
    let (width, height) = (
        layers.shape.x.1 - layers.shape.x.0,
        layers.shape.y.1 - layers.shape.y.0,
    );
    assert!(
        (90.0..140.0).contains(&width) && (90.0..140.0).contains(&height),
        "{layers:?}"
    );
    assert!(layers.shape.y.0 < -80.0 && layers.shape.y.1 > 0.0);
    assert_eq!(font.bitmap(glyph.id, 100.0), None);
    // Not for ordinary letters.
    let id = db.find(&PLAIN);
    let font = db.font(id);
    let a = font.glyph('a').unwrap();
    assert_eq!(font.format(a), GlyphFormat::Outline);
    assert!(!font.paint_color(a, 100.0, 0xFF, &mut Layers::default()));
}

#[test]
fn glyphs_that_are_pictures() {
    let mut db = FontDb::bundled();
    db.register(emoji_bitmaps()).unwrap();
    let mut p = Paragraph::plain(
        "👍",
        TextStyle {
            size: 32.0,
            line: 40.0,
            ..PLAIN
        },
    );
    p.layout(&mut db, 500.0);
    let run = p.runs(0).next().unwrap();
    let glyph = run.glyphs().next().unwrap();
    let font = db.font(run.font);
    assert_eq!(font.format(glyph.id), GlyphFormat::Bitmap);
    let bitmap = font.bitmap(glyph.id, 32.0).unwrap();
    let BitmapPixels::Png(data) = bitmap.pixels else {
        panic!("{bitmap:?}")
    };
    assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
    // It covers the width of the glyph, and stands around the baseline.
    assert!(
        (bitmap.width - run.width).abs() < 2.0,
        "{bitmap:?} {}",
        run.width
    );
    assert!(
        bitmap.y < -20.0 && bitmap.y + bitmap.height > 0.0,
        "{bitmap:?}"
    );
}

#[test]
fn colored_emoji_are_preferred() {
    let mut db = FontDb::bundled();
    db.register(emoji_layers()).unwrap();
    // Inter has a heart of its own. Whether it is used depends on how the character is asked for.
    let mut color = |text: &str| {
        let mut p = Paragraph::plain(text, PLAIN);
        p.layout(&mut db, 500.0);
        let run = p.runs(0).next().unwrap();
        db.font(run.font).format(run.glyphs().next().unwrap().id) == GlyphFormat::Color
    };
    assert!(color("❤\u{FE0F}"));
    assert!(!color("❤\u{FE0E}"));
    assert!(color("👍"));
}

/// Emoji that no font has can come from something else, as in a page.
#[test]
fn signs_that_something_else_paints() {
    let painter = SignPainter {
        width: |sign| if sign == "👋🏽" { 1.5 } else { 1.25 },
        paint: |sign, size, _| {
            (sign == "👋🏽").then(|| PaintedSign {
                left: 0,
                top: -(size as i32),
                width: 1,
                height: 1,
                pixels: vec![255; 4],
            })
        },
    };
    let mut db = FontDb::bundled();
    let widths = |db: &mut FontDb, text: &str| -> Vec<(GlyphFormat, f32)> {
        let mut p = Paragraph::plain(text, PLAIN);
        p.layout(db, 500.0);
        let runs: Vec<_> = p.runs(0).collect();
        let mut all = Vec::new();
        for run in runs {
            let font = db.font(run.font);
            let glyph = run.glyphs().next().unwrap();
            all.push((font.format(glyph.id), run.width));
        }
        all
    };
    assert_eq!(widths(&mut db, "👋🏽")[0].0, GlyphFormat::Outline);
    db.set_painter(painter);
    // One sign for a hand and its color, for three people, or for a flag, which is two letters.
    let family = "👨\u{200D}👩\u{200D}👧";
    let picture = |width: f32| vec![(GlyphFormat::Bitmap, width)];
    assert_eq!(widths(&mut db, "👋🏽"), picture(24.0));
    assert_eq!(widths(&mut db, family), picture(20.0));
    assert_eq!(widths(&mut db, "👋🏽👋🏽"), picture(48.0));
    let mut signs = |text: &str| {
        let mut p = Paragraph::plain(text, PLAIN);
        p.layout(&mut db, 500.0);
        p.runs(0).map(|run| run.glyphs().count()).sum::<usize>()
    };
    let flag = "🇩🇪";
    let wales = "🏴\u{E0067}\u{E0062}\u{E0077}\u{E006C}\u{E0073}\u{E007F}";
    for sign in ["👋🏽", family, flag, wales, "1\u{FE0F}\u{20E3}", "❤\u{FE0F}"] {
        assert_eq!(signs(sign), 1, "{sign}");
        assert_eq!(signs(&sign.repeat(3)), 3, "{sign}");
    }
    // Letters stay in their font, and so does a heart that is meant as one.
    let mixed = widths(&mut db, "Hi 👋🏽 you");
    let formats: Vec<_> = mixed.iter().map(|(format, _)| *format).collect();
    let letters = GlyphFormat::Outline;
    assert_eq!(formats, [letters, GlyphFormat::Bitmap, letters]);
    assert_eq!(widths(&mut db, "❤\u{FE0E}")[0].0, letters);

    let mut p = Paragraph::plain("👋🏽", PLAIN);
    p.layout(&mut db, 500.0);
    let run = p.runs(0).next().unwrap();
    let glyph = run.glyphs().next().unwrap();
    let sign = db.font(run.font).paint_sign(glyph.id, 32.0, 0xFF);
    assert_eq!(sign.unwrap().top, -32);

    // A font that has them comes first.
    db.register(emoji_layers()).unwrap();
    assert_eq!(widths(&mut db, "👍")[0].0, GlyphFormat::Color);
}

/// Looks at whatever the machine has, so it only checks what holds everywhere.
#[test]
fn fonts_of_the_machine() {
    let mut db = FontDb::system();
    for name in [
        "system",
        "system_mono",
        "system_serif",
        "system_rounded",
        "Arial, Helvetica",
        "No Such Font",
    ] {
        let family = db.family(name);
        let regular = db.find(&TextStyle { family, ..PLAIN });
        let mut p = Paragraph::plain(
            "Text, 漢字, ሰላም, 😀 and \u{E000}",
            TextStyle { family, ..PLAIN },
        );
        let size = p.layout(&mut db, 500.0);
        assert!(size.width > 0.0 && size.height > 0.0);
        assert_eq!(db.find(&TextStyle { family, ..PLAIN }), regular);
    }
    // Without any fonts there are boxes.
    let mut none = FontDb::new();
    let mut p = Paragraph::plain("abc", PLAIN);
    assert!(p.layout(&mut none, 500.0).width > 20.0);
}

#[test]
fn directories() {
    let mut db = FontDb::new();
    db.add_directory(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts"));
    let mono = db.family("JetBrains Mono");
    assert!(db.exists(mono));
    let id = db.find(&TextStyle {
        family: mono,
        ..PLAIN
    });
    assert!(db.font(id).has('→'));
}
