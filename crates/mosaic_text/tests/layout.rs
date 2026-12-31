//! Exact layouts with the bundled fonts, which are the same on every machine.
//!
//! The positions of glyphs were checked against the original HarfBuzz, with the same fonts and settings. Differences
//! are below 0.02 px over a line, because it rounds variations to whole font units.

mod common;

use common::*;
use mosaic_text::{
    Align, Direction, Family, FontDb, Overflow, Paragraph, ParagraphStyle, Span, TextStyle, Wrap,
};

const PANGRAM: &str = "The quick brown fox jumps over the lazy dog, and then it naps.";

/// Compares numbers and positions of the glyphs on the first line.
#[track_caller]
fn assert_glyphs(p: &Paragraph, expected: &[(u32, f32, f32)]) {
    let found: Vec<_> = p
        .runs(0)
        .flat_map(|r| r.glyphs())
        .map(|g| (g.id, g.x, g.y - p.first_baseline()))
        .collect();
    let same = |a: &(u32, f32, f32), b: &(u32, f32, f32)| {
        a.0 == b.0 && (a.1 - b.1).abs() < 0.02 && (a.2 - b.2).abs() < 0.02
    };
    assert!(
        found.len() == expected.len() && found.iter().zip(expected).all(|(a, b)| same(a, b)),
        "{found:?}\n{expected:?}"
    );
}

fn styled(db: &mut FontDb, text: &str, style: TextStyle) -> Paragraph {
    let mut p = Paragraph::plain(text, style);
    p.layout(db, f32::INFINITY);
    p
}

#[test]
fn glyphs_of_a_label() {
    let mut db = FontDb::bundled();
    let p = styled(&mut db, "Hello world", TextStyle::default());
    assert_glyphs(
        &p,
        &[
            (151, 0.0, 0.0),
            (535, 11.828, 0.0),
            (636, 21.07, 0.0),
            (636, 24.883, 0.0),
            (669, 28.695, 0.0),
            (1497, 38.195, 0.0),
            (805, 42.641, 0.0),
            (669, 55.328, 0.0),
            (729, 64.828, 0.0),
            (636, 70.963, 0.0),
            (520, 74.775, 0.0),
        ],
    );
    assert!((p.size().width - 84.486).abs() < 0.02);
    assert_eq!(p.size().height, 24.0);
    // 15.5 px above and 3.86 px below the baseline leave 4.64 px, half of which go on top.
    assert_near(p.first_baseline(), 17.82);
    assert_near(p.last_baseline(), 17.82);
}

#[test]
fn weight_slant_and_optical_size() {
    let mut db = FontDb::bundled();
    let style = TextStyle {
        size: 28.0,
        weight: 700,
        italic: true,
        ..TextStyle::default()
    };
    let p = styled(&mut db, "Bold: AV", style);
    assert_glyphs(
        &p,
        &[
            (65, 0.0, 0.0),
            (669, 18.156, 0.0),
            (636, 34.617, 0.0),
            (520, 41.658, 0.0),
            (1307, 58.584, 0.0),
            (1497, 65.994, 0.0),
            (2, 72.133, 0.0),
            (412, 89.465, 0.0),
        ],
    );
}

#[test]
fn digits_of_equal_width() {
    let mut db = FontDb::bundled();
    let tabular = TextStyle {
        tabular: true,
        ..TextStyle::default()
    };
    let p = styled(&mut db, "0123456789", tabular);
    let steps: Vec<f32> = glyphs(&p, 0).windows(2).map(|w| w[1].1 - w[0].1).collect();
    assert!(steps.iter().all(|s| (s - 10.367).abs() < 0.01), "{steps:?}");
    let width = |db: &mut FontDb, text, style| styled(db, text, style).size().width;
    assert_near(
        width(&mut db, "11:11", tabular),
        width(&mut db, "08:59", tabular),
    );
    assert!(
        width(&mut db, "11:11", TextStyle::default())
            < width(&mut db, "08:59", TextStyle::default()) - 5.0
    );
}

#[test]
#[cfg(feature = "shaping")]
fn code_ligatures() {
    let mut db = FontDb::bundled();
    let mono = TextStyle {
        family: mosaic_text::Family::MONO,
        ..TextStyle::default()
    };
    let p = styled(&mut db, "a -> b", mono);
    // The arrow is made of other glyphs than "-" and ">", in the same two cells.
    let arrow = [
        (180, 0.0, 0.0),
        (680, 9.6, 0.0),
        (1159, 19.2, 0.0),
        (621, 28.8, 0.0),
        (680, 38.4, 0.0),
        (205, 48.0, 0.0),
    ];
    assert_glyphs(&p, &arrow);
    // Not with letters spaced out.
    let p = styled(
        &mut db,
        "a -> b",
        TextStyle {
            tracking: 1.0,
            ..mono
        },
    );
    assert_near(p.size().width, 6.0 * 10.6);
    // Nor in a style without them: every sign is the glyph it has on its own.
    let plain = TextStyle {
        ligatures: false,
        ..mono
    };
    for text in ["a -> b", "a != b", "a <= b", "--help"] {
        let ids = |p: &Paragraph| glyphs(p, 0).iter().map(|g| g.0).collect::<Vec<_>>();
        let alone: Vec<_> = text
            .chars()
            .flat_map(|c| ids(&styled(&mut db, &c.to_string(), mono)))
            .collect();
        let p = styled(&mut db, text, plain);
        assert_eq!(ids(&p), alone, "{text}");
        assert_near(p.size().width, text.len() as f32 * 9.6);
        assert_ne!(ids(&styled(&mut db, text, mono)), alone, "{text}");
    }
}

/// Inter itself has an arrow for `->` and a multiplication sign for the x in `5x5`. The bundled one shows what is written.
#[test]
#[cfg(feature = "shaping")]
fn signs_stay_as_they_are_written() {
    let mut db = FontDb::bundled();
    let ids = |p: &Paragraph| glyphs(p, 0).iter().map(|g| g.0).collect::<Vec<_>>();
    for italic in [false, true] {
        let style = TextStyle {
            italic,
            ..TextStyle::default()
        };
        let mut alone = |text: &str| -> Vec<_> {
            text.chars()
                .flat_map(|c| ids(&styled(&mut db, &c.to_string(), style)))
                .collect()
        };
        let texts = [
            "a->b",
            "-->",
            "<->",
            "=>",
            "<=>",
            "5x5",
            "1920 x 1080",
            "photo-2x3.png",
        ];
        let written = texts.map(&mut alone);
        let colon = alone("12:30");
        for (text, written) in texts.iter().zip(written) {
            assert_eq!(ids(&styled(&mut db, text, style)), written, "{text}");
        }
        // The colon between digits stands at their height, which is another glyph for the same sign.
        assert_ne!(ids(&styled(&mut db, "12:30", style)), colon);
    }
}

#[test]
fn wrapping() {
    let mut db = FontDb::bundled();
    let mut p = plain(PANGRAM);
    assert!((p.natural_width(&mut db) - 469.82).abs() < 0.05);
    // "jumps"
    assert!((p.least_width(&mut db) - 46.95).abs() < 0.02);

    let size = p.layout(&mut db, 200.0);
    assert_eq!(
        lines(&p, PANGRAM),
        [
            "0.0..153.0 \"The quick brown fox \"",
            "0.0..183.5 \"jumps over the lazy dog, \"",
            "0.0..124.4 \"and then it naps.\"",
        ]
    );
    assert_near(size.width, 183.526);
    assert_eq!(size.height, 72.0);
    p.layout(&mut db, 120.0);
    assert_eq!(
        lines(&p, PANGRAM),
        [
            "0.0..74.0 \"The quick \"",
            "0.0..74.6 \"brown fox \"",
            "0.0..110.9 \"jumps over the \"",
            "0.0..100.6 \"lazy dog, and \"",
            "0.0..92.0 \"then it naps.\"",
        ]
    );
    // Exactly as wide as a line needs to be.
    p.layout(&mut db, 153.02);
    assert_eq!(p.lines()[0].range(), 0..20);
    p.layout(&mut db, 152.9);
    assert_eq!(p.lines()[0].range(), 0..16);
}

#[test]
fn words_that_do_not_fit() {
    let mut db = FontDb::bundled();
    let mut p = plain("The quick");
    p.layout(&mut db, 40.0);
    assert_eq!(
        lines(&p, "The quick"),
        ["0.0..28.9 \"The \"", "0.0..32.0 \"quic\"", "0.0..8.7 \"k\""]
    );
    // At least one character per line. Spaces don't get a line of their own.
    p.layout(&mut db, 0.0);
    let shown: Vec<_> = p.lines().iter().map(|l| l.range()).collect();
    assert_eq!(shown, [0..1, 1..2, 2..4, 4..5, 5..6, 6..7, 7..8, 8..9]);
    // Characters stay whole.
    let mut p = plain("e\u{301}\u{327}xy\u{308}");
    p.layout(&mut db, 1.0);
    assert_eq!(
        p.lines().iter().map(|l| l.range()).collect::<Vec<_>>(),
        [0..3, 3..4, 4..6]
    );
}

#[test]
fn where_lines_may_break() {
    let mut db = many();
    let mut check = |text: &str, expected: &[&str]| {
        let mut p = plain(text);
        let least = p.least_width(&mut db);
        p.layout(&mut db, least);
        let chars: Vec<char> = text.chars().collect();
        let found: Vec<String> = p
            .lines()
            .iter()
            .map(|l| chars[l.range()].iter().collect())
            .collect();
        assert_eq!(found, expected, "{text:?}");
    };
    check(
        "well-known state of the art",
        &["well-", "known ", "state ", "of the ", "art"],
    );
    check("10\u{A0}km 1,234.50", &["10\u{A0}km ", "1,234.50"]);
    check(
        "https://example.com/path",
        &["https://", "example.com/", "path"],
    );
    check("漢字かな。交じり", &["漢字", "か", "な。", "交じ", "り"]);
    check("(a) “quoted” end", &["(a) ", "“quoted” ", "end"]);
    check("zero\u{200B}width", &["zero\u{200B}", "width"]);
    check(
        "no\u{2060}break-\u{2060}here",
        &["no\u{2060}break-\u{2060}here"],
    );
}

#[test]
fn ellipsis() {
    let mut db = FontDb::bundled();
    let mut check = |max_lines, width: f32, expected: &[&str]| {
        let mut p = with(PANGRAM, |s| {
            s.overflow = Overflow::Ellipsis;
            s.max_lines = max_lines;
        });
        let size = p.layout(&mut db, width);
        assert_eq!(lines(&p, PANGRAM), expected);
        assert!(p.is_truncated());
        assert!(size.width <= width || width < 13.5);
        // The ellipsis is the last glyph.
        let last = *glyphs(&p, p.lines().len() - 1).last().unwrap();
        assert_eq!(last.0, db.font(db_font(&p)).glyph('…').unwrap());
        assert_near(last.1 + 13.463, p.lines().last().unwrap().width());
    };
    check(1, 200.0, &["0.0..198.1 \"The quick brown fox jum\""]);
    check(1, 198.0, &["0.0..184.1 \"The quick brown fox ju\""]);
    // No space before it.
    check(1, 47.0, &["0.0..42.4 \"The\""]);
    check(1, 14.0, &["0.0..13.5 \"\""]);
    check(1, 5.0, &["0.0..13.5 \"\""]);
    check(
        2,
        200.0,
        &[
            "0.0..153.0 \"The quick brown fox \"",
            "0.0..197.0 \"jumps over the lazy dog,\"",
        ],
    );

    // Nothing is cut when it fits.
    let one = |s: &mut ParagraphStyle| (s.overflow, s.max_lines) = (Overflow::Ellipsis, 1);
    let mut p = with(PANGRAM, one);
    p.layout(&mut db, 470.0);
    assert!(!p.is_truncated());
    assert_eq!(p.least_width(&mut db), 0.0);
    // More hard lines than can be shown.
    let mut p = with("one\ntwo", one);
    let natural = p.natural_width(&mut db);
    assert_eq!(p.layout(&mut db, natural).width, natural);
    assert_eq!(lines(&p, "one\ntwo"), ["0.0..41.6 \"one\""]);
    assert!(p.is_truncated());
    // Without a limit it is broken like any text, but can still get as narrow as it must.
    let mut p = with(PANGRAM, |s| s.overflow = Overflow::Ellipsis);
    p.layout(&mut db, 100.0);
    assert!(p.lines().len() > 4 && !p.is_truncated());
    assert_eq!(p.least_width(&mut db), 0.0);
}

fn db_font(p: &Paragraph) -> mosaic_text::FontId {
    p.runs(0).next().unwrap().font
}

#[test]
fn cutting() {
    let mut db = FontDb::bundled();
    let mut p = with(PANGRAM, |s| s.overflow = Overflow::Clip);
    let size = p.layout(&mut db, 100.0);
    assert_eq!(p.lines().len(), 1);
    assert!((size.width - 469.82).abs() < 0.05);
    assert_eq!(p.least_width(&mut db), 0.0);
    // A limited number of lines without an ellipsis.
    let mut p = with(PANGRAM, |s| s.max_lines = 2);
    p.layout(&mut db, 200.0);
    assert_eq!((p.lines().len(), p.is_truncated()), (2, true));
    p.layout(&mut db, 300.0);
    assert_eq!((p.lines().len(), p.is_truncated()), (2, false));
}

#[test]
fn alignment() {
    let mut db = many();
    let mut check = |text: &str, align, expected: &[&str]| {
        let mut p = with(text, |s| s.align = align);
        p.layout(&mut db, 200.0);
        assert_eq!(lines(&p, text), expected);
    };
    check(
        PANGRAM,
        Align::Center,
        &[
            "23.5..176.5 \"The quick brown fox \"",
            "8.2..191.8 \"jumps over the lazy dog, \"",
            "37.8..162.2 \"and then it naps.\"",
        ],
    );
    check(
        PANGRAM,
        Align::End,
        &[
            "47.0..200.0 \"The quick brown fox \"",
            "16.5..200.0 \"jumps over the lazy dog, \"",
            "75.6..200.0 \"and then it naps.\"",
        ],
    );
    check(
        PANGRAM,
        Align::Justify,
        &[
            "0.0..200.0 \"The quick brown fox \"",
            "0.0..200.0 \"jumps over the lazy dog, \"",
            "0.0..124.4 \"and then it naps.\"",
        ],
    );
}

/// The layout decides which side a line keeps to, and its letters in which direction it is read.
#[test]
#[cfg(feature = "shaping")]
fn sides_are_those_of_the_layout() {
    let mut db = many();
    let mut check = |text: &str, rtl, align, expected: &[&str]| {
        let mut p = with(text, |s| (s.align, s.rtl) = (align, rtl));
        p.layout(&mut db, 200.0);
        assert_eq!(lines(&p, text), expected);
    };
    let text = "Hi\nשלום";
    let left = ["0.0..15.6 \"Hi\"", "0.0..33.3 \"שלום\""];
    let right = ["184.4..200.0 \"Hi\"", "166.7..200.0 \"שלום\""];
    check(text, false, Align::Start, &left);
    check(text, false, Align::End, &right);
    check(text, true, Align::Start, &right);
    check(text, true, Align::Justify, &right);
    check(text, true, Align::End, &left);

    // What is too wide shows where it begins.
    let text = "שלום שלום שלום\nabcdefghijkl";
    for rtl in [false, true] {
        let mut p = with(text, |s| {
            (s.overflow, s.rtl, s.align) = (Overflow::Clip, rtl, Align::End)
        });
        p.layout(&mut db, 50.0);
        let [hebrew, latin] = p.lines() else {
            panic!("two lines")
        };
        assert_near(hebrew.x() + hebrew.width(), 50.0);
        assert_near(latin.x(), 0.0);
    }
}

/// Numbers and signs are written from left to right in all languages.
#[test]
#[cfg(feature = "shaping")]
fn texts_without_letters() {
    let mut db = many();
    for text in ["+12%", "-10°", "(3)", "12 / 34", ""] {
        let mut p = with(text, |s| s.rtl = true);
        p.layout(&mut db, 200.0);
        // Nothing decides about the caret in an empty field but the layout.
        assert!(!p.lines()[0].is_rtl(), "{text:?}");
        assert_eq!(p.direction_at(0) == Direction::RightToLeft, text.is_empty());
        let mut from_left = plain(text);
        from_left.layout(&mut db, 200.0);
        let shift = 200.0 - from_left.size().width;
        for (a, b) in glyphs(&p, 0).iter().zip(glyphs(&from_left, 0)) {
            assert_eq!(a.0, b.0);
            assert_near(a.1, b.1 + shift);
        }
    }
    // By hand it's the other way.
    let mut p = with("12!", |s| s.direction = Direction::RightToLeft);
    p.layout(&mut db, 200.0);
    let mark = db.font(db_font(&p)).glyph('!').unwrap();
    assert_eq!(glyphs(&p, 0)[0].0, mark);
}

/// A word that is cut after a space ends where its last letter does, as a line does that is broken there.
#[test]
fn spaces_at_the_end_of_a_cut_word() {
    let mut db = FontDb::bundled();
    // There is no break before an exclamation mark, not even after a space.
    let text = "Bonjour !";
    let word = plain("Bonjour").layout(&mut db, 200.0).width;
    let mut p = with(text, |s| s.align = Align::End);
    p.layout(&mut db, word + 6.0);
    assert_eq!(p.lines()[0].range(), 0..8);
    assert_near(p.lines()[0].width(), word);
    assert_near(p.lines()[0].x(), 6.0);
    assert_near(p.size().width, word);
}

/// Spaces at the end count as long as nothing is broken there.
#[test]
fn spaces_have_a_width() {
    let mut db = FontDb::bundled();
    let mut other = FontDb::bundled();
    let mut width = |text: &str| {
        let mut p = plain(text);
        (p.natural_width(&mut other), p.least_width(&mut other))
    };
    let space = width("a a").0 - 2.0 * width("a").0;
    assert!(space > 3.0);
    assert_near(width("    ").0, 4.0 * space);
    assert_eq!(width("    ").1, 0.0);
    assert_near(width("a  ").0, width("a").0 + 2.0 * space);
    assert_near(width("a  ").1, width("a").0);
    assert_near(width("a  \nb").0, width("a  ").0);
    assert_near(width("a\tb\t").0, width("\t\t").0);

    // They hang where there is no room for them, and after a line that had to be broken.
    let (word, both) = (width("one").0, width("one  ").0);
    let mut p = with("one  ", |s| s.align = Align::End);
    let mut places = |room: f32| {
        p.layout(&mut db, room);
        (p.lines()[0].x(), p.lines()[0].width())
    };
    assert_eq!(places(100.0), (100.0 - both, both));
    assert_eq!(places(both - 2.0), (0.0, both - 2.0));
    assert_eq!(places(word), (0.0, word));
    assert_eq!(places(100.0), (100.0 - both, both));
    let text = "one  two  ";
    let mut p = with(text, |s| s.align = Align::End);
    p.layout(&mut db, 60.0);
    let [first, last] = p.lines() else {
        panic!("two lines")
    };
    assert_near(first.width(), word);
    assert!(last.width() > width("two").0 + space);
}

/// The shape of a pyramid is worse than two lines that are equally long.
#[test]
fn balanced_lines() {
    let mut db = FontDb::bundled();
    let mut broken = |text: &str, width: f32, wrap, max_lines| {
        let mut p = with(text, |s| (s.wrap, s.max_lines) = (wrap, max_lines));
        p.layout(&mut db, width);
        let chars: Vec<char> = text.chars().collect();
        let lines = p.lines().iter();
        lines
            .map(|l| chars[l.range()].iter().collect::<String>())
            .collect::<Vec<_>>()
    };
    let title = "A short title that is a little too long";
    assert_eq!(
        broken(title, 240.0, Wrap::Auto, 0),
        ["A short title that is a little too ", "long"]
    );
    let equal = ["A short title that ", "is a little too long"];
    assert_eq!(broken(title, 240.0, Wrap::Balance, 0), equal);
    assert_eq!(broken(title, 240.0, Wrap::Balance, 2), equal);
    assert_eq!(broken(title, 600.0, Wrap::Balance, 0), [title]);
    // Each hard line by itself.
    let two = format!("{title}\n{title}\nEnd");
    let mut expected = equal.to_vec();
    expected.extend([equal[0], equal[1], "End"]);
    assert_eq!(broken(&two, 240.0, Wrap::Balance, 0), expected);
    // If lines are missing, those that are there are full.
    let full = broken(title, 100.0, Wrap::Auto, 2);
    assert_eq!(broken(title, 100.0, Wrap::Balance, 2), full);
    // Long texts are no titles, and words stay whole.
    let long = [title; 6].join(" ");
    let usual = broken(&long, 200.0, Wrap::Auto, 0);
    assert!(usual.len() > mosaic_text::MOST_BALANCED);
    assert_eq!(broken(&long, 200.0, Wrap::Balance, 0), usual);
    let word = "An Unbreakablecompound of it";
    let usual = broken(word, 90.0, Wrap::Auto, 0);
    assert_eq!(broken(word, 90.0, Wrap::Balance, 0), usual);
}

#[test]
fn text_that_stays_on_its_line() {
    let mut db = FontDb::bundled();
    let text = "Run it at once\nand again";
    let mut p = with(text, |s| s.wrap = Wrap::Off);
    let natural = p.natural_width(&mut db);
    assert_eq!(p.least_width(&mut db), natural);
    p.layout(&mut db, 40.0);
    assert_eq!(p.lines().len(), 2);
    assert_near(p.lines()[0].width(), natural);
    // Each line that is too long says so.
    let mut p = with(text, |s| {
        (s.wrap, s.overflow) = (Wrap::Off, Overflow::Ellipsis)
    });
    assert_eq!(p.least_width(&mut db), 0.0);
    p.layout(&mut db, 80.0);
    assert_eq!(p.lines().len(), 2);
    assert!(p.lines()[0].width() <= 80.0 && p.is_truncated());
    assert!(!p.lines()[0].is_hard() && p.lines()[1].is_hard());

    // Only some words.
    let style = TextStyle::default();
    let kept = TextStyle {
        kept: true,
        ..style
    };
    let parts = |texts: &[(&str, bool)]| {
        let style = |is_kept| if is_kept { kept } else { style };
        let spans = texts.iter().map(|(text, is_kept)| Span {
            text,
            style: style(*is_kept),
        });
        Paragraph::new(&spans.collect::<Vec<_>>(), ParagraphStyle::default())
    };
    let shown = |p: &Paragraph, texts: &[(&str, bool)]| -> Vec<String> {
        let chars: Vec<char> = texts.iter().flat_map(|t| t.0.chars()).collect();
        let lines = p.lines().iter();
        lines.map(|l| chars[l.range()].iter().collect()).collect()
    };
    let texts = [
        ("Write ", false),
        ("git commit -m", true),
        (" at the end", false),
    ];
    let mut p = parts(&texts);
    p.layout(&mut db, 110.0);
    assert_eq!(
        shown(&p, &texts),
        ["Write ", "git commit -m ", "at the end"]
    );
    let command = plain("git commit -m").natural_width(&mut db);
    assert_near(p.least_width(&mut db), command);
    // It isn't torn apart even where it is too wide, but two of them are.
    p.layout(&mut db, 50.0);
    let lines = ["Write ", "git commit -m ", "at the ", "end"];
    assert_eq!(shown(&p, &texts), lines);
    let texts = [("one two ", true), ("three four", true)];
    let mut p = parts(&texts);
    p.layout(&mut db, 90.0);
    assert_eq!(shown(&p, &texts), ["one two ", "three four"]);
}

/// Lines of a paragraph are equally high, whatever fonts are in them, unless a part has higher lines itself.
#[test]
fn parts_with_another_baseline() {
    let mut db = FontDb::bundled();
    let style = TextStyle::default();
    let mut laid = |part: TextStyle| {
        let span = |text, style| Span { text, style };
        let spans = [span("Look at ", style), span("code", part)];
        let mut p = Paragraph::new(&spans, ParagraphStyle::default());
        let height = p.layout(&mut db, 500.0).height;
        let ys: Vec<f32> = p.runs(0).map(|r| r.y).collect();
        (height, p.first_baseline(), ys)
    };
    let plain = laid(style);
    let code = TextStyle {
        family: Family::MONO,
        size: 14.0,
        ..style
    };
    assert_eq!(laid(code), plain);
    let large = TextStyle {
        size: 30.0,
        ..style
    };
    assert_eq!(laid(large), plain);
    let high = TextStyle {
        line: 36.0,
        ..large
    };
    assert_eq!(laid(high).0, 36.0);
    // Raised words move alone.
    for raise in [6.0, -3.0, 40.0] {
        let small = TextStyle {
            size: 11.0,
            raise,
            ..style
        };
        let (height, baseline, ys) = laid(small);
        assert_eq!((height, baseline), (plain.0, plain.1));
        assert_eq!(ys, [baseline, baseline - raise]);
    }
}

#[test]
fn justified_text() {
    let mut db = FontDb::bundled();
    let mut plain = plain(PANGRAM);
    plain.layout(&mut db, 200.0);
    let mut p = with(PANGRAM, |s| s.align = Align::Justify);
    p.layout(&mut db, 200.0);
    // Three gaps share what is free.
    let gap = (200.0 - plain.lines()[0].width()) / 3.0;
    let (before, after) = (glyphs(&plain, 0), glyphs(&p, 0));
    for (n, shift) in [
        (0, 0.0),
        (2, 0.0),
        (4, 1.0),
        (10, 2.0),
        (16, 3.0),
        (18, 3.0),
    ] {
        assert_near(after[n].1, before[n].1 + shift * gap);
    }
    // In a width without end there is nothing to fill.
    p.layout(&mut db, f32::INFINITY);
    assert!((p.size().width - 469.82).abs() < 0.05);
}

#[test]
fn tabs() {
    let mut db = FontDb::bundled();
    // Eight spaces of 4.4453 px each.
    let stop = 35.5625;
    let p = styled(&mut db, "a\tb\tc", TextStyle::default());
    let at: Vec<f32> = glyphs(&p, 0).iter().map(|g| g.1).collect();
    assert_eq!(at.len(), 3);
    assert!(
        (at[1] - stop).abs() < 0.02 && (at[2] - 2.0 * stop).abs() < 0.03,
        "{at:?}"
    );
    // Columns line up over several lines.
    let p = styled(&mut db, "x\t1\nlonger\t2", TextStyle::default());
    assert!((glyphs(&p, 0)[1].1 - stop).abs() < 0.02);
    assert!((glyphs(&p, 1)[6].1 - 2.0 * stop).abs() < 0.03);
}

#[test]
fn soft_hyphens() {
    let mut db = FontDb::bundled();
    let text = "hyphen\u{AD}ation";
    let mut p = plain(text);
    let whole = p.layout(&mut db, 200.0).width;
    assert!((whole - plain("hyphenation").layout(&mut db, 200.0).width).abs() < 0.2);
    let visible = glyphs(&p, 0).len();
    assert_eq!(visible, 11);
    p.layout(&mut db, whole - 1.0);
    assert_eq!(p.lines().len(), 2);
    let hyphen = db.font(db_font(&p)).glyph('\u{2010}').unwrap();
    assert_eq!(glyphs(&p, 0).last().unwrap().0, hyphen);
    assert_eq!(p.lines()[1].range(), 7..12);
    // The hyphen has to fit, too.
    let first = p.lines()[0].width();
    p.layout(&mut db, first);
    assert_eq!(p.lines()[0].range(), 0..7);
    p.layout(&mut db, first - 0.5);
    assert_eq!((p.lines()[0].range(), glyphs(&p, 0).len()), (0..7, 6));
    assert_near(p.least_width(&mut db), first);
}

#[test]
fn line_breaks_in_the_text() {
    let mut db = FontDb::bundled();
    let text = "one\r\n\u{2028}two\n";
    let mut p = plain(text);
    assert_eq!(p.layout(&mut db, 100.0).height, 72.0);
    let ranges = |p: &Paragraph| p.lines().iter().map(|l| l.range()).collect::<Vec<_>>();
    assert_eq!(ranges(&p), [0..3, 5..5, 6..9]);
    // In a text field there is a place for the caret after the last one.
    let mut p = with(text, |s| s.editable = true);
    assert_eq!(p.layout(&mut db, 100.0).height, 96.0);
    assert_eq!(ranges(&p), [0..3, 5..5, 6..9, 10..10]);
    // An empty text is one line high.
    for text in ["", "\n"] {
        assert_eq!(plain(text).layout(&mut db, 100.0).height, 24.0);
    }
}

/// How a text is divided into parts doesn't change its lines.
#[test]
fn line_breaks_between_parts() {
    let mut db = FontDb::bundled();
    let text = "a\r\nb\r\r\n\n\rc\r\n";
    let style = TextStyle::default();
    let whole = with(text, |s| s.editable = true);
    let ranges = |p: &Paragraph| p.lines().iter().map(|l| l.range()).collect::<Vec<_>>();
    for first in 0..=text.len() {
        for second in first..=text.len() {
            let spans = [&text[..first], &text[first..second], &text[second..]];
            let spans = spans.map(|text| Span { text, style });
            let mut p = Paragraph::new(&spans, *whole.style());
            p.layout(&mut db, 100.0);
            assert_eq!(
                ranges(&p),
                [0..1, 3..4, 5..5, 7..7, 8..8, 9..10, 12..12],
                "{spans:?}"
            );
            assert_eq!((p.len(), p.next(1), p.previous(3)), (12, 3, 1));
        }
    }
}

/// A line break is on the line that it ends, so its font counts there.
#[test]
fn line_breaks_in_a_higher_font() {
    let mut db = FontDb::bundled();
    let style = TextStyle::default();
    let high = TextStyle {
        line: 40.0,
        ..style
    };
    let mut heights = |parts: &[(&str, TextStyle)]| {
        let spans: Vec<_> = parts
            .iter()
            .map(|(text, style)| Span {
                text,
                style: *style,
            })
            .collect();
        let mut p = Paragraph::new(&spans, ParagraphStyle::default());
        p.layout(&mut db, 100.0);
        p.lines().iter().map(|l| l.height()).collect::<Vec<_>>()
    };
    assert_eq!(heights(&[("one\ntwo", style)]), [24.0, 24.0]);
    // As with a character that has no width.
    assert_eq!(
        heights(&[("one", style), ("\u{200B}", high), ("\ntwo", style)]),
        [40.0, 24.0]
    );
    assert_eq!(
        heights(&[("one", style), ("\n", high), ("two", style)]),
        [40.0, 24.0]
    );
    // On an empty line, too, and with the higher half of a line break that is divided.
    assert_eq!(
        heights(&[("one\n", style), ("\n", high), ("two", style)]),
        [24.0, 40.0, 24.0]
    );
    for (a, b) in [(style, high), (high, style)] {
        assert_eq!(
            heights(&[("one", style), ("\r", a), ("\n", b), ("two", style)]),
            [40.0, 24.0]
        );
    }
    // A lower one changes nothing.
    let low = TextStyle {
        line: 10.0,
        ..style
    };
    assert_eq!(
        heights(&[("one", style), ("\n", low), ("two", style)]),
        [24.0, 24.0]
    );
}

#[test]
fn sizes_and_baselines() {
    let mut db = FontDb::bundled();
    let small = TextStyle::default();
    let large = TextStyle {
        size: 32.0,
        line: 40.0,
        color: 1,
        ..small
    };
    let spans = [
        Span {
            text: "small ",
            style: small,
        },
        Span {
            text: "large",
            style: large,
        },
    ];
    let mut p = Paragraph::new(&spans, ParagraphStyle::default());
    let size = p.layout(&mut db, 500.0);
    // 31 above and 7.72 below, in 40. The small text is 17.82 above and 6.18 below.
    assert_near(p.first_baseline(), 31.64);
    assert_near(size.height, 40.0);
    let runs: Vec<_> = p.runs(0).map(|r| (r.span, r.color, r.size, r.y)).collect();
    assert_eq!(runs.len(), 2);
    assert_eq!((runs[0].0, runs[0].1, runs[0].2), (0, 0, 16.0));
    assert_eq!((runs[1].0, runs[1].1, runs[1].2), (1, 1, 32.0));
    assert!(runs.iter().all(|r| near(r.3, 31.64)));
    // A line that is too low for its text still puts it in the middle.
    let low = styled(
        &mut db,
        "low",
        TextStyle {
            line: 10.0,
            ..small
        },
    );
    assert_near(low.first_baseline(), 15.5 + (10.0 - 19.36) / 2.0);
}

#[test]
fn colors_do_not_change_the_layout() {
    let mut db = FontDb::bundled();
    let style = TextStyle::default();
    let whole = styled(&mut db, "AVAVAV", style);
    let spans = [
        Span { text: "AV", style },
        Span {
            text: "AV",
            style: TextStyle { color: 7, ..style },
        },
        Span { text: "AV", style },
    ];
    let mut p = Paragraph::new(&spans, ParagraphStyle::default());
    p.layout(&mut db, 500.0);
    // Even kerning between them.
    assert_eq!(glyphs(&p, 0), glyphs(&whole, 0));
    let runs: Vec<_> = p
        .runs(0)
        .map(|r| (r.span, r.color, r.glyphs().count()))
        .collect();
    assert_eq!(runs, [(0, 0, 2), (1, 7, 2), (2, 0, 2)]);
}

#[test]
fn tracking() {
    let mut db = FontDb::bundled();
    let style = TextStyle::default();
    let normal = styled(
        &mut db,
        "office",
        TextStyle {
            tracking: 0.001,
            ..style
        },
    );
    let wide = styled(
        &mut db,
        "office",
        TextStyle {
            tracking: 2.0,
            ..style
        },
    );
    assert!((wide.size().width - normal.size().width - 12.0).abs() < 0.02);
    // Arabic letters are connected, so they aren't pulled apart.
    let mut db = many();
    let normal = styled(&mut db, "السلام", style);
    let wide = styled(
        &mut db,
        "السلام",
        TextStyle {
            tracking: 2.0,
            ..style
        },
    );
    assert_eq!(normal.size(), wide.size());
}

/// As `word-spacing` in CSS: also where spaces don't break, in all scripts, and not at the end of a line.
#[test]
fn space_between_words() {
    let mut db = many();
    let style = TextStyle::default();
    let wide = TextStyle {
        words: 2.5,
        ..style
    };
    for (text, spaces) in [
        ("one", 0.0),
        ("one two\u{a0}three", 2.0),
        ("one\ttwo", 0.0),
        ("السلام عليكم", 1.0),
    ] {
        let [normal, wider] = [style, wide].map(|style| styled(&mut db, text, style).size().width);
        assert!((wider - normal - 2.5 * spaces).abs() < 0.02, "{text:?}");
    }
    let width = styled(&mut db, "one two", style).size().width;
    let mut two = Paragraph::plain("one two three", wide);
    two.layout(&mut db, width + 3.0);
    assert!((two.lines()[0].width() - width - 2.5).abs() < 0.02);
}

#[test]
#[cfg(feature = "shaping")]
fn connected_and_stacked_scripts() {
    let mut db = many();
    let p = styled(&mut db, "السلام", TextStyle::default());
    // Read from the right. Every letter has the form that fits its neighbors.
    let expected = [
        (57, 0.0, 0.0),
        (6, 7.744, 0.0),
        (54, 13.808, 0.0),
        (25, 17.328, 0.0),
        (55, 30.928, 0.0),
        (3, 35.088, 0.0),
    ];
    assert_glyphs(&p, &expected);
    assert!(p.lines()[0].is_rtl() && p.runs(0).all(|r| r.rtl));
    // The vowel sign moves before its letter, and two consonants become one.
    let p = styled(&mut db, "हिन्दी", TextStyle::default());
    let expected = [
        (57, 0.0, 0.0),
        (13, 4.144, 0.0),
        (19, 12.64, 0.0),
        (7, 17.584, 0.0),
        (3, 26.08, 0.0),
    ];
    assert_glyphs(&p, &expected);
}

#[test]
#[cfg(feature = "shaping")]
fn letters_stay_connected_across_styles() {
    let mut db = many();
    let style = TextStyle::default();
    let whole = styled(&mut db, "عليكم", style);
    let bold = TextStyle {
        size: 16.001,
        ..style
    };
    let mut p = Paragraph::new(
        &[
            Span {
                text: "عل", style
            },
            Span {
                text: "يكم",
                style: bold,
            },
        ],
        ParagraphStyle::default(),
    );
    p.layout(&mut db, 500.0);
    let ids = |p: &Paragraph| glyphs(p, 0).iter().map(|g| g.0).collect::<Vec<_>>();
    assert_eq!(ids(&p), ids(&whole));

    // Alef doesn't connect to what comes after it, even if the letter before it would.
    let whole = styled(&mut db, "باب", style);
    let spans = [("با", style), ("ب", bold)].map(|(text, style)| Span { text, style });
    let mut p = Paragraph::new(&spans, ParagraphStyle::default());
    p.layout(&mut db, 500.0);
    assert_eq!(ids(&p), ids(&whole));
}

#[test]
#[cfg(feature = "shaping")]
fn both_directions() {
    let mut db = many();
    let text = "Hi שלום 12, ok?";
    let mut p = plain(text);
    p.layout(&mut db, 500.0);
    let runs: Vec<_> = p.runs(0).map(|r| (r.rtl, r.glyphs().count())).collect();
    // "Hi ", and then, to be read from the right, the word, a space and the number. Then ", " and "ok?".
    assert_eq!(
        runs,
        [
            (false, 3),
            (false, 2),
            (true, 1),
            (true, 4),
            (false, 2),
            (false, 3)
        ]
    );

    // The same text in a paragraph read from the right.
    let mut p = with(text, |s| s.direction = mosaic_text::Direction::RightToLeft);
    let width = p.natural_width(&mut db);
    p.layout(&mut db, width);
    // The question mark comes last, which is on the left.
    let mark = db.font(db_font(&p)).glyph('?').unwrap();
    assert_eq!(glyphs(&p, 0)[0].0, mark);
    assert!(p.lines()[0].is_rtl());
    // Spaces at the end hang out on the left.
    let mut p = with("שלום  שלום", |s| s.rtl = true);
    p.layout(&mut db, 40.0);
    let line = p.lines()[0];
    assert!((line.x() - 6.67).abs() < 0.02 && (line.width() - 33.33).abs() < 0.02);
    assert!(p.runs(0).next().unwrap().x < line.x() - 5.0);
    assert_near(p.runs(0).map(|r| r.ink.1).sum(), line.width());
}

#[test]
#[cfg(feature = "shaping")]
fn emoji() {
    let mut db = many();
    let p = styled(&mut db, "👩\u{200D}👧👍🏽", TextStyle::default());
    // Two glyphs for six characters.
    assert_glyphs(&p, &[(4, 0.0, 0.0), (14, 19.922, 0.0)]);
    // A digit isn't an emoji, and a text style heart is taken from a text font if there is one.
    let p = styled(&mut db, "1❤\u{FE0F}", TextStyle::default());
    let fonts: Vec<_> = p.runs(0).map(|r| r.font).collect();
    assert_eq!(fonts.len(), 2);
    assert_ne!(fonts[0], fonts[1]);
}

#[test]
fn sizes_that_make_no_sense() {
    let mut db = FontDb::bundled();
    for bad in [f32::NAN, f32::INFINITY, -5.0, 1e30] {
        let style = TextStyle {
            size: bad,
            line: bad,
            tracking: bad,
            ..TextStyle::default()
        };
        let mut p = Paragraph::plain("bad text", style);
        for width in [bad, 0.0, 100.0] {
            let size = p.layout(&mut db, width);
            assert!(size.width.is_finite() && size.height.is_finite() && size.width >= 0.0);
        }
    }
    // What has no end is as large as sizes can be, not 0.
    let mut height = |line| {
        let style = TextStyle {
            line,
            ..TextStyle::default()
        };
        styled(&mut db, "a", style).size().height
    };
    assert_eq!(height(f32::INFINITY), height(1e30));
    assert_eq!((height(f32::NEG_INFINITY), height(f32::NAN)), (0.0, 0.0));
}

/// A line may end between words, after a hyphen and after a soft one. Everything else is a word that didn't fit.
#[test]
fn words_that_are_broken() {
    let mut db = FontDb::bundled();
    let mut broken = |text: &str, width: f32, style: ParagraphStyle| {
        let mut p = Paragraph::new(
            &[Span {
                text,
                style: TextStyle::default(),
            }],
            style,
        );
        p.layout(&mut db, width);
        let letters: Vec<char> = text.chars().collect();
        let part = |range: std::ops::Range<usize>| letters[range].iter().collect::<String>();
        let words = p.broken_words();
        words
            .map(|(word, at)| (part(word.start..at), part(at..word.end)))
            .collect::<Vec<_>>()
    };
    let usual = ParagraphStyle::default();
    assert_eq!(broken("one two well-made un\u{ad}clear", 60.0, usual), []);
    let found = broken("It costs €99,999.99\nor so", 60.0, usual);
    let [(first, rest)] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(format!("{first}{rest}"), "€99,999.99");
    assert!(broken("unbreakable", 30.0, usual).len() > 1);
    let short = ParagraphStyle {
        overflow: Overflow::Ellipsis,
        max_lines: 1,
        ..usual
    };
    assert_eq!(broken("unbreakable", 30.0, short), []);
}
