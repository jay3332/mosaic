//! The smallest and the largest windows, and characters that take two cells where only one of them is seen.

use mosaic_abi::{Align, Anchor, Axis, NodeKind, Overflow, PropId, TextAlign};
use mosaic_scene::{Point, Value};
use mosaic_tui::{Capabilities, Depth, Screen};

use super::emulator::{Abilities, Emulator};
use super::kit::{DARK, LIGHT, View, boxed, column, icon, row, string, text, view};
use super::world::{World, capabilities};

/// Something of everything.
fn everything() -> View {
    let look = DARK;
    let list = (0..30).map(|n| {
        look.option(n == 2)
            .with([text(&format!("Line {n} with 漢字 and 👩‍🚀"))])
    });
    look.window().pad(8.0, 16.0).gap(16.0).with([
        text("A title").font(700),
        row().gap(8.0).with([
            look.button("Cancel"),
            look.main_button("Save"),
            look.switch("On", true),
        ]),
        look.field("name", "Name", "漢字", "What it is called"),
        look.card().with([
            text("In a card"),
            look.divider(),
            look.progress("done", 0.4),
        ]),
        boxed()
            .size(120.0, 64.0)
            .border(8.0, look.accent)
            .with([icon("star", 16.0)]),
        view(NodeKind::Scroll)
            .grow()
            .full_width()
            .named("list")
            .with([column().with(list)]),
        look.dialog(
            "Really?",
            text("It can't be undone, whatever 誰かが言っても."),
            vec![look.button("No"), look.danger_button("Yes")],
        ),
    ])
}

#[test]
fn all_sizes() {
    let sizes = [
        (1, 1),
        (2, 1),
        (1, 2),
        (3, 2),
        (1, 60),
        (200, 1),
        (5, 5),
        (17, 7),
        (80, 24),
        (1000, 300),
    ];
    for depth in [Depth::True, Depth::Ansi, Depth::None] {
        let mut world = World::with(80, 24, Abilities::default(), |mut c| {
            c.colors = depth;
            c
        });
        world.add(&everything());
        world.check();
        for (columns, rows) in sizes {
            world.resize(columns, rows);
            world.check();
            world.point_at(columns / 2, rows / 2);
            world.scene.focus(Some(world.names["name"]), true);
            world.check();
            world.scene.focus(None, false);
        }
    }
}

/// The same in lines below a prompt, which can be as few as one.
#[test]
fn lines_of_all_sizes() {
    let look = LIGHT;
    for surface in [None, Some(look.surface), Some(DARK.surface)] {
        let can = Abilities::default();
        let mut world = World::make(30, 12, can, capabilities(can), true);
        world.put_surface(surface);
        let lines = text("one")
            .set(PropId::Text, 1, string("one"))
            .named("lines");
        world.add(&column().full_width().with([lines, text("last")]));
        world.check();
        let node = world.names["lines"];
        for count in [3, 1, 11, 2, 8, 20, 1, 5] {
            let words: Vec<_> = (0..count).map(|n| format!("line {n}")).collect();
            world.scene.set(node, 0, 1, string(&words.join("\n")));
            world.check();
            world.screen.forget();
            world.terminal.spoil();
            world.check();
        }
    }
}

/// Every wide character has both of its cells, and no half stands alone.
#[track_caller]
fn check_halves(terminal: &Emulator, about: &str) {
    for y in 0..terminal.height {
        for x in 0..terminal.width {
            let cell = terminal.cell(x, y);
            let is_wide = ["漢", "👩‍🚀", "🇳🇱"].contains(&cell.text.as_str());
            assert_eq!(is_wide, cell.wide, "{about}: {x}, {y}\n{}", terminal.text());
            if is_wide {
                assert!(terminal.cell(x + 1, y).text.is_empty(), "{about}: {x}, {y}");
            }
        }
    }
}

const WIDE: &str = "漢👩‍🚀🇳🇱漢漢👩‍🚀漢";

/// Tmux gives marks for the letter in the last column to the one before, unless lines wrap. Nothing may wrap, though.
#[test]
fn marks_in_the_last_column() {
    let can = Abilities {
        joins: false,
        slips: true,
        ..Abilities::default()
    };
    let letters = [
        ("e\u{301}", 1),
        ("か\u{3099}", 2),
        ("ก\u{E34}", 1),
        ("क\u{94D}", 1),
        ("e\u{301}\u{323}", 1),
        ("👩", 2),
    ];
    for (letter, wide) in letters {
        for (before, first) in [("x", 1), ("漢", 2), ("e\u{301}", 1)] {
            for room in 0..3 {
                let columns = first + wide + room;
                let mut world = World::with(columns, 2, can, |c| c);
                let line = format!("{before}{letter}");
                world.add(&column().with([text(&line), text(&line).named("words")]));
                world.check();
                for y in 0..2 {
                    assert_eq!(world.terminal.line(y), line, "{room} columns are left");
                }
            }
        }
    }
}

/// Cut by the edges of a box, which moves over them.
#[test]
fn cut_by_edges() {
    let clipped = |from: i32, width: i32| {
        boxed()
            .size(width as f32 * 8.0, 16.0)
            .yes(PropId::Clip)
            .named("clip")
            .with([text(WIDE)
                .set(PropId::OffsetX, 1, Value::F32(from as f32 * 8.0))
                .p(PropId::Overflow, Value::Enum(Overflow::Clip as u8))
                .named("words")])
    };
    for width in 1..10 {
        let mut world = World::new(16, 3);
        world.add(&row().with([text("("), clipped(0, width), text(")")]));
        for from in (-16..=width).chain((-16..=width).rev().step_by(3)) {
            world
                .scene
                .set(world.names["words"], 0, 1, Value::F32(from as f32 * 8.0));
            world.check();
            let about = format!("{width} wide, from {from}");
            check_halves(&world.terminal, &about);
            assert_eq!(world.terminal.cell(0, 0).text, "(", "{about}");
            assert_eq!(
                world.terminal.cell(width as usize + 1, 0).text,
                ")",
                "{about}"
            );
        }
    }
}

/// The spaces of justified text are wide too. Their line can be seen, and what is behind goes away, also where only a
/// part of them is left.
#[test]
fn wide_spaces_are_cut() {
    for x in 0..4_usize {
        let words = text("a b c dddddddd a b c dddddddd")
            .size(96.0, 64.0)
            .p(PropId::TextAlign, Value::Enum(TextAlign::Justify as u8))
            .yes(PropId::Underline)
            .set(PropId::OffsetX, 1, Value::F32(0.0))
            .named("words");
        let layer = view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::WindowStart as u8))
            .p(PropId::OffsetX, Value::F32(x as f32 * 8.0))
            .with([boxed().size(80.0, 64.0).yes(PropId::Clip).with([words])]);
        let mut world = World::new(20, 4);
        world.add(&column().with((0..4).map(|_| text(WIDE))));
        world.add(&layer);
        world.check();
        let line = world.terminal.line(0);
        assert!(line.contains("a    "), "{line}");
        for from in (-7..=2).chain((-7..=2_i32).rev()) {
            world
                .scene
                .set(world.names["words"], 0, 1, Value::F32(from as f32 * 8.0));
            world.check();
            let about = format!("at {x}, from {from}");
            check_halves(&world.terminal, &about);
            let edge = &world.terminal.cell(x + from.max(0) as usize, 0).pen;
            assert!(edge.underline, "{about}\n{}", world.terminal.text());
        }
    }
}

/// Covered by a layer that moves over them, and by a box in front that only lets some of them through.
#[test]
fn cut_by_what_is_in_front() {
    for color in [0x2020_20ff, 0x2020_2080] {
        for width in 1..5 {
            let mut world = World::new(20, 4);
            let lines = (0..4).map(|n| text(&format!("{}{WIDE}", " ".repeat(n % 2))));
            let layer = view(NodeKind::Layer)
                .p(PropId::Anchor, Value::Enum(Anchor::WindowStart as u8))
                .set(PropId::OffsetX, 1, Value::F32(0.0))
                .named("layer")
                .with([boxed().size(width as f32 * 8.0, 32.0).fill(color)]);
            world.add(&column().with(lines));
            world.add(&layer);
            for x in (0..18).chain((0..18).rev()) {
                world
                    .scene
                    .set(world.names["layer"], 0, 1, Value::F32(x as f32 * 8.0));
                world.check();
                check_halves(
                    &world.terminal,
                    &format!("{color:08x}, {width} wide at {x}"),
                );
            }
        }
    }
}

/// Cut while they scroll, to the side and down, next to others that don't.
#[test]
fn cut_by_scrolling() {
    for margins in [true, false] {
        let can = Abilities {
            margins,
            ..Abilities::default()
        };
        let mut world = World::with(24, 8, can, |c| c);
        let lines = |by: usize| {
            column().with((0..40).map(move |n| {
                text(&format!("{}{WIDE}{n}", " ".repeat(n * by % 3)))
                    .p(PropId::Overflow, Value::Enum(Overflow::Clip as u8))
            }))
        };
        let side = |axis: Axis, name: &str| {
            view(NodeKind::Scroll)
                .size(88.0, 112.0)
                .p(PropId::Axis, Value::Enum(axis as u8))
                .named(name)
        };
        world.add(&row().with([
            side(Axis::Vertical, "down").with([lines(1)]),
            text("|"),
            side(Axis::Horizontal, "right").with([lines(2)]),
        ]));
        for step in 0..60 {
            let at = |by: f32| (step * 7 % 23) as f32 * by;
            let (down, right) = (world.names["down"], world.names["right"]);
            world.scene.scroll_to(down, Point::new(0.0, at(16.0)));
            world.scene.scroll_to(right, Point::new(at(8.0), 0.0));
            world.check();
            check_halves(&world.terminal, &format!("step {step}"));
        }
    }
}

/// Text to the right and in the middle, in a box that is too small for it.
#[test]
fn too_little_room() {
    for align in TextAlign::ALL {
        for width in 0..14 {
            for words in [
                "漢字",
                "👩‍🚀👩‍🚀 a",
                "a 漢",
                "a very long word: Donaudampfschiff",
                "مرحبا بك",
            ] {
                let one = |view: View| {
                    view.width(width as f32 * 8.0)
                        .p(PropId::TextAlign, Value::Enum(*align as u8))
                };
                let page = column().align(Align::Start).with([
                    one(text(words)),
                    one(text(words).short()),
                    one(text(words).p(PropId::Overflow, Value::Enum(Overflow::Clip as u8))),
                    one(DARK.button(words)),
                ]);
                World::show(20, 20, &page);
            }
        }
    }
}

/// A screen that nobody has given a size, or a strange one.
#[test]
fn strange_sizes() {
    for (columns, rows) in [(0, 0), (-5, 3), (3, -5), (100_000, 2), (2, 100_000)] {
        let mut screen = Screen::new(Capabilities::default(), false);
        screen.resize(columns, rows);
        screen.set_cursor(Some((0, 0)));
        let mut out = Vec::new();
        screen.flush(&mut out);
        screen.forget();
        screen.leave(&mut out);
        let (width, height) = screen.size();
        assert!((0..=4095).contains(&width) && (0..=1023).contains(&height));
    }
}
