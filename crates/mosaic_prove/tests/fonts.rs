//! No letter is wider than the prover assumes, in the fonts that come with Mosaic.

#![allow(missing_docs)]

use mosaic_prove::text::widest;
use mosaic_solver::Rational;
use mosaic_text::{Family, FontDb, Paragraph, TextStyle};

#[test]
fn letters_are_not_wider_than_assumed() {
    let mut db = FontDb::bundled();
    let mono = db.family("monospace");
    let usual: Vec<char> = ('\0'..='\u{ffff}')
        .filter(|c| widest(*c).is_some())
        .collect();
    assert!(usual.len() > 500, "only {} letters", usual.len());
    for family in [Family::SYSTEM, mono] {
        for (weight, italic) in [
            (100, false),
            (400, false),
            (400, true),
            (900, false),
            (900, true),
        ] {
            for size in [8.0, 14.0, 100.0] {
                let style = TextStyle {
                    family,
                    size,
                    weight,
                    italic,
                    ..TextStyle::default()
                };
                for c in &usual {
                    // Between two others, so that a space isn't dropped at the end.
                    let width = |db: &mut FontDb, text: &str| {
                        Paragraph::plain(text, style).natural_width(db)
                    };
                    let own = width(&mut db, &format!("n{c}n")) - width(&mut db, "nn");
                    let limit = widest(*c).unwrap() * Rational::from(size as i64);
                    assert!(
                        Rational::from_f64(f64::from(own)).is_none_or(|own| own <= limit),
                        "{c:?} is {own}px wide at {size}px, weight {weight}"
                    );
                }
            }
        }
    }
}
