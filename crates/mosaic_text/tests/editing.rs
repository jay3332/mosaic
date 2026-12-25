//! Carets, selections and moving around.

mod common;

use common::*;
use mosaic_text::{Affinity, Align, Cursor, FontDb, Paragraph};

fn laid_out(db: &mut FontDb, text: &str, width: f32) -> Paragraph {
    let mut p = with(text, |s| s.editable = true);
    p.layout(db, width);
    p
}

fn caret_x(p: &Paragraph, cursor: impl Into<Cursor>) -> f32 {
    p.caret(cursor.into()).x
}

#[test]
fn carets_and_clicks() {
    let mut db = FontDb::bundled();
    let p = laid_out(&mut db, "Hello world", 500.0);
    // Between the glyphs, whose places are known from the layout tests.
    for (index, x) in [(0, 0.0), (1, 11.828), (2, 21.07), (6, 42.64), (11, 84.486)] {
        assert!((caret_x(&p, index) - x).abs() < 0.02, "{index}");
    }
    let caret = p.caret(Cursor::new(3));
    assert_eq!((caret.y, caret.height), (0.0, 24.0));
    // The nearer edge of a character.
    assert_eq!(p.hit(5.0, 10.0).index, 0);
    assert_eq!(p.hit(7.0, 10.0).index, 1);
    // Outside of the text.
    assert_eq!(p.hit(-10.0, -10.0).index, 0);
    assert_eq!(p.hit(1000.0, 1000.0).index, 11);
    assert_eq!(p.char_at(13.0, 5.0), Some(1));
    assert_eq!((p.char_at(90.0, 5.0), p.char_at(5.0, 30.0)), (None, None));
}

#[test]
fn both_ends_of_a_wrapped_line() {
    let mut db = FontDb::bundled();
    let p = laid_out(&mut db, "The quick brown fox jumps", 80.0);
    // "The quick ", "brown fox ", "jumps"
    let (start, end) = (Cursor::new(10), Cursor::after(10));
    assert_eq!((p.line_of(start), p.line_of(end)), (1, 0));
    assert_eq!((p.caret(start).x, p.caret(start).y), (0.0, 24.0));
    // After the space that hangs, but not outside of the text.
    assert!(p.caret(end).y == 0.0 && p.caret(end).x > 74.0 && p.caret(end).x <= 80.0);
    assert_eq!(p.hit(79.9, 5.0), end);
    assert_eq!(p.line_end(Cursor::new(3)), end);
    assert_eq!(p.line_start(end), Cursor::new(0));
    assert_eq!(p.line_start(start), start);
}

#[test]
#[cfg(feature = "shaping")]
fn ligatures_have_carets_inside() {
    let mut db = FontDb::bundled();
    let family = db.register(ligatures()).unwrap();
    let mut p = Paragraph::plain(
        "offix",
        mosaic_text::TextStyle {
            family,
            ..Default::default()
        },
    );
    let whole = p.layout(&mut db, 100.0).width;
    // Three characters in the second of three glyphs.
    assert_eq!(glyphs(&p, 0).len(), 3);
    let at: Vec<f32> = (0..=5).map(|i| caret_x(&p, i)).collect();
    assert_near(at[1], glyphs(&p, 0)[1].1);
    assert_near(at[4], glyphs(&p, 0)[2].1);
    assert_near(at[2] - at[1], at[3] - at[2]);
    assert_near(at[3] - at[2], at[4] - at[3]);
    assert_eq!(p.hit(at[2] + 1.0, 5.0).index, 2);
    let selected = p.selection(2..3);
    assert!(near(selected[0].x, at[2]) && near(selected[0].width, at[3] - at[2]));
    // Broken inside of it, what is left on each line is shaped again: "of", "fi" as another ligature, "x".
    p.layout(&mut db, whole - 5.0);
    assert_eq!(p.lines()[0].range(), 0..4);
    p.layout(&mut db, at[3] - 1.0);
    let glyphs_and_lines: Vec<_> = (0..p.lines().len())
        .map(|n| (p.lines()[n].range(), glyphs(&p, n).len()))
        .collect();
    assert_eq!(glyphs_and_lines, [(0..2, 2), (2..4, 1), (4..5, 1)]);
}

#[test]
fn characters_as_people_see_them() {
    let mut db = many();
    let text = "e\u{301}👩\u{200D}👧🇩🇪\r\nx";
    let p = laid_out(&mut db, text, 500.0);
    let mut stops = vec![0];
    while *stops.last().unwrap() < p.len() {
        stops.push(p.next(*stops.last().unwrap()));
    }
    assert_eq!(stops, [0, 2, 5, 7, 9, 10]);
    let mut back = vec![p.len()];
    while *back.last().unwrap() > 0 {
        back.push(p.previous(*back.last().unwrap()));
    }
    back.reverse();
    assert_eq!(back, stops);
    // From inside of one.
    assert_eq!((p.previous(4), p.next(4)), (2, 5));
    assert_eq!(caret_x(&p, 3), caret_x(&p, 2));
}

#[test]
fn words() {
    let mut db = FontDb::bundled();
    let text = "Don't stop, 3.14 now.\nNext";
    let p = laid_out(&mut db, text, 500.0);
    let word = |cursor: Cursor| {
        text.chars().collect::<Vec<_>>()[p.word_at(cursor)]
            .iter()
            .collect::<String>()
    };
    assert_eq!(word(Cursor::new(2)), "Don't");
    assert_eq!(word(Cursor::new(5)), " ");
    assert_eq!(word(Cursor::after(5)), "Don't");
    assert_eq!(word(Cursor::new(10)), ",");
    assert_eq!(word(Cursor::new(13)), "3.14");
    assert_eq!(word(Cursor::new(21)), ".");

    let mut ends = vec![0];
    while *ends.last().unwrap() < p.len() {
        ends.push(p.next_word_end(*ends.last().unwrap()));
    }
    assert_eq!(ends, [0, 5, 10, 16, 20, 26]);
    let mut starts = vec![p.len()];
    while *starts.last().unwrap() > 0 {
        starts.push(p.previous_word_start(*starts.last().unwrap()));
    }
    assert_eq!(starts, [26, 22, 17, 12, 6, 0]);
    let mut starts = vec![0];
    while *starts.last().unwrap() < p.len() {
        starts.push(p.next_word_start(*starts.last().unwrap()));
    }
    assert_eq!(starts, [0, 6, 10, 12, 17, 20, 21, 22, 26]);
    assert_eq!(p.hard_line_at(24), 22..26);
}

#[test]
fn up_and_down() {
    let mut db = FontDb::bundled();
    let p = laid_out(&mut db, "a long line\nhi\nanother line\n", 500.0);
    let start = Cursor::new(9);
    let x = p.caret(start).x;
    let short = p.vertical(start, 1, x).unwrap();
    assert_eq!(short.index, 14);
    // Back at the same distance from the left, although the line in between is short.
    let third = p.vertical(short, 1, x).unwrap();
    assert!((p.caret(third).x - x).abs() < 6.0);
    assert_eq!(p.vertical(third, -2, x).unwrap().index, 9);
    // The empty line at the end, and then nothing.
    let last = p.vertical(third, 1, x).unwrap();
    assert_eq!((last.index, p.line_of(last)), (28, 3));
    assert_eq!(p.vertical(last, 1, x), None);
    assert_eq!(p.vertical(start, -1, x), None);
}

#[test]
fn selections() {
    let mut db = FontDb::bundled();
    let p = laid_out(&mut db, "one\n\ntwo", 500.0);
    let rects = p.selection(1..7);
    assert_eq!(rects.len(), 3);
    assert!(near(rects[0].x, caret_x(&p, 1)) && rects[0].width > 18.0);
    // The empty line shows that it is selected.
    assert!(rects[1].x == 0.0 && near(rects[1].width, 4.445) && rects[1].y == 24.0);
    assert!(rects[2].x == 0.0 && near(rects[2].right(), caret_x(&p, 7)));
    assert!(p.selection(2..2).is_empty());
    // Wrapped lines, centered.
    let mut p = with("The quick brown fox", |s| s.align = Align::Center);
    p.layout(&mut db, 80.0);
    let rects = p.selection(0..19);
    assert_eq!(rects.len(), 2);
    assert!(near(rects[0].x, p.lines()[0].x()) && rects[0].right() <= 80.0);
}

#[test]
#[cfg(feature = "shaping")]
fn both_directions() {
    let mut db = many();
    // Seen as: a b ג ב א c
    let p = laid_out(&mut db, "abאבגc", 500.0);
    let after_b = caret_x(&p, Cursor::after(2));
    let before_c = caret_x(&p, Cursor::new(5));
    // One position, two places: after b, or before alef, which is at the right end of the Hebrew.
    assert_near(caret_x(&p, Cursor::new(2)), before_c);
    assert_near(caret_x(&p, Cursor::after(5)), after_b);
    assert!(caret_x(&p, 3) > caret_x(&p, 4));

    // The arrow keys go the way they point.
    let mut at = Cursor::new(0);
    let mut path = vec![at.index];
    let mut x = caret_x(&p, at);
    loop {
        let next = p.right(at);
        if next.index == p.len() && caret_x(&p, next) <= x {
            break;
        }
        assert!(caret_x(&p, next) > x, "{next:?}");
        x = caret_x(&p, next);
        at = next;
        path.push(at.index);
        if path.len() > 10 {
            break;
        }
    }
    assert_eq!(path, [0, 1, 2, 4, 3, 2, 6]);
    while caret_x(&p, at) > 0.0 {
        let next = p.left(at);
        assert!(caret_x(&p, next) < caret_x(&p, at));
        at = next;
    }

    // From "b" to "ב": two separate places.
    let rects = p.selection(1..4);
    assert_eq!(rects.len(), 2);
    assert_near(rects[0].right(), after_b);
    assert_near(rects[1].right(), before_c);
    let width: f32 = rects.iter().map(|r| r.width).sum();
    let all: f32 = p.selection(0..6).iter().map(|r| r.width).sum();
    assert!(width < all && near(all, p.size().width));
}

#[test]
#[cfg(feature = "shaping")]
fn moving_right_visits_every_place_once() {
    let mut db = many();
    for text in [
        "abc def",
        "שלום עולם",
        "ab שלום 12 cd",
        "السلام x لا",
        "a\u{301}b\u{200B}c",
    ] {
        let p = laid_out(&mut db, text, 1000.0);
        let mut at = p.hit(-1.0, 0.0);
        let mut steps = 0;
        let line = p.lines()[0];
        while caret_x(&p, at) < line.x() + line.width() - 0.01 {
            let next = p.right(at);
            assert!(
                caret_x(&p, next) > caret_x(&p, at),
                "{text:?} {at:?} {next:?}"
            );
            at = next;
            steps += 1;
        }
        let mut visible = 0;
        let mut index = 0;
        while index < p.len() {
            let next = p.next(index);
            let wide =
                (caret_x(&p, Cursor::new(index)) - caret_x(&p, Cursor::after(next))).abs() > 0.01;
            visible += usize::from(wide);
            index = next;
        }
        assert_eq!(steps, visible, "{text:?}");
    }
}

#[test]
fn arrow_keys_go_on_to_the_next_line() {
    let mut db = FontDb::bundled();
    let p = laid_out(&mut db, "ab\ncd", 500.0);
    assert_eq!(p.right(Cursor::new(2)), Cursor::new(3));
    assert_eq!(p.left(Cursor::new(3)), Cursor::new(2));
    assert_eq!(p.left(Cursor::new(0)), Cursor::new(0));
    assert_eq!(p.right(Cursor::new(5)), Cursor::new(5));
    // At the end of a wrapped line, the caret goes to the start of the next.
    let p = laid_out(&mut db, "The quick brown", 80.0);
    let at = p.right(Cursor::new(9));
    assert_eq!(
        (at.index, at.affinity, p.line_of(at)),
        (10, Affinity::Downstream, 1)
    );
}

/// Positions of the caret on the way to one side, until it doesn't get any further.
fn path(p: &Paragraph, from: usize, right: bool) -> Vec<usize> {
    let mut at = Cursor::new(from);
    let mut out = vec![from];
    while out.len() < 30 {
        let next = if right { p.right(at) } else { p.left(at) };
        let back = p.line_of(next) == p.line_of(at)
            && (caret_x(p, next) - caret_x(p, at)) * if right { 1.0 } else { -1.0 } < -0.01;
        if back || next == at {
            break;
        }
        at = next;
        out.push(at.index);
    }
    out
}

#[test]
fn arrow_keys_do_not_skip_the_start_of_a_line() {
    let mut db = FontDb::bundled();
    // The space after "ab" hangs, so the caret at both of its sides is at the edge.
    let p = laid_out(&mut db, "ab cd", 20.0);
    assert_eq!(p.lines().len(), 2);
    assert_eq!(path(&p, 0, true), [0, 1, 2, 3, 4, 5]);
    assert_eq!(path(&p, 5, false), [5, 4, 3, 2, 1, 0]);
    // Several of them are passed one by one.
    let p = laid_out(&mut db, "ab   cd", 20.0);
    assert_eq!(path(&p, 0, true), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(path(&p, 7, false), [7, 6, 5, 4, 3, 2, 1, 0]);
}

#[test]
#[cfg(feature = "shaping")]
fn arrow_keys_in_wrapped_lines_with_both_directions() {
    let mut db = many();
    let mut wrapped = |text: &str, first: usize| {
        let one = laid_out(&mut db, text, 1000.0);
        let start = text.chars().take(first).collect::<String>();
        let width = laid_out(&mut db, start.trim_end(), 1000.0).size().width;
        assert!(width < one.size().width);
        let p = laid_out(&mut db, text, width + 0.5);
        let starts: Vec<usize> = p.lines().iter().map(|l| l.range().start).collect();
        assert_eq!(starts, [0, first], "{text:?}");
        p
    };
    // Seen as "ab בא " and "12". The space at the end belongs to the line, not to the Hebrew word.
    let p = wrapped("ab אב 12", 6);
    assert_eq!(path(&p, 8, false), [8, 7, 6, 5, 4, 5, 2, 1, 0]);
    assert_eq!(path(&p, 0, true), [0, 1, 2, 3, 4, 3, 6, 7, 8]);
    // Seen as " ab בא" and "12". The space at the end is on the left. From there the caret comes to the right side of the
    // number, which is its end.
    let p = wrapped("אב ab 12", 6);
    assert_eq!(path(&p, 0, false), [0, 1, 2, 3, 4, 3, 6, 8, 7, 6]);
    assert_eq!(path(&p, 6, true), [6, 7, 8, 6, 5, 4, 5, 2, 1, 0]);
    // Seen as "ab ־בא" and "דג". What is seen at the end of the first line isn't what the second one starts with.
    let p = wrapped("ab אב־גד", 6);
    assert_eq!(path(&p, 0, true), [0, 1, 2, 3, 5, 4, 3, 8, 7, 6]);
    assert_eq!(path(&p, 6, false), [6, 7, 8, 3, 4, 5, 6, 2, 1, 0]);
}

/// An empty line has the direction of the layout, but between lines in Hebrew the caret goes on over it.
#[test]
#[cfg(feature = "shaping")]
fn arrow_keys_go_on_over_an_empty_line() {
    let mut db = many();
    let p = laid_out(&mut db, "אב\n\nגד", 500.0);
    assert_eq!(path(&p, 0, false), [0, 1, 2, 3, 4, 5, 6]);
    let p = laid_out(&mut db, "ab\n\ncd", 500.0);
    assert_eq!(path(&p, 6, false), [6, 5, 4, 3, 2, 1, 0]);
}
