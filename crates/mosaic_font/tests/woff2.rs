//! Fonts go into WOFF2 and out again.

mod common;

use std::path::Path;

use common::{fonts, only, seen};
use mosaic_font::{Letters, read_data, to_woff2};
use mosaic_text::TextStyle;

fn plain(name: &str, data: Vec<u8>) -> Vec<u8> {
    let (data, _) = read_data(Path::new(name), data).unwrap();
    data.to_vec()
}

/// The tables of a font, by name.
fn tables(font: &[u8]) -> Vec<(String, &[u8])> {
    let number = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let records = (0..count).map(|n| 12 + n * 16);
    let all = records.map(|at| {
        let name = String::from_utf8_lossy(&font[at..at + 4]).into_owned();
        (name, &font[number(at + 8)..][..number(at + 12)])
    });
    all.collect()
}

#[test]
fn nothing_is_lost() {
    for (name, data) in fonts() {
        let before = plain(&name, data);
        let packed = to_woff2(&before).unwrap();
        assert!(packed.len() * 10 < before.len() * 9, "{name}");
        let after = plain(&name, packed);
        let (old, new) = (tables(&before), tables(&after));
        let names = |all: &[(String, &[u8])]| -> Vec<String> {
            let names = all.iter().map(|(name, _)| name.clone());
            names.filter(|name| name != "DSIG").collect()
        };
        assert_eq!(names(&old), names(&new), "{name}");
        let same = |tag: &str| !["glyf", "loca", "head", "DSIG"].contains(&tag);
        for ((tag, old), (_, new)) in old.iter().zip(&new).filter(|((tag, _), _)| same(tag)) {
            assert!(old == new, "{name}: {tag}");
        }
        // Outlines can be written in more than one way.
        let letters = Letters::of_font(&before).unwrap();
        assert_eq!(letters, Letters::of_font(&after).unwrap());
        let text: String = letters.iter().take(3_000).collect();
        for weight in [100, 400, 850] {
            let style = TextStyle {
                weight,
                ..TextStyle::default()
            };
            let (old, new) = (&mut only(&before), &mut only(&after));
            assert!(
                seen(old, &text, style) == seen(new, &text, style),
                "{name} at {weight}"
            );
        }
    }
}

#[test]
fn as_small_as_those_of_others() {
    // These were made with fontTools from the files beside them.
    for name in [
        "Inter",
        "Inter-Italic",
        "JetBrainsMono",
        "JetBrainsMono-Italic",
    ] {
        let folder = common::root().join("assets/fonts");
        let ours = std::fs::read(folder.join(format!("{name}.ttf"))).unwrap();
        let ours = to_woff2(&ours).unwrap().len();
        let theirs = std::fs::read(folder.join(format!("{name}.woff2"))).unwrap();
        assert!(
            ours * 100 < theirs.len() * 101,
            "{name}: {ours}, {}",
            theirs.len()
        );
    }
}
