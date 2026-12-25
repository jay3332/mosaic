//! Compares this crate with Core Text, on a Mac.
//!
//! ```sh
//! cargo run --release -p mosaic_text --example core_text -- lines en
//! ```
//!
//! What to compare is `lines`, `breaks`, `characters`, `metrics`, `outlines` or `glyphs`, and then come the language of
//! the user and how many examples to print of each difference. `lines` also takes words that a text has to contain,
//! `characters` and `outlines` a generic family, and `glyphs` a character: it compares all glyphs of the font that
//! character is from, in all weights.

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "../tests/core_text/compare.rs"]
#[allow(dead_code)]
mod compare;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "../tests/core_text/reference.rs"]
#[allow(dead_code)]
mod reference;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "../tests/core_text/texts.rs"]
mod texts;

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn main() {
    println!("There is no Core Text here.");
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn main() {
    use compare::{Difference, Fonts, Kind, Shape};
    use reference::Look;
    use std::collections::BTreeMap;

    // Without the setting that comes last when the program runs again, see `in_languages`.
    let args: Vec<String> = std::env::args()
        .skip(1)
        .take_while(|a| a != "-AppleLanguages")
        .collect();
    let arg = |n: usize, or: &'static str| args.get(n).map_or(or, |a| a.as_str());
    let (mode, language) = (arg(0, "lines"), arg(1, "en"));
    let shown: usize = arg(2, "2").parse().expect("a number");
    let only = arg(3, "");
    reference::in_languages(&[language]);
    let mut fonts = Fonts::new(language);

    let mut total = 0;
    let mut found: BTreeMap<(Kind, String), (usize, Vec<String>)> = BTreeMap::new();
    let mut add = |d: Option<Difference>| {
        total += 1;
        if let Some(d) = d {
            let entry = found.entry((d.kind, d.what)).or_default();
            entry.0 += 1;
            if entry.1.len() < shown {
                entry.1.push(d.detail);
            }
        }
    };
    let texts = || texts::TEXTS.iter().filter(|t| t.contains(only));
    match mode {
        "lines" => {
            for look in compare::looks() {
                for text in texts() {
                    add(compare::line(&mut fonts, text, &look, 0.002));
                }
            }
        }
        "breaks" => {
            for look in compare::looks() {
                for text in texts() {
                    for ems in [3.0, 5.0, 8.0, 13.0] {
                        add(compare::breaks(&mut fonts, text, &look, look.size * ems));
                    }
                }
            }
        }
        "glyphs" => {
            let c = only.chars().next().unwrap_or('字');
            for (size, weight) in (1..=9).flat_map(|n| [(16.0, n * 100), (40.0, n * 100)]) {
                let look = Look {
                    size,
                    weight,
                    ..Look::default()
                };
                let (id, theirs) = compare::both(&mut fonts, c, &look).expect("the same font");
                let count = unsafe { theirs.glyph_count() } as u32;
                for glyph in 0..count {
                    let (mut a, mut b) = (Shape::default(), Shape::default());
                    fonts.db.font(id).outline(glyph, size, &mut a);
                    reference::outline(&theirs, glyph, &mut b);
                    let distance = a.distance(&b);
                    add((distance > 0.005 * f64::from(size)).then(|| Difference {
                        kind: Kind::Glyph,
                        what: format!(
                            "{} {:?}",
                            fonts.name(id).shown,
                            reference::variation(&theirs)
                        ),
                        detail: format!(
                            "{glyph} at {size} {distance:.3}\n    ours   {a:?}\n    theirs {b:?}"
                        ),
                    }));
                }
            }
        }
        "characters" | "outlines" => {
            let family = mosaic_text::Generic::from_name(only);
            let look = |size, weight| Look {
                family: family.unwrap_or(mosaic_text::Generic::System),
                size,
                weight,
                ..Look::default()
            };
            let looks = if mode == "characters" {
                vec![look(16.0, 400)]
            } else {
                vec![look(16.0, 400), look(40.0, 700)]
            };
            for look in looks {
                for c in
                    (' '..=char::MAX).filter(|c| !matches!(*c as u32, 0xE000..=0xF8FF | 0xF0000..))
                {
                    let class = mosaic_text::unicode::Props::of(c);
                    if class.script() == mosaic_text::unicode::Script::UNKNOWN || c.is_control() {
                        continue;
                    }
                    let both = compare::both(&mut fonts, c, &look);
                    let code = format!("U+{:04X} {c}", c as u32);
                    match both {
                        Err(what) => add(Some(Difference {
                            kind: Kind::Font,
                            what,
                            detail: code,
                        })),
                        Ok(_) if mode == "characters" => add(None),
                        Ok((id, theirs)) => {
                            let font = fonts.db.font(id);
                            let Some(glyph) = font.glyph(c) else {
                                continue;
                            };
                            let (mut a, mut b) = (Shape::default(), Shape::default());
                            font.outline(glyph, look.size, &mut a);
                            reference::outline(&theirs, glyph, &mut b);
                            let distance = a.distance(&b);
                            add((distance > 0.005 * f64::from(look.size)).then(|| Difference {
                                kind: Kind::Glyph,
                                what: format!("{} {:?}", fonts.name(id).shown, reference::variation(&theirs)),
                                detail: format!("{code} {look:?} {distance:.3}\n    ours   {a:?}\n    theirs {b:?}"),
                            }));
                        }
                    }
                }
            }
        }
        "metrics" => {
            for look in compare::looks() {
                let style = compare::style(&mut fonts.db, &look);
                let id = fonts.db.find(&style);
                let theirs = reference::font(&look);
                let m = fonts.db.font(id).metrics(look.size);
                let ours = [m.ascent, m.descent, m.line_gap, m.x_height, m.cap_height];
                let numbers = reference::metrics(&theirs);
                let far = ours
                    .iter()
                    .zip(numbers)
                    .any(|(a, b)| (a - b).abs() > 0.002 * look.size);
                add(far.then(|| Difference {
                    kind: Kind::Place,
                    what: fonts.name(id).shown,
                    detail: format!(
                        "{look:?}\n    ours   {ours:?}\n    theirs {numbers:?} {:?}",
                        reference::variation(&theirs)
                    ),
                }));
            }
        }
        _ => panic!("lines, breaks, characters, outlines or metrics"),
    }

    let differences: usize = found.values().map(|f| f.0).sum();
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by_key(|((kind, _), (count, _))| (*kind, std::cmp::Reverse(*count)));
    for ((kind, what), (count, examples)) in found {
        println!("{count:6} {kind:?} {what}");
        for example in examples {
            println!("  {example}");
        }
    }
    println!("{differences} of {total} differ");
}
