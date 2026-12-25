//! Shared by the integration tests.
#![allow(dead_code)]

use mosaic_text::{FontData, FontDb, Paragraph, ParagraphStyle, Span, TextStyle};

macro_rules! font {
    ($file:literal) => {
        FontData::from_static(include_bytes!(concat!("../fonts/", $file)))
    };
}

pub fn arabic() -> FontData {
    font!("arabic.ttf")
}
pub fn hebrew() -> FontData {
    font!("hebrew.ttf")
}
pub fn devanagari() -> FontData {
    font!("devanagari.ttf")
}
/// Amiri, which has "fi" and "ffi" as one glyph.
pub fn ligatures() -> FontData {
    font!("ligatures.ttf")
}
/// Noto Sans CJK with brackets, dots and quotation marks.
pub fn cjk() -> FontData {
    font!("cjk.otf")
}
pub fn emoji_layers() -> FontData {
    font!("emoji-colr.ttf")
}
pub fn emoji_bitmaps() -> FontData {
    font!("emoji-cbdt.ttf")
}

/// The bundled fonts, and small ones for more scripts.
pub fn many() -> FontDb {
    let mut db = FontDb::bundled();
    for data in [arabic(), hebrew(), devanagari(), emoji_layers()] {
        db.register(data).unwrap();
    }
    db
}

pub fn plain(text: &str) -> Paragraph {
    Paragraph::plain(text, TextStyle::default())
}

pub fn with(text: &str, change: impl FnOnce(&mut ParagraphStyle)) -> Paragraph {
    let mut style = ParagraphStyle::default();
    change(&mut style);
    Paragraph::new(
        &[Span {
            text,
            style: style.text,
        }],
        style,
    )
}

/// Lines as "x..end text", rounded to tenths of a px.
pub fn lines(p: &Paragraph, text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    p.lines()
        .iter()
        .map(|l| {
            let shown: String = chars[l.range()].iter().collect();
            format!("{:.1}..{:.1} {shown:?}", l.x(), l.x() + l.width())
        })
        .collect()
}

pub fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[track_caller]
pub fn assert_near(a: f32, b: f32) {
    assert!(near(a, b), "{a} is not {b}");
}

/// Numbers and positions of the glyphs on a line, from left to right.
pub fn glyphs(p: &Paragraph, line: usize) -> Vec<(u32, f32)> {
    p.runs(line)
        .flat_map(|r| r.glyphs())
        .map(|g| (g.id, g.x))
        .collect()
}
