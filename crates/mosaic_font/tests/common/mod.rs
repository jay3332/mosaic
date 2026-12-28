//! Shared by the integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use mosaic_text::{
    FontData, FontDb, Generic, OutlineSink, Paragraph, ParagraphStyle, Span, TextStyle,
};

/// The folder with everything.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every font in the repository, with its name.
pub fn fonts() -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    for folder in [
        "assets/fonts",
        "crates/mosaic_text/tests/fonts",
        "site/fonts",
    ] {
        for file in std::fs::read_dir(root().join(folder)).unwrap() {
            let place = file.unwrap().path();
            let ending = place.extension().unwrap_or_default().to_str().unwrap();
            if matches!(ending, "ttf" | "otf" | "woff2") {
                let name = place.file_name().unwrap().to_str().unwrap().to_owned();
                all.push((name, std::fs::read(&place).unwrap()));
            }
        }
    }
    all.sort();
    assert!(all.len() >= 17, "{}", all.len());
    all
}

/// Numbers that are the same each time.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// A database with nothing but one font, for all families.
pub fn only(font: &[u8]) -> FontDb {
    let mut db = FontDb::new();
    let family = db.register(FontData::from(font.to_vec())).unwrap();
    let name = db.family_name(family).to_owned();
    for generic in Generic::ALL {
        db.set_generic(generic, &name);
    }
    db
}

#[derive(Default, PartialEq, Debug)]
pub struct Shape(pub Vec<(u8, [i32; 6])>);

impl OutlineSink for Shape {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put(0, [x, y, 0.0, 0.0, 0.0, 0.0]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.put(1, [x, y, 0.0, 0.0, 0.0, 0.0]);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.put(2, [a, b, x, y, 0.0, 0.0]);
    }
    fn cubic_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.put(3, [a, b, c, d, x, y]);
    }
    fn close(&mut self) {
        self.put(4, [0.0; 6]);
    }
}

impl Shape {
    fn put(&mut self, kind: u8, places: [f32; 6]) {
        self.0
            .push((kind, places.map(|n| (n * 256.0).round() as i32)));
    }
}

/// A glyph that is seen: where it is, and its outlines.
pub type Seen = (i32, i32, Shape);

/// What a text looks like.
pub fn seen(db: &mut FontDb, text: &str, style: TextStyle) -> Vec<Seen> {
    let mut text = Paragraph::new(
        &[Span { text, style }],
        ParagraphStyle {
            text: style,
            ..ParagraphStyle::default()
        },
    );
    text.layout(db, 1e6);
    let mut out = Vec::new();
    for line in 0..text.lines().len() {
        for run in text.runs(line) {
            for glyph in run.glyphs() {
                let mut shape = Shape::default();
                let font = db.font(run.font);
                font.outline(glyph.id, run.size, &mut shape);
                let place = |n: f32| (n * 64.0).round() as i32;
                out.push((place(glyph.x), place(glyph.y), shape));
            }
        }
    }
    out
}
