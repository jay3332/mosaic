//! [`Ruler`] says the same as the texts of the scene that it belongs to.

use std::rc::Rc;

use mosaic_abi::{Align, NodeKind, PropId};
use mosaic_layout::Cell;
use mosaic_text::{Cells, FontDb, Paragraph, ParagraphStyle, Span};

use super::{World, fonts, row, text, view};
use crate::look::text_style;
use crate::test_util::Random;
use crate::{Font, Room, TextSize, Value};

/// More than any of the texts takes in one line.
const WIDE: f32 = 4000.0;

const PIECES: [&str; 18] = [
    "a",
    "Rounded",
    "words",
    " ",
    " ",
    " ",
    "\n",
    "–",
    "fi",
    "WAVE",
    "1234.5",
    "unbelievable",
    "字型",
    "שלום",
    "🦀",
    "e\u{301}",
    "\t",
    "well-known",
];

fn any_text(random: &mut Random) -> String {
    let pieces = random.below(14);
    let any = (0..pieces).map(|_| PIECES[random.below(PIECES.len() as u32) as usize]);
    any.collect()
}

fn any_font(random: &mut Random) -> Font {
    let families = ["system", "system_mono", "system_rounded", "Inter"];
    let size = [9.5, 13.0, 16.0, 30.0][random.below(4) as usize];
    Font {
        family: families[random.below(4) as usize].into(),
        size,
        line: (size * [1.0_f32, 1.4, 1.5][random.below(3) as usize]).round(),
        weight: [400, 600, 700][random.below(3) as usize],
        tracking: [0.0, 0.0, -0.4, 1.5][random.below(4) as usize],
        words: [0.0, 0.0, 2.5][random.below(3) as usize],
        italic: random.below(4) == 0,
        tabular: random.below(4) == 0,
        ligatures: random.below(4) != 0,
    }
}

/// How large a text is in a row of this width, where it can get as narrow as it must.
fn shown(world: &mut World, words: &str, font: &Font, room: Room) -> (f32, f32) {
    let label = text(words)
        .f(PropId::MinWidth, 0.0)
        .p(PropId::Font, Value::Font(Rc::new(font.clone())))
        .p(PropId::MaxLines, Value::I32(room.max_lines as i32));
    let mut around = row().p(PropId::Align, Value::Enum(Align::Start as u8));
    if let Some(width) = room.width {
        around = around.f(PropId::Width, width);
    }
    let around = world.add(around.with([label]));
    world.frame();
    let [_, _, width, height] = world.at(world.child(around, 0));
    world.scene.remove(around);
    (width, height)
}

/// The width of the longest word.
fn longest_word(world: &mut World, words: &str, font: &Font) -> f32 {
    let fonts = &mut *world.scene.fonts();
    let style = text_style(font, fonts);
    let look = ParagraphStyle {
        text: style,
        ..ParagraphStyle::default()
    };
    let mut paragraph = Paragraph::default();
    paragraph.update(&[Span { text: words, style }], look);
    paragraph.least_width(fonts)
}

fn compare(mut world: World, random: &mut Random, cell: Option<Cell>) {
    const COUNT: usize = 1500;
    let mut ruler = world.scene.ruler();
    let mut seen = [0; 4];
    for _ in 0..COUNT {
        let (words, font) = (any_text(random), any_font(random));
        let room = Room {
            width: (random.below(4) > 0).then(|| (random.below(400) as f32).mul_add(0.75, 8.0)),
            max_lines: [0, 0, 1, 2, 3][random.below(5) as usize],
        };
        let line = cell.map_or(font.line, |cell| cell.height);
        let most = (room.width).map(|most| cell.map_or(most, |cell| cell.whole_width(most)));
        let size = ruler.measure(&words, &font, room);
        let about = format!("{words:?} with {font:?} in {room:?}: {size:?}");
        let (width, height) = shown(&mut world, &words, &font, room);
        assert_eq!(size.height, height, "{about}");
        assert_eq!(size.height, size.lines as f32 * line, "{about}");
        // A node takes the whole width once its text needs more than one line because of it.
        if most.is_none_or(|most| width < most) {
            assert_eq!(size.width, width, "{about}");
        }
        assert!(
            size.lines > 0 && (room.max_lines == 0 || size.lines <= room.max_lines),
            "{about}"
        );
        assert_eq!(ruler.measure(&words, &font, room), size, "{about}");
        // What is as wide as this has the same lines, unless a word had to be broken.
        if most.is_some_and(|most| longest_word(&mut world, &words, &font) <= most) {
            seen[0] += 1;
            let tight = Room {
                width: Some(size.width),
                ..room
            };
            assert_eq!(ruler.measure(&words, &font, tight), size, "{about}");
        }
        seen[size.lines.min(3) as usize] += 1;
    }
    assert!(seen.iter().all(|times| *times > COUNT / 50), "{seen:?}");
}

#[test]
fn as_large_as_a_text() {
    compare(World::new(WIDE, 800.0), &mut Random::new(1), None);
}

#[test]
fn as_large_as_a_text_in_a_terminal() {
    let cells = Cells {
        width: 8.0,
        height: 16.0,
        joins: true,
    };
    let world = World::with(FontDb::cells(cells), WIDE, 800.0);
    compare(world, &mut Random::new(2), Some(Cell::TERMINAL));
}

/// A program can ask while it draws, and gets the same as from the canvas.
#[test]
fn as_wide_as_on_a_canvas() {
    let mut world = World::new(300.0, 200.0);
    let mut ruler = world.scene.ruler();
    let count = Rc::new(std::cell::Cell::new(0));
    let counted = count.clone();
    world.host.draw = Some(Box::new(move |_, canvas, _| {
        let mut random = Random::new(3);
        for _ in 0..300 {
            let (words, font) = (any_text(&mut random), any_font(&mut random));
            // A canvas has lines of text, not paragraphs.
            let words = words.replace('\n', " ");
            let size = ruler.measure(&words, &font, Room::default());
            assert_eq!(
                size.width,
                canvas.measure(&words, &font),
                "{words:?} with {font:?}"
            );
            assert_eq!(size.lines, 1);
            counted.set(counted.get() + 1);
        }
    }));
    world.add(view(NodeKind::Canvas).size(100.0, 50.0));
    world.check();
    assert!(count.get() >= 300);
}

#[test]
fn other_fonts_give_other_sizes() {
    let mut world = World::with(FontDb::new(), 100.0, 100.0);
    let mut ruler = world.scene.ruler();
    let (font, room) = (Font::default(), Room::default());
    let before = (ruler.generation(), ruler.measure("words", &font, room));
    assert_eq!(ruler.measure("words", &font, room), before.1);
    world.scene.fonts().add_bundled();
    world.scene.fonts_changed();
    assert_ne!(ruler.generation(), before.0);
    let after = ruler.measure("words", &font, room);
    assert_ne!(after, before.1);
    assert_eq!(
        after,
        World::with(fonts(), 1.0, 1.0)
            .scene
            .ruler()
            .measure("words", &font, room)
    );
}

/// It forgets answers, not what is right.
#[test]
fn more_texts_than_it_keeps() {
    let world = World::new(1.0, 1.0);
    let mut ruler = world.scene.ruler();
    let font = Font::default();
    let measure = |ruler: &mut crate::Ruler, n: u32| {
        let room = Room {
            width: Some(60.0),
            max_lines: 0,
        };
        ruler.measure(&format!("The {n} of {}", n * 7), &font, room)
    };
    let first: Vec<TextSize> = (0..12_000).map(|n| measure(&mut ruler, n)).collect();
    for n in (0..12_000).step_by(7) {
        assert_eq!(measure(&mut ruler, n), first[n as usize]);
    }
    let long = "word ".repeat(200_000);
    let size = ruler.measure(&long, &font, Room::default());
    assert_eq!(ruler.measure(&long, &font, Room::default()), size);
    assert_eq!(measure(&mut ruler, 11_999), first[11_999]);
}

/// There is no room below 0, and none in what isn't a number. Lines without a height are still lines.
#[test]
fn numbers_that_make_no_sense() {
    let mut world = World::new(300.0, 200.0);
    let mut ruler = world.scene.ruler();
    let mut measure = |line: f32, width: Option<f32>| {
        let font = Font {
            line,
            ..Font::default()
        };
        let room = Room {
            width,
            max_lines: 0,
        };
        (ruler.measure("a few words", &font, room), font, room)
    };
    let ((none, ..), (free, ..)) = (measure(20.0, Some(0.0)), measure(20.0, None));
    assert!(none.lines > 3 && free.lines == 1, "{none:?}, {free:?}");
    for width in [-20.0, f32::NEG_INFINITY, f32::NAN] {
        assert_eq!(measure(20.0, Some(width)).0, none, "{width}");
    }
    assert_eq!(measure(20.0, Some(f32::INFINITY)).0, free);
    for line in [0.0, -20.0] {
        for width in [None, Some(40.0)] {
            let (size, font, room) = measure(line, width);
            let usual = measure(20.0, width).0;
            assert_eq!((size.lines, size.width), (usual.lines, usual.width));
            assert_eq!(size.height, shown(&mut world, "a few words", &font, room).1);
            assert_eq!(size.height, 0.0);
        }
    }
}
