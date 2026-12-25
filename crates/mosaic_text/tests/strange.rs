//! Texts, orders of calls and fonts that nobody expects.
//!
//! What follows from the length of a text may take twice as long for twice as much, but not four times: a megabyte
//! without a space comes from any network, and a program that lays it out for minutes doesn't answer any more. The
//! limits here are far above what the tests need, and far below what they needed when they were written.

use mosaic_text::{
    Cursor, Family, FontDb, Overflow, Paragraph, ParagraphStyle, Size, Span, TextStyle,
};
use std::time::{Duration, Instant};

mod common;

/// Panics if something takes more than two seconds.
fn quickly<T>(what: &str, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = run();
    let took = start.elapsed();
    assert!(took < Duration::from_secs(2), "{what}: {took:?}");
    out
}

#[test]
fn long_text_without_a_place_to_break() {
    let mut db = common::many();
    let cases = [
        ("a word", Family::SYSTEM, "a", 400_000),
        // Every letter depends on its neighbors.
        ("connected letters", Family::SYSTEM, "ب", 30_000),
        // Ligatures for code join any number of them.
        ("a line of signs", Family::MONO, "=", 30_000),
        (
            "both directions",
            Family::SYSTEM,
            "\u{202B}א\u{202A}a",
            15_000,
        ),
    ];
    for (name, family, piece, count) in cases {
        let style = TextStyle {
            family,
            ..TextStyle::default()
        };
        let text = piece.repeat(count);
        let mut p = Paragraph::plain(&text, style);
        quickly(name, || {
            p.layout(&mut db, 100.0);
            p.layout(&mut db, 70.0);
        });
        assert!(p.lines().len() > 100, "{name}");
        assert!(p.lines().iter().all(|l| l.width() < 70.1), "{name}");
        // As many on each line as fit: the same as in a shorter text.
        let mut short = Paragraph::plain(&piece.repeat(count / 100), style);
        short.layout(&mut db, 70.0);
        for (long, short) in p.lines().iter().zip(short.lines()).take(10) {
            assert_eq!(long.range(), short.range(), "{name}");
        }
    }
}

#[test]
fn a_long_word_in_many_styles() {
    let mut db = FontDb::bundled();
    let span = |n: usize| Span {
        text: "a",
        style: TextStyle {
            size: 10.0 + (n % 2) as f32,
            ..TextStyle::default()
        },
    };
    let spans: Vec<Span<'_>> = (0..200_000).map(span).collect();
    let mut p = Paragraph::new(&spans, ParagraphStyle::default());
    quickly("styles", || p.layout(&mut db, 100.0));
}

#[test]
fn moving_in_lines_that_are_not_shown() {
    let mut db = FontDb::bundled();
    let marks = "\u{301}".repeat(50_000);
    let text = format!("shown\na{marks}b");
    let mut p = common::with(&text, |style| {
        style.max_lines = 1;
        style.overflow = Overflow::Clip;
    });
    p.layout(&mut db, 500.0);
    let (first, after) = (6, 6 + 50_001);
    quickly("moving", || {
        assert_eq!(p.next(first), after);
        assert_eq!(p.next(after), after + 1);
        // From the middle, too.
        assert_eq!(p.next(first + 500), after);
        assert_eq!(p.previous(after), first);
        assert_eq!(p.previous(first + 500), first);
        assert_eq!(p.previous(after + 1), after);
    });
}

/// A program changes a text, and before the next frame somebody presses an arrow key or moves the pointer.
#[test]
fn questions_between_a_change_and_the_next_layout() {
    let mut db = common::many();
    let texts = [
        "",
        "a",
        "two\nlines",
        "a longer text that needs several lines",
        "שלום abc عليكم",
        "\n\n\n",
        "👩\u{200D}👧 e\u{301}\t.",
    ];
    for before in texts {
        for after in texts {
            let mut p = common::plain(before);
            p.layout(&mut db, 60.0);
            p.update(
                &[Span {
                    text: after,
                    style: TextStyle::default(),
                }],
                ParagraphStyle::default(),
            );
            assert!(p.lines().is_empty());
            assert_eq!(p.size(), Size::default());
            assert!(!p.is_truncated());
            let len = p.len();
            for index in 0..len + 3 {
                for cursor in [Cursor::new(index), Cursor::after(index)] {
                    p.caret(cursor);
                    p.selection(0..index);
                    p.hit(index as f32 * 5.0, 20.0);
                    p.char_at(index as f32 * 5.0, 20.0);
                    assert_eq!(p.vertical(cursor, 1, 0.0), None);
                    // Without lines, keys still go the way that most text is read.
                    assert_eq!(p.right(cursor).index, p.next(index.min(len)));
                    assert_eq!(p.left(cursor).index, p.previous(index));
                    let line = p.hard_line_at(index);
                    assert_eq!(p.line_start(cursor).index, line.start);
                    assert_eq!(p.line_end(cursor).index, line.end);
                }
            }
            assert_eq!(p.runs(0).count(), 0);
            // Widths don't make lines either.
            p.natural_width(&mut db);
            p.least_width(&mut db);
            assert!(p.lines().is_empty());

            let mut fresh = common::plain(after);
            assert_eq!(p.layout(&mut db, 60.0), fresh.layout(&mut db, 60.0));
            assert_eq!(p.lines(), fresh.lines());
        }
    }
}
