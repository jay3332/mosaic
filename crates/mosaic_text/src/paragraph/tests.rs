//! Properties that hold for any text, checked with random ones.

use super::{
    block::{Clusters, Kind},
    edit::Cell,
    *,
};
use crate::{
    font::{Family, FontData},
    style::Align,
    testing::Random,
    unicode::{Break, LineBreaker, Props},
};

macro_rules! test_font {
    ($file:literal) => {
        FontData::from_static(include_bytes!(concat!("../../tests/fonts/", $file)))
    };
}

/// The bundled fonts, and small ones for other scripts.
pub(crate) fn many_fonts() -> FontDb {
    let mut db = FontDb::bundled();
    for data in [
        test_font!("arabic.ttf"),
        test_font!("hebrew.ttf"),
        test_font!("devanagari.ttf"),
        test_font!("emoji-colr.ttf"),
        test_font!("ligatures.ttf"),
        test_font!("cjk.otf"),
    ] {
        db.register(data).unwrap();
    }
    db
}

/// Pieces that cause trouble next to each other.
const PIECES: &[&str] = &[
    "a",
    "fi",
    "ffi",
    "of\u{AD}fi",
    "ff\u{200B}i",
    "To",
    "AV",
    "-",
    "word",
    "unbreakable",
    " ",
    " ",
    " ",
    "  ",
    "\u{A0}",
    "\t",
    "\n",
    "\r\n",
    "\u{2028}",
    "\u{301}",
    "e\u{301}",
    "\u{308}\u{301}\u{327}",
    "\u{AD}",
    "\u{200B}",
    "\u{200D}",
    "\u{200C}",
    "\u{2060}",
    "\u{FEFF}",
    "\u{FE0F}",
    "\u{FE0E}",
    "😀",
    "👩‍👧",
    "👍🏽",
    "❤\u{FE0F}",
    "🇩🇪",
    "🇩",
    "1\u{FE0F}\u{20E3}",
    "\u{1F3FD}",
    "->",
    "!=",
    "x1x2",
    "שלום",
    "עולם",
    "שּׁ",
    "السلام",
    "عليكم",
    "لا",
    "مَرْحَبًا",
    "١٢٣",
    "हिन्दी",
    "क्षि",
    "र्",
    "ि",
    "漢字",
    "かな",
    "カ\u{3099}",
    "한국",
    "\u{1100}\u{1161}",
    "\u{202B}",
    "\u{202C}",
    "\u{202E}",
    "\u{2066}",
    "\u{2067}",
    "\u{2069}",
    "\u{200E}",
    "\u{200F}",
    "(",
    ")",
    "[",
    "]",
    ",",
    ".",
    "3.14",
    "$5",
    "\0",
    "\u{7}",
    "\u{1B}",
    "\u{85}",
    "\u{E000}",
    "\u{10FFFF}",
    "\u{FFFD}",
    "\u{FFFC}",
    "\u{3000}",
    "東",
    "「",
    "」",
    "」「",
    "、",
    "。",
    "（",
    "）",
    "・",
    "：",
    "“",
    "”",
    "\u{2003}",
    "\u{0378}",
];

fn random_text(random: &mut Random) -> String {
    let mut text = String::new();
    for _ in 0..random.below(14) {
        if random.below(12) == 0 {
            // Any character at all.
            text.extend(char::from_u32(random.next() % 0x11_0000));
        } else {
            text.push_str(random.pick(PIECES));
        }
    }
    text
}

fn random_style(random: &mut Random, ligatures: Family) -> TextStyle {
    TextStyle {
        family: random.pick(&[Family::SYSTEM, Family::SYSTEM, Family::MONO, ligatures]),
        size: random.pick(&[16.0, 16.0, 13.0, 24.5, 0.0]),
        line: random.pick(&[24.0, 20.0, 40.0, 10.0]),
        weight: random.pick(&[400, 400, 700, 950]),
        italic: random.below(5) == 0,
        tracking: random.pick(&[0.0, 0.0, 0.0, 1.5, -0.5]),
        words: random.pick(&[0.0, 0.0, 0.0, 2.5]),
        tabular: random.below(5) == 0,
        ligatures: random.below(5) != 0,
        kept: random.below(8) == 0,
        raise: random.pick(&[0.0, 0.0, 0.0, 6.0, -4.0]),
        color: random.below(3) as u16,
    }
}

fn random_spans<'a>(random: &mut Random, text: &'a str, ligatures: Family) -> Vec<Span<'a>> {
    let mut out = Vec::new();
    let mut rest = text;
    while random.below(3) == 0 {
        // Also in the middle of clusters.
        let at = (0..=rest.len())
            .filter(|i| rest.is_char_boundary(*i))
            .nth(random.below(8))
            .unwrap_or(0);
        let (now, later) = rest.split_at(at);
        out.push(Span {
            text: now,
            style: random_style(random, ligatures),
        });
        rest = later;
    }
    out.push(Span {
        text: rest,
        style: random_style(random, ligatures),
    });
    out
}

/// Characters where a line may start.
fn allowed_breaks(chars: &[char]) -> Vec<bool> {
    let mut out = vec![false; chars.len() + 1];
    let mut start = 0;
    for hard in chars.split_inclusive(|c| Char::new(*c).is_newline()) {
        LineBreaker::new().run(hard.iter().map(|c| Props::of(*c)), |at, b| {
            out[start + at] = b == Break::Allowed;
        });
        start += hard.len();
        out[start] = true;
    }
    out
}

struct Check<'a> {
    p: &'a Paragraph,
    chars: Vec<char>,
    width: f32,
}

impl Check<'_> {
    /// Everything that has to hold for a layout.
    fn all(&self) {
        let p = self.p;
        assert_eq!(p.len(), self.chars.len());
        assert!(!p.lines().is_empty());
        let mut at = 0;
        let mut top = 0.0;
        let mut widest = 0f32;
        for (n, line) in p.lines().iter().enumerate() {
            let range = line.range();
            // Lines follow each other, with nothing but line breaks in between. If lines aren't broken, each can be cut.
            assert!(range.start >= at);
            let is_break = |c: &char| Char::new(*c).is_newline();
            if wraps(p.style()) || !p.is_truncated() {
                assert!(self.chars[at..range.start].iter().all(is_break));
            }
            assert!(
                range.end >= range.start
                    && (range.end > range.start || line.is_hard() || p.is_truncated())
            );
            at = range.end;
            assert_eq!(line.top(), top);
            top += line.height();
            assert!(line.height() >= p.style().text.line - 0.001);
            assert!(line.width().is_finite() && line.width() >= -0.001);
            let single = p.next(range.start) >= (line.first + line.ink) as usize;
            // What is kept together can be too wide.
            let kept = p.looks.iter().any(|l| l.text.kept);
            let is_cut = match p.style().overflow {
                Overflow::Ellipsis => !wraps(p.style()) || !kept,
                Overflow::Wrap => wraps(p.style()) && !kept,
                Overflow::Clip => false,
            };
            if is_cut && !single {
                assert!(
                    line.width() <= self.width + TOLERANCE + 0.001,
                    "{} > {}",
                    line.width(),
                    self.width
                );
            }
            if line.stretch == 0.0 {
                widest = widest.max(line.width());
            }
            self.line(n, line);
        }
        if !p.is_truncated() {
            assert!(self.chars[at..].iter().all(|c| Char::new(*c).is_newline()));
        }
        assert!((p.size().height - top).abs() < 0.01);
        assert!(p.size().width >= widest - 0.001);
    }

    fn line(&self, n: usize, line: &Line) {
        let p = self.p;
        // Runs stand next to each other and have the width of the line, with what hangs over.
        let mut x = None;
        let mut ink = 0.0;
        for run in p.runs(n) {
            if let Some(x) = x {
                assert!(near(run.x, x), "{} {x}", run.x);
            }
            assert!(run.span == 0 || run.span < p.spans.len());
            for glyph in run.glyphs() {
                assert!(glyph.x.is_finite() && glyph.y.is_finite());
            }
            ink += run.ink.1;
            x = Some(run.x + run.width);
        }
        // Spaces at the end only count for the width where there is a line break.
        if line.is_hard() && line.ink < line.end {
            assert!(ink <= line.width() + 0.02, "{ink} {}", line.width());
        } else {
            assert!(near(ink, line.width()), "{ink} {}", line.width());
        }

        // Every character is there exactly once, and reading a fragment goes in one direction.
        let mut cells: Vec<Cell> = Vec::new();
        for f in &p.fragments[line.fragments.0 as usize..line.fragments.1 as usize] {
            let first = cells.len();
            p.cells(line, f, |c| cells.push(c));
            assert!(
                f.kind == Kind::Mark || cells.len() > first,
                "nothing in {f:?} of {line:?}"
            );
            for pair in cells[first..].windows(2) {
                let (a, b) = (pair[0], pair[1]);
                assert_eq!(a.end, b.start);
                assert_eq!(a.trail, b.lead);
            }
            for c in &cells[first..] {
                let forward = if f.rtl {
                    c.lead - c.trail
                } else {
                    c.trail - c.lead
                };
                assert!(forward >= -0.001);
            }
            if f.kind != Kind::Mark {
                assert_eq!(cells[first].start, f.start);
                assert_eq!(cells.last().unwrap().end, f.end);
            }
        }
        cells.sort_by_key(|c| c.start);
        let mut at = line.start;
        for c in &cells {
            assert_eq!(c.start, at);
            assert!(c.end > c.start);
            at = c.end;
        }
        assert_eq!(at, line.end);
    }

    /// Carets and selections.
    fn editing(&self) {
        let p = self.p;
        let mut at = 0;
        let mut count = 0;
        let shown = p.lines().last().unwrap().range().end;
        while at < p.len() {
            let next = p.next(at);
            assert!(next > at && next <= p.len());
            assert_eq!(p.previous(next), at);
            at = next;
            count += 1;
            assert!(count <= self.chars.len());
        }
        assert_eq!(p.next(p.len()), p.len());
        for index in 0..=p.len() {
            assert!(p.previous(index) < index.max(1));
            assert!(p.next_word_end(index) > index || p.next_word_end(index) == p.len());
            assert!(p.next_word_start(index) > index || index == p.len());
            assert!(p.previous_word_start(index) < index.max(1));
            for cursor in [Cursor::new(index), Cursor::after(index)] {
                let caret = p.caret(cursor);
                assert!(caret.x.is_finite() && caret.height > 0.0);
                let word = p.word_at(cursor);
                assert!(word.start <= word.end && word.end <= p.len());
                assert!((word.start..=word.end).contains(&index), "{word:?} {index}");
                let _ = (
                    p.left(cursor),
                    p.right(cursor),
                    p.vertical(cursor, 1, 10.0),
                    p.vertical(cursor, -1, 10.0),
                );
                assert_eq!(p.line_of(p.line_start(cursor)), p.line_of(cursor));
                assert_eq!(p.line_of(p.line_end(cursor)), p.line_of(cursor));
            }
        }
        // Clicking on a character puts the caret next to it.
        for line in p.lines() {
            p.visit_line(line, |c| {
                let (left, right) = (c.lead.min(c.trail), c.lead.max(c.trail));
                if right - left < 0.01 {
                    return;
                }
                let hit = p.hit((left + right) / 2.0 + 0.001, line.top() + 1.0);
                let (start, end) = (
                    (line.first + c.start) as usize,
                    (line.first + c.end) as usize,
                );
                assert!(
                    hit.index == start || hit.index == end,
                    "{hit:?} {start} {end}"
                );
            });
        }
        // What is selected is as wide as the lines.
        let all = p.selection(0..p.len());
        for r in &all {
            assert!(r.width > 0.0 && r.x.is_finite());
        }
        assert!(p.selection(shown..shown).is_empty() && p.selection(0..0).is_empty());
    }

    /// Left and Right visit every place once, from one end of the text to the other.
    fn moving(&self) {
        let p = self.p;
        let lines = p.lines();
        let mut written = lines.iter().filter(|l| l.start < l.end).map(|l| l.rtl);
        let empty = p.direction_at(0) == Direction::RightToLeft;
        let rtl = written.next().unwrap_or(empty);
        // Between hard lines with different directions the caret goes back to where it came from, and what isn't shown
        // has no place.
        if written.any(|other| other != rtl) || p.is_truncated() {
            return;
        }

        // The places from the start of the text to its end, each with its line.
        let mut places: Vec<(usize, f32)> = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            let mut on = Vec::new();
            p.visit_line(line, |c| on.extend([c.lead, c.trail]));
            if on.is_empty() {
                on.push(p.caret_x(line, Cursor::new(line.range().start)));
            }
            on.sort_by(f32::total_cmp);
            if rtl {
                on.reverse();
            }
            on.dedup_by(|a, b| (*a - *b).abs() < 0.001);
            places.extend(on.into_iter().map(|x| (n, x)));
        }

        for back in [false, true] {
            let right = back == rtl;
            let first = if back { places.len() - 1 } else { 0 };
            let (n, x) = places[first];
            // Far enough outside, but not so far that numbers get rough.
            let outside = if right { x - 100.0 } else { x + 100.0 };
            let mut at = p.hit(outside, lines[n].top());
            let mut visited: Vec<(usize, f32)> = Vec::new();
            loop {
                let n = p.line_of(at);
                let x = p.caret_x(&lines[n], at);
                let goes_on = visited.last().is_none_or(|&(m, before)| {
                    if m == n {
                        if right {
                            x > before + 0.001
                        } else {
                            x < before - 0.001
                        }
                    } else {
                        (m < n) != back
                    }
                });
                if !goes_on {
                    break;
                }
                visited.push((n, x));
                at = if right { p.right(at) } else { p.left(at) };
            }
            if back {
                visited.reverse();
            }

            let mut visited = visited.into_iter().peekable();
            for (i, &(n, x)) in places.iter().enumerate() {
                let same = |v: &(usize, f32)| v.0 == n && near(v.1, x);
                let found = visited.next_if(same).is_some();
                // The end of a wrapped line can be the start of the next one.
                let joined = !lines[n].hard
                    && places.get(i + 1).is_some_and(|next| next.0 > n)
                    && self.last_to(&lines[n], !rtl) == self.last_to(&lines[n + 1], rtl);
                assert_eq!(found, !joined, "back: {back}, {i} of {places:?}");
            }
            assert_eq!(visited.next(), None);
        }
    }

    /// The position at the right or left end of a line.
    fn last_to(&self, line: &Line, right: bool) -> usize {
        let mut cells = Vec::new();
        self.p.visit_line(line, |c| cells.push(c));
        let far = |x: f32| if right { x } else { -x };
        let side = |c: &Cell| far(c.lead).max(far(c.trail));
        let last = cells.iter().map(side).fold(f32::NEG_INFINITY, f32::max);
        let outer = cells.iter().find(|c| side(c) > last - 0.001);
        outer.map_or(line.range().start, |c| {
            let ends = far(c.trail) > far(c.lead);
            (line.first + if ends { c.end } else { c.start }) as usize
        })
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.02
}

/// Describes the case when an assertion fails.
struct Report(String);

impl Drop for Report {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("{}", self.0);
        }
    }
}

/// `$MOSAIC_ROUNDS` tries more, and `$MOSAIC_SEED` starts at a case that failed.
fn number(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(default)
}

fn rounds() -> usize {
    number("MOSAIC_ROUNDS", 1500)
}

#[test]
fn any_text_keeps_the_rules() {
    let mut db = many_fonts();
    let ligatures = db.family("Amiri");
    assert!(db.exists(ligatures));
    let first = number("MOSAIC_SEED", 0) as u64;
    for seed in first..first + rounds() as u64 {
        let mut random = Random::new(seed);
        let text = random_text(&mut random);
        let spans = random_spans(&mut random, &text, ligatures);
        let style = ParagraphStyle {
            text: random_style(&mut random, ligatures),
            align: random.pick(&[Align::Start, Align::Center, Align::End, Align::Justify]),
            overflow: random.pick(&[
                Overflow::Wrap,
                Overflow::Wrap,
                Overflow::Ellipsis,
                Overflow::Clip,
            ]),
            max_lines: random.pick(&[0, 0, 1, 2]),
            direction: random.pick(&[
                Direction::Auto,
                Direction::LeftToRight,
                Direction::RightToLeft,
            ]),
            wrap: random.pick(&[Wrap::Auto, Wrap::Auto, Wrap::Auto, Wrap::Balance, Wrap::Off]),
            rtl: random.below(4) == 0,
            editable: random.below(2) == 0,
        };
        let _report = Report(format!("seed {seed}: {text:?}\n{spans:?}\n{style:?}"));
        let chars: Vec<char> = text.chars().collect();
        let mut p = Paragraph::new(&spans, style);
        let (natural, least) = (p.natural_width(&mut db), p.least_width(&mut db));
        assert!(least <= natural, "{least} {natural}");

        let mut widths = vec![natural, least, f32::INFINITY, 0.0];
        widths.extend((0..3).map(|_| random.below(300) as f32 + 0.5));
        for width in widths {
            let size = p.layout(&mut db, width);
            let check = Check {
                p: &p,
                chars: chars.clone(),
                width,
            };
            check.all();
            check.moving();
            if width == natural || width == f32::INFINITY {
                // Nothing is broken when there is as much room as the text wants.
                assert!(p.lines().iter().all(|l| l.is_hard()) || p.is_truncated());
                assert!(
                    near(size.width, natural) || p.is_truncated(),
                    "{} {natural}",
                    size.width
                );
                assert!(!p.is_truncated() || p.blocks.len() > style.max_lines as usize);
            }
            if width == least && style.overflow == Overflow::Wrap && !p.is_truncated() {
                // Words stay whole when there is room for the longest.
                let allowed = allowed_breaks(&chars);
                assert!(
                    p.lines()
                        .iter()
                        .all(|l| l.is_hard() || allowed[l.range().end])
                );
                // Only the first can have nothing but spaces.
                let blank = |l: &Line| l.ink == l.start && l.start > 0;
                assert!(!p.lines().iter().any(blank));
            }
        }
        Check {
            p: &p,
            chars,
            width: 0.0,
        }
        .editing();

        // Laying out in between doesn't leave anything behind.
        let again = Paragraph::new(&spans, style).layout(&mut db, 120.0);
        assert_eq!(p.layout(&mut db, 120.0), again);
        p.natural_width(&mut db);
        assert_eq!(p.layout(&mut db, 120.0), again);
    }
}

/// Most text goes a short way from characters to glyphs and lines, and its words are only shaped once. Everything has
/// to be exactly the same as when each run is shaped at once.
#[test]
#[cfg(feature = "shaping")]
fn shaped_in_parts_or_at_once() {
    const WORDS: &[&str] = &[
        "Changed",
        "the",
        "settings",
        "To",
        "AVA",
        "fi",
        "office",
        "1,234.50",
        "12:30",
        "4x4",
        "->",
        "a",
        "(new)",
        "well-known",
        "Ta.",
        "f",
        "...",
        "السلام",
        "क्षि",
        "e\u{301}",
        "\n",
        "\t",
    ];
    let mut db = many_fonts();
    let mut at_once = many_fonts();
    at_once.shaper.at_once = true;
    let ligatures = db.family("Amiri");
    let first = number("MOSAIC_SEED", 0) as u64;
    for seed in first..first + rounds() as u64 {
        let mut random = Random::new(seed);
        if seed % 200 == 0 {
            db.set_word_cache(random.pick(&[0, 2000, 10_000, 256 << 10]));
        }
        let mut text = random_text(&mut random);
        if random.below(3) > 0 {
            text.clear();
            for _ in 0..random.below(8) {
                text.push_str(random.pick(WORDS));
                text.push_str(random.pick(&[" ", " ", " ", " ", "  ", ""]));
            }
        }
        let spans = random_spans(&mut random, &text, ligatures);
        let style = ParagraphStyle {
            overflow: random.pick(&[Overflow::Wrap, Overflow::Wrap, Overflow::Ellipsis]),
            align: random.pick(&[Align::Start, Align::Center, Align::Justify]),
            max_lines: random.pick(&[0, 1, 2]),
            ..ParagraphStyle::default()
        };
        let _report = Report(format!("seed {seed}: {spans:?}\n{style:?}"));
        let (mut p, mut q) = (Paragraph::new(&spans, style), Paragraph::new(&spans, style));
        let natural = p.natural_width(&mut db);
        assert_eq!(natural, q.natural_width(&mut at_once));
        assert_eq!(p.least_width(&mut db), q.least_width(&mut at_once));
        for width in [natural, natural * 0.6, random.below(200) as f32] {
            assert_eq!(p.layout(&mut db, width), q.layout(&mut at_once, width));
            assert_eq!(p.lines(), q.lines());
            for n in 0..p.lines().len() {
                let runs = |p: &Paragraph| -> Vec<_> {
                    p.runs(n)
                        .map(|r| (r.font, r.span, r.x, r.width, r.glyphs().collect::<Vec<_>>()))
                        .collect()
                };
                assert_eq!(runs(&p), runs(&q));
            }
        }
    }
}

#[test]
fn updating_is_the_same_as_starting_over() {
    let mut db = many_fonts();
    let mut random = Random::new(5);
    let style = TextStyle::default();
    let ps = ParagraphStyle {
        editable: true,
        ..ParagraphStyle::default()
    };
    let mut text: Vec<char> = "first line\nsecond line here\n\nlast".chars().collect();
    let mut p = Paragraph::new(&[], ps);
    for _ in 0..rounds() / 3 {
        let at = random.below(text.len() + 1);
        let removed = random.below(6).min(text.len() - at);
        let piece = random.pick(PIECES);
        text.splice(at..at + removed, piece.chars());
        if text.len() > 200 {
            text.drain(20..120);
        }
        let now: String = text.iter().collect();
        let _report = Report(format!("{now:?}"));
        let bold = random.below(now.len() + 1);
        let bold = (0..=bold).rev().find(|i| now.is_char_boundary(*i)).unwrap();
        let spans = [
            Span {
                text: &now[..bold],
                style,
            },
            Span {
                text: &now[bold..],
                style: TextStyle {
                    weight: 600,
                    ..style
                },
            },
        ];
        p.update(&spans, ps);
        let mut fresh = Paragraph::new(&spans, ps);
        assert_eq!(p.layout(&mut db, 150.0), fresh.layout(&mut db, 150.0));
        assert_eq!(p.lines(), fresh.lines());
        assert_eq!(p.least_width(&mut db), fresh.least_width(&mut db));
        Check {
            p: &p,
            chars: text.clone(),
            width: 150.0,
        }
        .all();
        for n in 0..p.lines().len() {
            let glyphs = |p: &Paragraph| -> Vec<_> {
                p.runs(n)
                    .flat_map(|r| r.glyphs().map(move |g| (r.font, r.span, g)))
                    .collect()
            };
            assert_eq!(glyphs(&p), glyphs(&fresh));
        }
    }
}

#[test]
fn updating_keeps_other_lines() {
    let mut db = many_fonts();
    let style = TextStyle::default();
    let mut p = Paragraph::plain("one\ntwo\nthree\nfour", style);
    p.layout(&mut db, 100.0);
    p.update(
        &[Span {
            text: "one\ntwo and a half\nthree\nfour",
            style,
        }],
        ParagraphStyle::default(),
    );
    let kept: Vec<bool> = p.blocks.iter().map(|b| b.shaped.is_some()).collect();
    assert_eq!(kept, [true, false, true, true]);
    // A new style leaves them alone, too. A new font doesn't.
    p.layout(&mut db, 100.0);
    let bold = TextStyle {
        weight: 700,
        ..style
    };
    let spans = [
        Span {
            text: "one\ntwo and a half\nthree\n",
            style,
        },
        Span {
            text: "four",
            style: bold,
        },
    ];
    p.update(&spans, ParagraphStyle::default());
    let kept: Vec<bool> = p.blocks.iter().map(|b| b.shaped.is_some()).collect();
    assert_eq!(kept, [true, true, true, false]);
    p.layout(&mut db, 100.0);
    db.register(test_font!("emoji-cbdt.ttf")).unwrap();
    p.prepare(&mut db);
    assert!(p.blocks.iter().all(|b| b.shaped.is_none()));
}

#[test]
fn clusters_in_reading_order() {
    let mut glyphs = vec![
        Glyph::new(1, 0, 1.0),
        Glyph::new(2, 0, 2.0),
        Glyph::new(3, 3, 4.0),
    ];
    let read = |glyphs: &[Glyph], rtl| -> Vec<(u32, u32, f32)> {
        Clusters {
            glyphs,
            rtl,
            simple: false,
            end: 5,
        }
        .map(|c| (c.start, c.end, c.advance))
        .collect()
    };
    let expected = [(0, 3, 3.0), (3, 5, 4.0)];
    assert_eq!(read(&glyphs, false), expected);
    glyphs.reverse();
    assert_eq!(read(&glyphs, true), expected);
}
