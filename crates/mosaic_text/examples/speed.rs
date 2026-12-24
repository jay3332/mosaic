//! Lays out many different texts, to count what that costs and to compare the results of two versions.
//!
//! `cargo run --release -p mosaic_text --example speed -- <texts> [family] [words|mixed] [hash] [language=ja]`
//!
//! Compare the instructions of two numbers of texts (on a Mac `/usr/bin/time -l`), so that the start doesn't count.
//! With `hash` it prints a number for every thousand texts, from all glyphs, places and lines so far. Another family has
//! to give other numbers.

use mosaic_text::{Family, FontDb, Paragraph, ParagraphStyle, Span, TextStyle};

const WORDS: &str = "the of and a to in is you that it he was for on are as with his they I at be this have from or one had \
    by word but not what all were we when your can said there use an each which she do how their if will up other about \
    out many then them these so some her would make like him into time has look two more write go see number no way could \
    people my than first water been call who oil its now find long down day did get come made may part AVATAR Type Today \
    Wave Yes LTD. Tor, file office fluffy waffle difficult affine";
const SIGNS: [&str; 24] = [
    "->",
    "=>",
    "10:30",
    "12-34",
    "5x7",
    "(A)",
    "A-B",
    "$1,234.56",
    "50%",
    "a@b.org",
    "#12",
    "\"To\"",
    "it's",
    "1/2",
    "--",
    "!=",
    "e.g.",
    "[x]",
    "{y}",
    "~",
    "A:",
    ":)",
    "+1",
    "a_b",
];
const OTHERS: [&str; 16] = [
    "Größe",
    "naïve",
    "Žluťoučký",
    "Привет",
    "Ελλάδα",
    "—",
    "“so”",
    "…",
    "e\u{301}",
    "漢字",
    "한국어",
    "שלום",
    "سلام",
    "नमस्ते",
    "👩‍👩‍👧",
    "❤️",
];

/// Numbers that are the same everywhere (SplitMix64).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) % n as u64) as usize
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let count: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(1000);
    let words: Vec<&str> = WORDS.split_whitespace().collect();
    let mut db = FontDb::system();
    if let Some(language) = args.iter().find_map(|a| a.strip_prefix("language=")) {
        db.set_locale(language);
    }
    let family = match args.get(1).map(String::as_str) {
        None | Some("system" | "words" | "mixed" | "hash") => Family::SYSTEM,
        Some(name) => db.family(name),
    };
    assert!(db.exists(family), "there is no such family");
    let mut random = Random(1);
    let mut hash = 0u64;
    let add = |hash: &mut u64, n: u32| {
        *hash = (*hash ^ u64::from(n))
            .wrapping_mul(0x100_0000_01B3)
            .rotate_left(23)
    };
    let mut text = String::new();
    for n in 0..count {
        text.clear();
        for _ in 0..1 + random.below(6) {
            if !text.is_empty() {
                text.push(' ');
            }
            match random.below(if has("mixed") { 10 } else { 20 }) {
                0 | 1 if has("mixed") => text.push_str(SIGNS[random.below(SIGNS.len())]),
                2 if has("mixed") => text.push_str(OTHERS[random.below(OTHERS.len())]),
                3 => text.push_str(&random.below(100_000).to_string()),
                _ => text.push_str(words[random.below(words.len())]),
            }
        }
        let mut style = TextStyle {
            family,
            size: 13.0,
            line: 18.0,
            ..TextStyle::default()
        };
        if has("mixed") {
            style.size = [11.0, 13.0, 16.0, 22.5][random.below(4)];
            style.weight = [400, 400, 600, 700][random.below(4)];
            style.italic = random.below(8) == 0;
            style.tracking = [0.0, 0.0, 0.0, 0.5][random.below(4)];
        }
        let spans = [Span { text: &text, style }];
        let mut paragraph = Paragraph::new(
            &spans,
            ParagraphStyle {
                text: style,
                ..Default::default()
            },
        );
        let width = if has("mixed") {
            [f32::INFINITY, 120.0][random.below(2)]
        } else {
            f32::INFINITY
        };
        paragraph.layout(&mut db, width);
        if has("hash") {
            for line in 0..paragraph.lines().len() {
                for run in paragraph.runs(line) {
                    add(&mut hash, run.font.index() as u32);
                    add(&mut hash, run.width.to_bits());
                    for glyph in run.glyphs() {
                        add(&mut hash, glyph.id);
                        add(&mut hash, glyph.x.to_bits());
                        add(&mut hash, glyph.y.to_bits());
                    }
                }
            }
            if n % 1000 == 999 {
                println!("{hash:016x}");
            }
        }
    }
}
