//! The comparison that has to come out without differences, but for those that have a reason.

#[allow(dead_code)]
#[path = "compare.rs"]
mod compare;
#[allow(dead_code)]
#[path = "reference.rs"]
mod reference;
#[path = "texts.rs"]
mod texts;

use compare::{Fonts, Shape};
use mosaic_text::{BitmapPixels, Generic, GlyphFormat};
use reference::Look;
use std::{collections::HashMap, path::Path};

pub fn run() {
    // The languages decide which font Chinese characters and some signs are from.
    let all = ["en", "ja", "zh-Hans", "zh-Hant", "ko", "ar", "en,ja"];
    let language = &reference::in_languages(&all);
    let fonts = &mut Fonts::new(language);
    first_fonts(fonts);
    if is_known_system() {
        lines(fonts, language);
        outlines(fonts);
        // They are the same in every language.
        if language == all[0] {
            pictures(fonts);
        }
    }
    println!("{language}: like Core Text");
}

/// Which fonts there are, and which one is used for what, changes with the system. The numbers here are from macOS 26,
/// the first one with this file.
fn is_known_system() -> bool {
    if cfg!(target_os = "ios") {
        return true;
    }
    let folder = "/System/Library/PrivateFrameworks/FontServices.framework/Resources/Reserved";
    Path::new(folder).join("PingFangUI.ttc").exists()
}

fn first_fonts(fonts: &mut Fonts) {
    for look in compare::looks() {
        let style = compare::style(&mut fonts.db, &look);
        let id = fonts.db.find(&style);
        let name = fonts.name(id);
        let theirs = reference::font(&look);
        assert!(
            compare::same(&name, &theirs),
            "{look:?}: {} is {}",
            name.shown,
            reference::name(&theirs)
        );
    }
}

/// Why a text looks different on purpose, or in a way that nobody will notice.
fn reason(text: &str, look: &Look, language: &str) -> Option<&'static str> {
    let has = |from: char, to: char| text.chars().any(|c| (from..=to).contains(&c));
    let joined =
        has('\u{600}', '\u{8FF}') || has('\u{E00}', '\u{E7F}') || has('\u{1000}', '\u{109F}');
    let system = look.family == Generic::System;
    match () {
        () if cfg!(target_os = "ios") && text.contains(['☀', '✓', '♥', '❤', '☎']) => {
            Some("an iPhone shows emoji for signs that are text by default in Unicode")
        }
        () if look.tracking != 0.0 && (joined || has('\u{1800}', '\u{18AF}')) => Some(
            "Core Text pulls letters apart that are connected, and stacks. CSS and Mosaic don't",
        ),
        () if look.tracking != 0.0 && text.contains('Ĳ') => {
            Some("the space comes once for each character, not for each glyph of it")
        }
        () if has('\u{1000}', '\u{109F}') && look.weight < 300 => {
            Some("Core Text has the two lightest weights the wrong way around")
        }
        () if look.weight == 900 && look.italic && text.contains('─') => {
            Some("lines of tables are from another font in the heaviest italic")
        }
        () if look.weight == 900 && language.starts_with("zh") && text.contains(['·', '①']) => {
            Some("the middle dot and numbers in circles are a little bolder in the heaviest weight")
        }
        () if !system && has('\u{D80}', '\u{DFF}') => {
            Some("a vowel sign has no width in this font")
        }
        () if look.family == Generic::Rounded && look.italic => {
            Some("Core Text has no italic for it, and Mosaic slants it")
        }
        () if look.tracking != 0.0 && has('\u{590}', '\u{5FF}') => {
            Some("in text from right to left the space is on the left of a letter")
        }
        () if language.contains("ja") && text.contains('家') => {
            Some("Core Text shows Japanese people the Chinese form where a Chinese font stands in")
        }
        () if language == "ko" && look.family == Generic::Serif && text.contains('々') => {
            Some("it is from a Japanese font and not from a Chinese one")
        }
        () if has('Ա', '֏') && look.weight <= 300 => Some("a weight next to the right one"),
        () if (language.contains("zh") || language.contains("ja"))
            && text.contains(|c| "、。，「」『』（）《》〈〉【】〔〕“”".contains(c)) =>
        {
            Some(
                "Core Text has a rule of its own for signs next to each other and at the ends of a line",
            )
        }
        () => None,
    }
}

fn lines(fonts: &mut Fonts, language: &str) {
    let mut found = Vec::new();
    for look in compare::looks() {
        // One size of each kind is enough here: the font for small text, for large text, and between them.
        if look.weight == 400 && ![9.0, 13.0, 16.0, 17.0, 22.5, 40.0].contains(&look.size) {
            continue;
        }
        for text in texts::TEXTS {
            if reason(text, &look, language).is_none() {
                found.extend(compare::line(fonts, text, &look, 0.002).map(|d| d.detail));
            }
        }
    }
    assert!(
        found.is_empty(),
        "{language}: {} differ\n{}",
        found.len(),
        found.join("\n")
    );
}

/// Shapes from tables of each kind, with axes and without.
fn outlines(fonts: &mut Fonts) {
    let (mut shapes, mut pictures) = (0, 0);
    for (size, weight) in [(13.0, 400), (24.0, 700), (40.0, 300)] {
        let look = Look {
            size,
            weight,
            ..Look::default()
        };
        for c in "Rag&ß漢字这語龍、》ｖ｣聋擜匹趸한글かナעבאבنمஸกខ→♥👍😀🧑🟥".chars()
        {
            let (id, theirs) = compare::both(fonts, c, &look).unwrap();
            let font = fonts.db.font(id);
            let glyph = font.glyph(c).unwrap();
            if font.format(glyph) == GlyphFormat::Bitmap {
                let ours = font.bitmap(glyph, size).unwrap();
                let box_ = reference::bounds(&theirs, glyph);
                let far = [
                    ours.x - box_[0],
                    ours.y - box_[1],
                    ours.width - box_[2],
                    ours.height - box_[3],
                ];
                assert!(
                    far.iter().all(|d| d.abs() < 0.01 * size),
                    "{c} at {size}: {:?} is {box_:?}",
                    [ours.x, ours.y, ours.width, ours.height]
                );
                pictures += 1;
                continue;
            }
            let (mut a, mut b) = (Shape::default(), Shape::default());
            font.outline(glyph, size, &mut a);
            reference::outline(&theirs, glyph, &mut b);
            let distance = a.distance(&b);
            assert!(
                distance < 0.005 * f64::from(size),
                "{c} at {size}: {distance}\n{a:?}\n{b:?}"
            );
            shapes += 1;
        }
    }
    assert!(
        shapes > 60 && pictures >= 9,
        "{shapes} shapes and {pictures} pictures"
    );
}

/// All pictures of the font for emoji. Those of an iPhone are compared pixel by pixel. On a Mac they are PNG files, and
/// only those are compared that are another one in a mirror.
fn pictures(fonts: &mut Fonts) {
    let (mut same, mut mirrored) = (0, 0);
    for side in [40u16, 64, 96, 160] {
        let look = Look {
            size: side.into(),
            ..Look::default()
        };
        let (id, theirs) = compare::both(fonts, '👍', &look).unwrap();
        let font = fonts.db.font(id);
        let count = unsafe { theirs.glyph_count() } as u32;
        let ours = |glyph| {
            let is_picture = font.format(glyph) == GlyphFormat::Bitmap;
            is_picture.then(|| font.bitmap(glyph, side.into()).unwrap())
        };
        let mirror = |pixels: &[u8]| -> Vec<u8> {
            let rows = pixels.chunks(usize::from(side) * 4);
            rows.flat_map(|row| row.as_chunks::<4>().0.iter().rev().flatten().copied())
                .collect()
        };
        let originals: HashMap<_, _> = (0..count)
            .filter_map(|glyph| Some((ours(glyph)?, glyph)))
            .filter(|(picture, _)| !picture.mirrored)
            .filter_map(|(picture, glyph)| match picture.pixels {
                BitmapPixels::Png(data) => Some((data.as_ptr(), glyph)),
                _ => None,
            })
            .collect();
        for glyph in 0..count {
            let Some(picture) = ours(glyph) else { continue };
            let pixels = match picture.pixels {
                BitmapPixels::Png(_) if !picture.mirrored => continue,
                BitmapPixels::Png(data) => {
                    reference::picture(&theirs, originals[&data.as_ptr()], side.into())
                }
                other => {
                    let (width, height, pixels) = other.bgra().expect("a picture that can be read");
                    // A few are only there in another size.
                    if (width, height) != (side.into(), side.into()) {
                        continue;
                    }
                    pixels.into_owned()
                }
            };
            let pixels = if picture.mirrored {
                mirrored += 1;
                mirror(&pixels)
            } else {
                pixels
            };
            let expected = reference::picture(&theirs, glyph, side.into());
            let far = pixels
                .iter()
                .zip(&expected)
                .map(|(a, b)| a.abs_diff(*b))
                .max();
            assert!(far <= Some(1), "glyph {glyph} at {side}: {far:?}");
            same += 1;
        }
    }
    println!("{same} emoji have the same pixels, {mirrored} of them in a mirror");
    assert!(same >= mirrored && mirrored >= 4 * 100);
}
