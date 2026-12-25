//! Brackets and dots of Chinese and Japanese text, which are half as wide next to each other and where a line ends.
//! Every character of the font is 20 px wide here, so a half is 10 px.

mod common;

use common::*;
use mosaic_text::{
    Align, Cursor, Direction, Family, FontDb, Overflow, Paragraph, ParagraphStyle, Span, TextStyle,
};

struct Page {
    db: FontDb,
    family: Family,
}

fn page(language: &str) -> Page {
    let mut db = FontDb::new();
    let family = db.register(cjk()).unwrap();
    db.set_locale(language);
    Page { db, family }
}

/// The same font without the feature that says how signs get narrower, so that their shapes have to say it.
fn without_feature() -> Page {
    let mut data = include_bytes!("fonts/cjk.otf").to_vec();
    let mut found = 0;
    for at in 0..data.len() - 4 {
        if &data[at..at + 4] == b"halt" {
            data[at..at + 4].copy_from_slice(b"none");
            found += 1;
        }
    }
    assert!(found > 0);
    let mut db = FontDb::new();
    let family = db.register(data).unwrap();
    db.set_locale("ja");
    Page { db, family }
}

impl Page {
    fn style(&self) -> TextStyle {
        TextStyle {
            family: self.family,
            size: 20.0,
            line: 20.0,
            ..TextStyle::default()
        }
    }

    fn lay_out(
        &mut self,
        text: &str,
        width: f32,
        change: impl FnOnce(&mut ParagraphStyle),
    ) -> Paragraph {
        let mut style = ParagraphStyle {
            text: self.style(),
            ..ParagraphStyle::default()
        };
        change(&mut style);
        let mut p = Paragraph::new(
            &[Span {
                text,
                style: style.text,
            }],
            style,
        );
        p.layout(&mut self.db, width);
        p
    }

    /// The lines at a width, with the place where each character starts and where the last one ends.
    fn places(&mut self, text: &str, width: f32) -> Vec<Vec<f32>> {
        let p = self.lay_out(text, width, |_| ());
        (0..p.lines().len()).map(|n| places(&p, n)).collect()
    }

    fn natural(&mut self, text: &str) -> f32 {
        self.lay_out(text, f32::INFINITY, |_| ())
            .natural_width(&mut self.db)
    }
}

/// Where the characters of a line start, and where the last one ends.
fn places(p: &Paragraph, line: usize) -> Vec<f32> {
    let range = p.lines()[line].range();
    let end = p.caret(Cursor::after(range.end)).x;
    let starts = range.map(|at| p.caret(Cursor::from(at)).x);
    starts
        .chain([end])
        .map(|x| (x * 10.0).round() / 10.0)
        .collect()
}

#[test]
fn next_to_each_other() {
    let widths = |page: &mut Page, all: &[(&str, f32)]| {
        for (text, width) in all {
            assert_near(page.natural(text), *width);
        }
    };
    let alone = [
        ("東「京」水", 100.0),
        ("東、京。水", 100.0),
        ("「東京」", 80.0),
        ("東・京！？", 100.0),
    ];
    let pairs = [
        ("東」「京", 70.0),
        ("東「『京", 70.0),
        ("東』」京", 70.0),
        ("東。」京", 70.0),
        ("東」。京", 70.0),
        ("東、「京", 70.0),
        ("東・「京", 70.0),
        ("東」・京", 70.0),
        ("東）（京", 70.0),
        // Each of them once, and the last one stays.
        ("東」』）京", 80.0),
        ("東」、「京", 80.0),
        ("東」\u{3000}「京", 80.0),
        // An exclamation mark isn't a dot, and a dot in the middle doesn't get narrower.
        ("東！」京", 80.0),
        ("東・・京", 80.0),
        ("東「・京", 80.0),
        ("東「」京", 80.0),
    ];
    for page in [&mut page("ja"), &mut without_feature()] {
        widths(page, &alone);
        widths(page, &pairs);
        // Brackets of other text count as neighbors, but stay as they are.
        let bracket = page.natural("東(京") - 40.0;
        assert!(bracket < 10.0);
        assert_near(page.natural("東(「京"), 50.0 + bracket);
        assert_near(page.natural("東」)京"), 50.0 + bracket);
        assert_near(page.natural("東)「京"), 60.0 + bracket);
        assert_near(page.natural("東」(京"), 60.0 + bracket);
    }
}

#[test]
fn the_empty_half_goes() {
    for page in [&mut page("ja"), &mut without_feature()] {
        // The bracket that opens has its ink on the right, so its glyph starts 10 px before its place.
        let p = page.lay_out("東」「京", f32::INFINITY, |_| ());
        let x: Vec<f32> = glyphs(&p, 0).iter().map(|g| g.1).collect();
        assert_eq!(x, [0.0, 20.0, 30.0, 50.0]);
        let p = page.lay_out("東。」京", f32::INFINITY, |_| ());
        let x: Vec<f32> = glyphs(&p, 0).iter().map(|g| g.1).collect();
        assert_eq!(x, [0.0, 20.0, 30.0, 50.0]);
    }
}

#[test]
fn where_a_line_ends() {
    for page in [&mut page("ja"), &mut without_feature()] {
        for sign in ["」", "。", "、", "）"] {
            let text = &format!("東京{sign}東京");
            // As wide as it is if there is room, half as wide if that makes it fit, and otherwise on the next line.
            assert_eq!(
                page.places(text, 60.0),
                [vec![0.0, 20.0, 40.0, 60.0], vec![0.0, 20.0, 40.0]]
            );
            assert_eq!(
                page.places(text, 59.0),
                [vec![0.0, 20.0, 40.0, 50.0], vec![0.0, 20.0, 40.0]]
            );
            assert_eq!(page.places(text, 50.0)[0], [0.0, 20.0, 40.0, 50.0]);
            assert_eq!(page.places(text, 49.0)[0], [0.0, 20.0]);
            // Also where the text ends, and before spaces.
            assert_eq!(page.places(&text[..9], 50.0), [[0.0, 20.0, 40.0, 50.0]]);
            let spaces = page.lay_out(&text.replacen(sign, &format!("{sign} "), 1), 50.0, |_| ());
            assert_eq!(spaces.lines()[0].range(), 0..4);
            assert_near(spaces.lines()[0].width(), 50.0);
        }
        // Next to each other, and then the line ends.
        assert_eq!(
            page.places("東京。」水", 60.0)[0],
            [0.0, 20.0, 40.0, 50.0, 60.0]
        );
        assert_eq!(
            page.places("東京。」水", 70.0)[0],
            [0.0, 20.0, 40.0, 50.0, 70.0]
        );
        // A dot in the middle, or a sign that opens, has nothing to give there.
        assert_eq!(page.places("東京・水", 50.0)[0], [0.0, 20.0]);
        assert_eq!(page.places("東京「水", 50.0)[0], [0.0, 20.0, 40.0]);
    }
}

#[test]
fn where_a_line_starts() {
    let page = &mut page("ja");
    // What was next to it is on another line now, so both are as wide as they are alone.
    assert_eq!(
        page.places("東京」「水国", 60.0),
        [vec![0.0, 20.0, 40.0, 60.0], vec![0.0, 20.0, 40.0, 60.0]]
    );
    assert_eq!(
        page.places("東京」「水国", 50.0),
        [
            vec![0.0, 20.0, 40.0, 50.0],
            vec![0.0, 20.0, 40.0],
            vec![0.0, 20.0]
        ]
    );
    // The space hangs, but it is still next to them.
    assert_eq!(
        page.places("東京」\u{3000}「水", 60.0),
        [vec![0.0, 20.0, 40.0, 50.0, 60.0], vec![0.0, 20.0, 40.0]]
    );
}

#[test]
fn widths_for_layout() {
    let page = &mut page("ja");
    let mut p = page.lay_out("東京」", 0.0, |_| ());
    // The box gets the room for the whole sign.
    assert_near(p.natural_width(&mut page.db), 60.0);
    assert_near(p.least_width(&mut page.db), 40.0);
    let mut p = page.lay_out("東」「京", 0.0, |_| ());
    assert_near(p.natural_width(&mut page.db), 70.0);
    assert_near(p.least_width(&mut page.db), 40.0);
}

#[test]
fn where_a_word_has_to_be_broken() {
    let page = &mut page("ja");
    let long = "「」」」」」";
    assert_eq!(
        page.places(long, 30.0),
        [
            vec![0.0, 20.0, 30.0],
            vec![0.0, 10.0, 20.0, 30.0],
            vec![0.0, 20.0]
        ]
    );
    // At least one, and half of it only if that is enough.
    assert_eq!(page.places("」", 10.0), [[0.0, 10.0]]);
    assert_near(page.lay_out("」", 9.0, |_| ()).lines()[0].width(), 20.0);
}

#[test]
fn dots_are_where_the_language_has_them() {
    for (language, dots, colons) in [
        ("ja", 70.0, 80.0),
        // On the left as well.
        ("zh-Hans", 70.0, 70.0),
        // In the middle.
        ("zh-Hant", 80.0, 80.0),
    ] {
        let page = &mut page(language);
        assert_near(page.natural("東。」京"), dots);
        assert_near(page.natural("東、。京"), dots);
        assert_near(page.natural("東：」京"), colons);
        // What is next to them doesn't care.
        assert_near(page.natural("東」。京"), 70.0);
        assert_near(page.natural("東。「京"), 70.0);
        let end = page.places("東京。水", 50.0);
        assert_eq!(end[0].len(), if dots == 70.0 { 4 } else { 2 }, "{language}");
    }
}

#[test]
fn quotation_marks() {
    let page = &mut page("ja");
    // They are those of Latin text in this font.
    let mark = page.natural("東“京") - 40.0;
    assert!(mark < 12.0);
    assert_near(page.natural("東“「京"), 50.0 + mark);
    assert_near(page.natural("東」”京"), 50.0 + mark);
    assert_near(page.natural("東”“京"), 40.0 + 2.0 * mark);
}

#[test]
fn spans_are_no_obstacle() {
    let page = &mut page("ja");
    let mut width = |a: (&str, f32), b: (&str, f32), wrap: f32| {
        let style = page.style();
        let sized = |size| TextStyle { size, ..style };
        let spans = [
            Span {
                text: a.0,
                style: sized(a.1),
            },
            Span {
                text: b.0,
                style: sized(b.1),
            },
        ];
        let mut p = Paragraph::new(
            &spans,
            ParagraphStyle {
                text: style,
                ..ParagraphStyle::default()
            },
        );
        p.layout(&mut page.db, wrap);
        let lines: Vec<f32> = p.lines().iter().map(|l| l.width()).collect();
        lines
    };
    let inf = f32::INFINITY;
    assert_eq!(width(("東」", 20.0), ("「京", 20.0), inf), [70.0]);
    assert_eq!(width(("東。", 20.0), ("」京", 20.0), inf), [70.0]);
    // The smaller of the two halves goes.
    assert_eq!(width(("東」", 40.0), ("「京", 20.0), inf), [110.0]);
    assert_eq!(width(("東」", 20.0), ("「京", 40.0), inf), [110.0]);
    assert_eq!(width(("東「", 20.0), ("「京", 40.0), inf), [100.0]);
    // At the edge of a line that is also the edge of a span.
    assert_eq!(width(("東」", 20.0), ("「京", 20.0), 40.0), [40.0, 40.0]);
    assert_eq!(
        width(("東」", 20.0), ("「京", 20.0), 39.0),
        [30.0, 20.0, 20.0]
    );
    assert_eq!(width(("東」", 20.0), ("「京", 20.0), 60.0), [40.0, 40.0]);
}

#[test]
fn with_everything_else() {
    let page = &mut page("ja");
    // Tracking comes on top, and nothing gets narrower than nothing.
    let mut tracked = |tracking| {
        page.lay_out("東」「京", f32::INFINITY, |s| {
            s.text.tracking = tracking
        })
        .size()
        .width
    };
    assert_near(tracked(3.0), 82.0);
    assert_near(tracked(-2.0), 62.0);
    assert_near(tracked(-15.0), 15.0);

    // With an ellipsis the sign isn't the last one on the line. Without one it is.
    let mut short = |text, width| {
        let p = page.lay_out(text, width, |s| {
            (s.overflow, s.max_lines) = (Overflow::Ellipsis, 1);
        });
        (p.is_truncated(), p.lines()[0].range().len(), p.size().width)
    };
    assert_eq!(short("東京」", 50.0), (false, 3, 50.0));
    assert_eq!(short("東京」東京", 80.0), (true, 3, 80.0));
    assert_eq!(short("東京」東京", 79.0), (true, 2, 60.0));
    // Lines that aren't broken don't have to fit.
    let p = page.lay_out("東京」", 50.0, |s| s.overflow = Overflow::Clip);
    assert_eq!(places(&p, 0), [0.0, 20.0, 40.0, 60.0]);

    // What is left is divided after that.
    let p = page.lay_out("東」「京水国", 83.0, |s| s.align = Align::Justify);
    assert_eq!(p.lines()[0].range(), 0..4);
    assert_near(p.lines()[0].width(), 83.0);

    // In text from the right the glyphs are in a mirror, and the empty half is on the other side.
    let p = page.lay_out("」「", f32::INFINITY, |s| {
        s.direction = Direction::RightToLeft
    });
    assert_near(p.size().width, 30.0);
}

#[test]
fn carets_and_changes() {
    let page = &mut page("ja");
    let mut p = page.lay_out("東」京", 100.0, |s| s.editable = true);
    assert_eq!(places(&p, 0), [0.0, 20.0, 40.0, 60.0]);
    let style = *p.style();
    p.update(
        &[Span {
            text: "東」「京",
            style: style.text,
        }],
        style,
    );
    p.layout(&mut page.db, 100.0);
    assert_eq!(places(&p, 0), [0.0, 20.0, 40.0, 50.0, 70.0]);
    assert_eq!(p.hit(44.0, 5.0).index, 2);
    // With more room the last sign is whole again.
    let mut last = page.lay_out("東京」", 50.0, |_| ());
    assert_near(last.size().width, 50.0);
    assert_near(last.layout(&mut page.db, 60.0).width, 60.0);
    assert_near(last.layout(&mut page.db, 59.0).width, 50.0);
    let selected = p.selection(2..3);
    assert_eq!((selected[0].x, selected[0].width), (40.0, 10.0));
}

#[test]
fn a_terminal_has_whole_cells() {
    let mut db = FontDb::cells(mosaic_text::Cells {
        width: 10.0,
        height: 20.0,
        joins: true,
    });
    let mut p = Paragraph::plain("東」「京", TextStyle::default());
    let four = Paragraph::plain("東東京京", TextStyle::default()).natural_width(&mut db);
    assert_eq!(p.natural_width(&mut db), four);
}
