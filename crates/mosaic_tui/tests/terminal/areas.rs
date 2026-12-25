//! What is filled: boxes with some lines, frames, and the areas of drawings.

use mosaic_abi::{Anchor, NodeKind, PropId};
use mosaic_scene::{Cap, FillRule, Join, Paint, Path, Point, Rect, Size, Stroke, Value};

use mosaic_tui::{Capabilities, Depth};

use super::emulator::{Abilities, Color};
use super::kit::{DARK, LIGHT, View, boxed, column, row, text, view};
use super::world::World;

/// A line is in the middle of its cells, and there would be some of the color outside of it. So a frame around something that
/// hardly stands out has what is behind it, but nothing of what was there before.
#[test]
fn quiet_frames() {
    let look = DARK;
    let floating = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Below as u8))
        .with([look.card().size(80.0, 64.0)]);
    let behind = text("wwwwwwwwwwwwwwwwwwww");
    let page = look.window().with([
        column()
            .fill(look.sunken)
            .with([look.card().size(80.0, 64.0)]),
        boxed().size(16.0, 16.0).with([floating]),
        behind.clone(),
        behind.clone(),
        behind,
    ]);
    let world = World::show(20, 14, &page);
    let screen = &world.terminal;
    let behind = |x, y| screen.cell(x, y).pen.bg;
    let sunken = behind(19, 0);
    assert_ne!(sunken, behind(19, 13));
    for (x, y) in [(0, 0), (9, 0), (2, 2), (9, 3)] {
        assert_eq!(behind(x, y), sunken, "{x}, {y}");
    }
    for (x, y) in [(0, 5), (9, 5), (2, 6), (9, 8)] {
        assert_eq!(behind(x, y), behind(19, 13), "{x}, {y}");
    }
    assert_eq!(screen.line(6), "│        │wwwwwwwwww", "{}", screen.text());
}

/// What fills a box and is another color than what is behind it goes up to its edges, and its frame is on that.
#[test]
fn frames_that_are_filled() {
    let look = DARK;
    let card = || look.card().size(80.0, 64.0);
    let floating = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Below as u8))
        .with([card()]);
    let red = 0xc020_20ff;
    let page = column().fill(red).with([
        card(),
        row()
            .height(16.0)
            .with([boxed().size(16.0, 16.0).with([floating])]),
        boxed().size(160.0, 96.0),
    ]);
    let world = World::show(20, 14, &page);
    let screen = &world.terminal;
    let frames: Vec<_> = (0..14)
        .filter(|y| screen.line(*y).starts_with('╭'))
        .collect();
    let [inside, floats] = frames[..] else {
        panic!("not two frames in\n{}", screen.text());
    };
    for y in [inside, floats] {
        let fill = &screen.cell(2, y + 1).pen.bg;
        assert_ne!(*fill, Color::Rgb(0xc0_2020));
        for (x, y) in [(0, y), (9, y), (0, y + 1), (9, y + 3)] {
            assert_eq!(screen.cell(x, y).pen.bg, *fill, "{x}, {y}");
        }
    }
}

/// The bars of a chart have clean edges, wherever they are, and hide the lines behind them.
#[test]
fn bars_of_a_drawing() {
    // A dark one is as clear as one that shines.
    for color in [0x20_60e0, 0x5c_831b] {
        bars_in(color);
    }
}

fn bars_in(color: u32) {
    let paint = Paint::Solid(color << 8 | 0xff);
    let mut world = World::new(16, 8);
    world.host.draw = Some(Box::new(move |_, canvas, size: Size| {
        for n in 0..4 {
            let y = n as f32 * 32.0 + 7.0;
            let line = Stroke {
                width: 1.0,
                color: 0x8080_80ff,
                cap: Cap::Butt,
                join: Join::Miter,
                dash: Vec::new(),
                dash_offset: 0.0,
            };
            canvas.line(Point::new(0.0, y), Point::new(size.width, y), line);
        }
        for n in 0..3 {
            let bar = Rect {
                origin: Point::new(n as f32 * 41.0 + 5.7, 18.3),
                size: Size::new(21.1, size.height - 18.3),
            };
            // One of them is a path that is round at its end only, as in the charts of the library.
            if n != 1 {
                canvas.fill_rect(bar, &paint, 3.0);
                continue;
            }
            let (left, top) = (bar.origin.x, bar.origin.y);
            let (right, bottom) = (left + bar.size.width, top + bar.size.height);
            let at = mosaic_paint::Point::new;
            let mut path = Path::new();
            path.move_to(at(left, bottom));
            path.line_to(at(left, top + 4.0));
            path.quad_to(at(left, top), at(left + 4.0, top));
            path.line_to(at(right - 4.0, top));
            path.quad_to(at(right, top), at(right, top + 4.0));
            path.line_to(at(right, bottom));
            path.close();
            canvas.fill_path(path, &paint, FillRule::NonZero);
        }
    }));
    world.add(&view(NodeKind::Canvas).size(128.0, 128.0));
    world.check();
    let filled = Color::Rgb(color);
    for y in 0..8 {
        for x in 0..16 {
            let cell = world.terminal.cell(x, y);
            // Nothing is a mixture.
            for color in [&cell.pen.fg, &cell.pen.bg] {
                let is_known = [filled, Color::Own, Color::Rgb(0x80_8080)].contains(color);
                assert!(is_known, "{color:?} at {x}, {y}\n{}", world.terminal.text());
            }
        }
    }
    // Nothing of the lines is in front of a bar.
    let inside = world.terminal.cell(2, 6);
    assert_eq!((inside.text.trim(), inside.pen.bg), ("", filled));
    // Corners are as high as what is between them.
    let letters: Vec<char> = world.terminal.line(1).chars().collect();
    for pair in letters.windows(2) {
        let is_half = |c: &char| "▌▐▖▗▘▝▙▟▛▜".contains(*c);
        let is_quarter = |c: &char| "▂▆".contains(*c);
        let has_horn = pair.iter().any(is_half) && pair.iter().any(is_quarter);
        assert!(!has_horn, "{letters:?}");
    }
}

/// A frame that has no color of its own still hides what is behind all of it.
#[test]
fn nothing_is_seen_through_a_frame() {
    let look = DARK;
    let red = boxed().size(24.0, 16.0).fill(0xc020_20ff);
    // As dark as the page, like a color behind the shade of a dialog.
    let dark = boxed().size(24.0, 16.0).fill(0x0c14_20ff);
    let behind = column().with([
        text("wwwwwwwwwwwwwwwwwwww"),
        row().with([boxed().size(24.0, 16.0), red, dark]),
    ]);
    let page = look.window().with([boxed()
        .size(160.0, 96.0)
        .with([behind, look.card().size(80.0, 64.0)])]);
    let world = World::show(20, 6, &page);
    let screen = &world.terminal;
    let around = &screen.cell(19, 5).pen.bg;
    for y in 0..4 {
        for x in 0..10 {
            assert_eq!(screen.cell(x, y).pen.bg, *around, "{x}, {y}");
        }
    }
    assert_eq!(screen.line(1), "│        │", "{}", screen.text());
}

/// A line at one side of a box goes through the middle of its cells. The color of the box ends before them, so that none of
/// it is beyond the line.
#[test]
fn lines_at_some_sides() {
    let red = 0xc020_20ff;
    let look = DARK;
    let lined = |right: f32, bottom: f32| {
        let widths = PropId::BORDER_WIDTHS;
        let day = boxed().size(80.0, 48.0).fill(red).border(1.0, look.line);
        [
            (widths[0], 0.0),
            (widths[1], right),
            (widths[2], bottom),
            (widths[3], 0.0),
        ]
        .into_iter()
        .fold(day, |day, (prop, width)| day.f(prop, width))
    };
    let show = |day: View| World::show(20, 5, &look.window().with([day]));
    let is_red = |world: &World, x, y| world.terminal.cell(x, y).pen.bg == Color::Rgb(0xc0_2020);

    let world = show(lined(1.0, 1.0));
    let screen = &world.terminal;
    assert_eq!(screen.line(0), "         │", "{}", screen.text());
    assert_eq!(screen.line(2), "─────────┘", "{}", screen.text());
    for (x, y) in [(0, 0), (8, 0), (0, 1), (8, 1)] {
        assert!(is_red(&world, x, y), "{x}, {y}");
    }
    for (x, y) in [(9, 0), (9, 1), (0, 2), (9, 2)] {
        assert!(!is_red(&world, x, y), "{x}, {y}");
    }
    // A thick one is as wide as half a cell, and beside the color.
    let world = show(lined(4.0, 0.0));
    assert!(is_red(&world, 9, 1) || is_red(&world, 8, 1));
}

/// With 16 colors, all of a drawing has the colors that are meant: a soft edge would be another one of them.
#[test]
fn drawings_in_few_colors() {
    let blue = 0x5b90_ecff;
    for (background, own) in [(0x1313_16ff, 0), (0xfbfb_fcff, 15)] {
        let mut world = World::with(40, 12, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            background,
            ..c
        });
        world.host.draw = Some(Box::new(move |_, canvas, _: Size| {
            let ring = Stroke {
                width: 18.0,
                color: blue,
                cap: Cap::Butt,
                join: Join::Miter,
                dash: Vec::new(),
                dash_offset: 0.0,
            };
            canvas.stroke_circle(Point::new(80.0, 80.0), 60.0, ring);
            let bar = |x: f32, y: f32| Rect {
                origin: Point::new(x, y),
                size: Size::new(21.0, 160.0 - y),
            };
            canvas.fill_rect(bar(170.3, 21.7), &Paint::Solid(blue), 3.0);
            canvas.fill_rect(bar(203.3, 57.1), &Paint::Solid(blue), 3.0);
            // Something that can be seen through isn't one of the colors, but there are characters for it.
            let mut area = Path::new();
            for (n, (x, y)) in [(240.0, 0.0), (320.0, 0.0), (320.0, 160.0), (240.0, 160.0)]
                .into_iter()
                .enumerate()
            {
                let at = mosaic_paint::Point::new(x, y);
                if n == 0 {
                    area.move_to(at)
                } else {
                    area.line_to(at)
                }
            }
            area.close();
            canvas.fill_path(
                area,
                &Paint::Solid(blue & 0xffff_ff00 | 0x38),
                FillRule::NonZero,
            );
        }));
        world.add(&view(NodeKind::Canvas).size(320.0, 160.0));
        world.check();
        let screen = &world.terminal;
        let mut found = std::collections::HashSet::new();
        let mut black = Vec::new();
        for y in 0..10 {
            for x in 0..40 {
                let cell = screen.cell(x, y);
                if cell.pen.bg == Color::Number(own) || cell.pen.fg == Color::Number(own) {
                    black.push((x, y, cell.clone()));
                }
                if cell.text.trim().is_empty() {
                    found.insert(cell.pen.bg);
                } else {
                    found.insert(cell.pen.fg);
                    found.insert(cell.pen.bg);
                }
            }
        }
        let shaded = screen.cell(35, 5);
        assert_eq!(shaded.text, "░", "{}", screen.text());
        found.retain(|color| !matches!(color, Color::Own));
        let expected = [shaded.pen.fg, Color::Number(4)];
        assert!(
            found.iter().all(|color| expected.contains(color)),
            "{found:?} on {own}\n{}\n{black:?}",
            screen.text()
        );
    }
}

/// Strong rings and a disc on something pale. That is gray with 16 colors, and the soft edges are no third color.
#[test]
fn a_pale_drawing_in_few_colors() {
    for background in [0x1313_16ff, 0xfbfb_fcff] {
        let mut world = World::with(40, 20, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            background,
            ..c
        });
        world.host.draw = Some(Box::new(|_, canvas, size: Size| {
            let all = Rect {
                origin: Point::new(0.0, 0.0),
                size,
            };
            canvas.fill_rect(all, &Paint::Solid(0xa9e4_eeff), 0.0);
            let unit = size.width / 12.0;
            for n in 1..7 {
                let ring = Stroke {
                    width: unit * 0.32,
                    color: 0x0055_5fff,
                    cap: Cap::Butt,
                    join: Join::Miter,
                    dash: Vec::new(),
                    dash_offset: 0.0,
                };
                let middle = Point::new(size.width * 0.38, size.height * 0.62);
                canvas.stroke_circle(middle, n as f32 * unit, ring);
            }
            let spot = Point::new(size.width * 0.78, size.height * 0.24);
            canvas.fill_circle(spot, unit * 1.5, &Paint::Solid(0x2a9d_ffff));
        }));
        world.add(&view(NodeKind::Canvas).size(320.0, 320.0));
        world.check();
        let mut found = std::collections::BTreeMap::new();
        for y in 0..20 {
            for x in 0..40 {
                let cell = world.terminal.cell(x, y);
                let letters = (!cell.text.trim().is_empty()).then_some(cell.pen.fg);
                for color in letters.into_iter().chain([cell.pen.bg]) {
                    *found.entry(format!("{color:?}")).or_insert(0) += 1;
                }
            }
        }
        let known: Vec<_> = found.keys().map(String::as_str).collect();
        assert_eq!(known, ["Number(6)", "Number(7)"], "{found:?}");
    }
}

/// Where three things meet in a cell that has room for two colors, one of them is left out rather than mixed.
#[test]
fn three_colors_in_a_cell() {
    let mut world = World::new(8, 4);
    let (blue, orange) = (0x5b90_ecff, 0xff98_78ff);
    world.host.draw = Some(Box::new(move |_, canvas, _: Size| {
        let bar = |x: f32, y: f32| Rect {
            origin: Point::new(x, y),
            size: Size::new(20.0, 64.0 - y),
        };
        canvas.fill_rect(bar(0.0, 0.0), &Paint::Solid(blue), 0.0);
        canvas.fill_rect(bar(20.0, 24.0), &Paint::Solid(orange), 0.0);
    }));
    world.add(&view(NodeKind::Canvas).size(64.0, 64.0));
    world.check();
    let known = [Color::Own, Color::Rgb(blue >> 8), Color::Rgb(orange >> 8)];
    for y in 0..4 {
        for x in 0..8 {
            let pen = &world.terminal.cell(x, y).pen;
            for color in [&pen.fg, &pen.bg] {
                assert!(known.contains(color), "{color:?} at {x}, {y}");
            }
        }
    }
}

/// What a dot means is its color, so it keeps a yellow that no letters would have there.
#[test]
fn dots_in_few_colors() {
    let mut world = World::with(20, 2, Abilities::default(), |c| Capabilities {
        colors: Depth::Ansi,
        foreground: 0x2425_2aff,
        background: 0xfbfb_fcff,
        ..c
    });
    let yellow = 0xf1b1_2eff;
    world.add(&LIGHT.window().with([row().gap(8.0).with([
        boxed().size(8.0, 8.0).radius(4.0).fill(yellow),
        text("Late").color(yellow),
    ])]));
    world.check();
    let pen = |x: usize| world.terminal.cell(x, 0).pen.fg;
    assert_eq!(pen(0), Color::Number(3), "{}", world.terminal.text());
    assert_eq!(pen(2), Color::Number(0));
}
