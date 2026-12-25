//! Texts, orders of calls and fonts that nobody expects.
//!
//! What follows from the length of a text may take twice as long for twice as much, but not four times: a megabyte
//! without a space comes from any network, and a program that lays it out for minutes doesn't answer any more. The
//! limits here are far above what the tests need, and far below what they needed when they were written.

use mosaic_text::{
    Cursor, Family, FontData, FontDb, FontError, Overflow, Paragraph, ParagraphStyle, Size, Span,
    TextStyle,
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

/// A paragraph has numbers of fonts, which mean others in another database.
#[test]
fn from_one_database_to_another() {
    let text = "שלום abc سلام";
    let of = |fonts: [FontData; 2]| {
        let mut db = FontDb::new();
        for font in fonts {
            db.register(font).unwrap();
        }
        db
    };
    let mut p = common::plain(text);
    p.layout(&mut of([common::arabic(), common::hebrew()]), 100.0);
    let mut other = of([common::hebrew(), common::arabic()]);
    let mut fresh = common::plain(text);
    assert_eq!(p.layout(&mut other, 100.0), fresh.layout(&mut other, 100.0));
    for line in 0..fresh.lines().len() {
        assert_eq!(common::glyphs(&p, line), common::glyphs(&fresh, line));
    }
}

/// Numbers of 16 bits, one after the other, as fonts have them.
fn numbers(all: impl IntoIterator<Item = usize>) -> Vec<u8> {
    let bytes = all.into_iter().flat_map(|n| (n as u16).to_be_bytes());
    bytes.collect()
}

/// A font with some tables replaced, and without others.
fn altered(font: &'static [u8], tables: &[(&[u8; 4], Option<Vec<u8>>)]) -> FontData {
    let short = |at: usize| usize::from(u16::from_be_bytes([font[at], font[at + 1]]));
    let long = |at: usize| short(at) << 16 | short(at + 2);
    let mut all: Vec<(&[u8], &[u8])> = (0..short(4))
        .map(|n| 12 + n * 16)
        .map(|at| (&font[at..at + 4], &font[long(at + 8)..][..long(at + 12)]))
        .collect();
    for (name, new) in tables {
        all.retain(|t| t.0 != *name);
        all.extend(new.as_ref().map(|new| (&name[..], &new[..])));
    }
    all.sort_unstable();
    let mut out = font[..4].to_vec();
    out.extend(numbers([all.len(), 0, 0, 0]));
    let mut at = 12 + all.len() * 16;
    for (name, table) in &all {
        out.extend(*name);
        out.extend(numbers([
            0,
            0,
            at >> 16,
            at,
            table.len() >> 16,
            table.len(),
        ]));
        at += table.len().next_multiple_of(4);
    }
    for (_, table) in &all {
        out.extend(*table);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    FontData::from(out)
}

const LATIN: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono.ttf");
const CJK: &[u8] = include_bytes!("fonts/cjk.otf");

/// Lays out text in a font, and returns how many of its glyphs there are.
fn shown(font: FontData, text: &str) -> usize {
    let mut db = FontDb::new();
    let family = db.register(font).unwrap();
    let style = TextStyle {
        family,
        ..TextStyle::default()
    };
    let mut p = Paragraph::plain(text, style);
    p.layout(&mut db, 500.0);
    (0..p.lines().len())
        .map(|line| common::glyphs(&p, line).iter().filter(|g| g.0 != 0).count())
        .sum()
}

/// 450 kB could take 2 GB, because all names can be the same part of the file.
#[test]
fn a_font_with_very_many_names() {
    let table = |count: usize, length: usize| {
        let mut table = numbers([0, count, 6 + count * 12]);
        for n in 0..count {
            // For Windows, in English, the name of the family.
            table.extend(numbers([3, 1, 0x409, 1, length, n % 500 * 2]));
        }
        table.extend(numbers((0..33_000).map(|n| 0x41 + n * 7 % 1000)));
        altered(LATIN, &[(b"name", Some(table))])
    };
    quickly("names", || {
        assert_eq!(shown(table(60_000, 20), "abc"), 3);
        // A font whose names are all too long to be any has none.
        let mut db = FontDb::new();
        let refused = db.register(table(60_000, 60_000));
        assert_eq!(refused, Err(FontError::Format));
    });
}

/// 20 kB took a minute and 7 GB, because many lists can be the same one.
#[test]
fn a_font_with_very_many_half_widths() {
    // No scripts, and one feature with ten lookups that are all the same one, which has the same part many times.
    let mut table = numbers([1, 0, 10, 12, 44, 0, 1]);
    table.extend(b"halt");
    table.extend(numbers([8, 0, 10].into_iter().chain(0..10)));
    assert_eq!(table.len(), 44);
    table.extend(numbers([10].into_iter().chain([22; 10])));
    let count = 5000;
    table.extend(numbers([1, 0, count]));
    table.extend(numbers((0..count).map(|_| 6 + count * 2)));
    // The smallest number, whose opposite there isn't, for all glyphs.
    table.extend(numbers([1, 8, 4, 0x8000, 2, 1, 0, 0xFFFE, 0]));
    let font = altered(CJK, &[(b"GPOS", Some(table))]);
    quickly("half widths", || assert_eq!(shown(font, "「」「"), 3));
}

/// Rules for letters are looked at when a font is used first. They took one and a half minutes, or half of one.
#[test]
fn fonts_with_rules_that_never_end() {
    // One script, one feature and one lookup.
    let start = |kind: usize, count: usize| {
        let mut table = numbers([1, 0, 10, 30, 44, 1]);
        table.extend(b"DFLT");
        table.extend(numbers([8, 4, 0, 0, 0xFFFF, 1, 0, 1]));
        table.extend(b"liga");
        table.extend(numbers([8, 0, 1, 0, 1, 4, kind, 0, count]));
        table.extend(numbers((0..count).map(|_| 6 + count * 2)));
        table
    };
    let all_glyphs = [2, 1, 0, 0xFFFE, 0];
    // Every glyph becomes the next one.
    let mut next = start(1, 1);
    next.extend(numbers([1, 6, 1].into_iter().chain(all_glyphs)));
    // Many rules, each with classes for 30,000 glyphs.
    let mut classes = start(6, 30_000);
    classes.extend(numbers([2, 16, 26, 26, 26, 1, 0, 0]));
    classes.extend(numbers(all_glyphs.into_iter().chain([1, 0, 30_000])));
    classes.extend(numbers((0..30_000).map(|_| 65_535)));
    // Many ligatures of 2,000 letters.
    let mut ligatures = start(4, 1);
    ligatures.extend(numbers([1, 8, 1, 18].into_iter().chain(all_glyphs)));
    ligatures.extend(numbers(
        [30_000].into_iter().chain((0..30_000).map(|_| 60_002)),
    ));
    ligatures.extend(numbers((0..2002).map(|n| if n == 1 { 2000 } else { 5 })));
    for (name, table) in [
        ("next", next),
        ("classes", classes),
        ("ligatures", ligatures),
    ] {
        let font = altered(LATIN, &[(b"GSUB", Some(table)), (b"GPOS", None)]);
        let count = quickly(name, || shown(font, "Hello"));
        assert!(count > 0, "{name}");
    }
}

/// The same feature, lookup and part of a table again and again, which took minutes for one line.
#[test]
fn a_font_with_the_same_feature_many_times() {
    for (table, feature, kind) in [(b"GPOS", b"kern", 2), (b"GSUB", b"tnum", 1)] {
        let many = 10_000;
        let again = |n: usize| (0..many).map(move |_| n);
        let (features, lookups) = (28 + many * 2, 40 + many * 4);
        let mut rules = numbers([1, 0, 10, features, lookups, 1]);
        rules.extend(b"DFLT");
        rules.extend(numbers([8, 4, 0, 0, 0xFFFF, many]));
        rules.extend(numbers(again(0)));
        assert_eq!(rules.len(), features);
        rules.extend(numbers([1]));
        rules.extend(feature);
        rules.extend(numbers([8, 0, many].into_iter().chain(0..many)));
        assert_eq!(rules.len(), lookups);
        rules.extend(numbers([many].into_iter().chain(again(2 + many * 2))));
        rules.extend(numbers([kind, 0, many]));
        rules.extend(numbers(again(6 + many * 2)));
        // For no glyph.
        rules.extend(numbers([1, 6, 0, 1, 0]));
        let font = altered(LATIN, &[(b"GPOS", None), (table, Some(rules))]);
        let mut db = FontDb::new();
        let family = db.register(font).unwrap();
        let style = TextStyle {
            family,
            tabular: true,
            ..TextStyle::default()
        };
        let text = "Hello 123 ".repeat(20);
        quickly("features", || {
            let mut p = Paragraph::plain(&text, style);
            p.layout(&mut db, 500.0);
            assert!(p.lines().len() > 1);
        });
    }
}

/// Lists of characters that go past the last one.
#[test]
fn a_font_with_impossible_characters() {
    let mut table = numbers([0, 1, 3, 10, 0, 12, 10, 0, 0, 100, 0, 0]);
    table.extend((u32::MAX - 20).to_be_bytes());
    table.extend(numbers([0, 40].into_iter().chain([3; 40])));
    let font = altered(LATIN, &[(b"cmap", Some(table))]);
    assert_eq!(shown(font, "abc 漢"), 0);
}

/// Links that lead back, and directories that are listed more than once.
#[cfg(unix)]
#[test]
fn directories_that_contain_themselves() {
    let dir = std::env::temp_dir().join(format!("mosaic_text_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("fonts/more.ttf")).unwrap();
    std::fs::write(dir.join("fonts/more.ttf/Any.ttf"), LATIN).unwrap();
    for n in 0..8 {
        std::os::unix::fs::symlink(&dir, dir.join(format!("fonts/back{n}"))).unwrap();
    }
    std::os::unix::fs::symlink("nowhere", dir.join("fonts/gone.ttf")).unwrap();
    let mut db = FontDb::new();
    quickly("links", || {
        for _ in 0..3 {
            db.add_directory(&dir);
            db.add_directory(dir.join("fonts/back1"));
            let family = db.family("JetBrains Mono");
            assert!(db.exists(family));
        }
    });
    std::fs::remove_dir_all(&dir).unwrap();
}
