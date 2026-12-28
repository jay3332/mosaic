//! A font with fewer letters shows texts that are made of them as the whole one does.

mod common;

use std::path::Path;

use common::{Random, fonts, only, seen};
use mosaic_font::{Keep, Letters, read_data, smaller};
use mosaic_text::TextStyle;

fn plain(name: &str, data: Vec<u8>) -> Vec<u8> {
    let (data, _) = read_data(Path::new(name), data).unwrap();
    data.to_vec()
}

fn cut(font: &[u8], text: &str) -> Option<Vec<u8>> {
    let letters = text.chars().collect();
    let keep = Keep {
        letters: Some(&letters),
        hints: false,
    };
    smaller(font, keep)
}

/// Every style that changes which rules of a font are used.
fn styles() -> Vec<TextStyle> {
    let plain = TextStyle::default();
    vec![
        plain,
        TextStyle {
            weight: 730,
            size: 31.0,
            ..plain
        },
        TextStyle {
            tabular: true,
            ligatures: false,
            weight: 100,
            ..plain
        },
        TextStyle {
            tracking: 1.0,
            italic: true,
            ..plain
        },
    ]
}

#[track_caller]
fn assert_same(name: &str, whole: &[u8], small: &[u8], texts: &[String]) {
    let (old, new) = (&mut only(whole), &mut only(small));
    for text in texts {
        for style in styles() {
            let (before, after) = (seen(old, text, style), seen(new, text, style));
            assert!(
                before == after,
                "{name}: {text:?} {:?}\nis {:?}\nand was {:?}",
                text.chars().map(u32::from).collect::<Vec<_>>(),
                after
                    .iter()
                    .map(|g| (g.0, g.1, g.2.0.len()))
                    .collect::<Vec<_>>(),
                before
                    .iter()
                    .map(|g| (g.0, g.1, g.2.0.len()))
                    .collect::<Vec<_>>(),
            );
        }
    }
}

#[test]
fn any_letters_of_any_font() {
    let mut random = Random(2026);
    let mut whole = 0;
    for (name, data) in fonts() {
        let font = plain(&name, data);
        let all: Vec<char> = Letters::of_font(&font).unwrap().iter().collect();
        for _ in 0..12 {
            // Letters that are next to each other have more to do with each other.
            let mut own: Vec<char> = Vec::new();
            for _ in 0..=random.below(6) {
                let first = random.below(all.len());
                let count = 1 + random.below(20);
                own.extend(all[first..].iter().take(count));
            }
            let texts: Vec<String> = (0..12)
                .map(|_| {
                    let count = 1 + random.below(12);
                    (0..count).map(|_| own[random.below(own.len())]).collect()
                })
                .collect();
            let small = cut(&font, &texts.concat());
            let Some(small) = small else {
                whole += usize::from(font.len() > 10_000);
                continue;
            };
            assert_same(&name, &font, &small, &texts);
        }
    }
    // In small fonts, the letters can need all others.
    assert!(whole < 6, "{whole} fonts couldn't be made smaller");
}

#[test]
fn texts_that_people_write() {
    let texts = [
        (
            "Inter.ttf",
            "AVAToday, “Wörter” → 5×5 1/2 ½ (fine) office ffi 11:11 a\u{301}e\u{308}",
        ),
        (
            "Inter.ttf",
            "e\u{302}\u{301} o\u{31B}\u{301} Ångström A\u{30A} й и\u{306} ϊ ι\u{308}\u{301}",
        ),
        (
            "Inter.ttf",
            "a\u{2009}b\u{2007}c\u{2008}d\u{202F}e\u{A0}f\u{2011}g",
        ),
        (
            "JetBrainsMono.ttf",
            "a != b => c <= d === e -> f |> g www 0x1F ...  ++ && //",
        ),
        // The font has the parts of some of these, and not the letters.
        ("JetBrainsMono.ttf", "ǸǹǏ ǚ Ǭ é\u{323} ê\u{323}"),
        ("arabic.ttf", "السلام عليكم ورحمة الله لا إله مُحَمَّد آب أب ؤ ئ"),
        ("hebrew.ttf", "שָׁלוֹם עוֹלָם (בְּרֵאשִׁית)"),
        ("devanagari.ttf", "नमस्ते दुनिया क्षत्रिय र्क कि हिन्दी श्री ज़"),
        ("ligatures.ttf", "office affine fi ffi fl difficult"),
        ("cjk.otf", "「こんにちは」、世界。（中文）“引”…"),
        ("emoji-colr.ttf", "👍🏽👨‍👩‍👧🇩🇪❤️😀1️⃣"),
        ("emoji-cbdt.ttf", "👍😀🇩🇪"),
        ("familjen.woff2", "Tiles – “fine” 1234"),
        ("math.woff2", "∀x ∈ ℝ: 𝑥² ≥ 0"),
    ];
    let fonts = fonts();
    for (name, text) in texts {
        let (_, data) = fonts.iter().find(|font| font.0 == name).unwrap();
        let font = plain(name, data.clone());
        let mut parts: Vec<String> = text.split(' ').map(str::to_owned).collect();
        parts.push(text.to_owned());
        for text in &parts {
            // Each word by itself needs only its own letters.
            let Some(small) = cut(&font, text) else {
                assert!(font.len() < 25_000, "{name}: {text}");
                continue;
            };
            assert_same(name, &font, &small, std::slice::from_ref(text));
        }
    }
}

#[test]
fn sizes() {
    let data = mosaic_text::assets::INTER;
    let latin: String = (' '..='~').chain('\u{A0}'..='ÿ').collect();
    let small = cut(data, &latin).unwrap();
    assert!(small.len() < 110_000, "{}", small.len());
    let word = cut(data, "Mosaic").unwrap();
    assert!(word.len() < 20_000, "{}", word.len());
    // Without knowing the letters, what nobody can turn on goes.
    let keep = Keep {
        letters: None,
        hints: false,
    };
    let (_, amiri) = fonts()
        .into_iter()
        .find(|font| font.0 == "cjk.otf")
        .unwrap();
    let all = smaller(&amiri, keep).unwrap();
    assert!(all.len() < amiri.len());
    assert_eq!(Letters::of_font(&all), Letters::of_font(&amiri));
}

#[test]
fn letters_that_a_font_does_not_have() {
    let small = cut(mosaic_text::assets::INTER, "漢字").unwrap();
    let letters = Letters::of_font(&small).unwrap();
    assert!(letters.has(' ') && letters.has('…') && !letters.has('漢') && !letters.has('b'));
}
