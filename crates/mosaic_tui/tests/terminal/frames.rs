//! Borders of any thickness, wherever they are: no gaps between them and what is inside, nothing outside of the box, and
//! the same whatever part of it is seen.

use mosaic_abi::{Align, PropId};

use super::emulator::{Cell, Color, Emulator};
use super::kit::{DARK, View, boxed, column, row, text};
use super::world::World;

const RED: u32 = 0xd040_40ff;
const GREEN: u32 = 0x3080_50ff;
const PAGE: u32 = 0x1212_12ff;

const WIDTHS: [f32; 12] = [
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 40.0,
];

fn shows(cell: &Cell, color: u32) -> bool {
    let color = Color::Rgb(color >> 8);
    let has_ink = cell.text != " " && cell.pen.fg == color;
    has_ink || cell.pen.bg == color
}

/// A box with a border and something green that fills it.
fn frame(width: f32, size: (f32, f32)) -> View {
    boxed()
        .size(size.0, size.1)
        .border(width, RED)
        .with([boxed().full_width().full_height().fill(GREEN)])
}

fn on_page(views: impl IntoIterator<Item = View>) -> View {
    column()
        .full_width()
        .full_height()
        .align(Align::Start)
        .fill(PAGE)
        .with(views)
}

/// How many cells from a side on have the color of the border.
fn thickness(screen: &Emulator, from: (usize, usize), step: (usize, usize), count: usize) -> usize {
    (0..count)
        .take_while(|n| shows(screen.cell(from.0 + n * step.0, from.1 + n * step.1), RED))
        .count()
}

#[test]
fn thick_frames_have_no_gaps() {
    let size = (240.0, 192.0);
    let (columns, rows) = (30, 12);
    for width in WIDTHS {
        let world = World::show(40, 16, &on_page([frame(width, size)]));
        let screen = &world.terminal;
        for y in 0..16 {
            for x in 0..40 {
                let cell = screen.cell(x, y);
                let is_inside = x < columns && y < rows;
                assert_eq!(
                    shows(cell, RED) || shows(cell, GREEN),
                    is_inside,
                    "{width} px: {x}, {y} is {cell:?}\n{}",
                    screen.text()
                );
            }
        }
        // As thick as in a window, to the nearest half of a cell. The thinnest ones are lines.
        let side = thickness(screen, (0, 5), (1, 0), 30);
        let top = thickness(screen, (15, 0), (0, 1), 12);
        let near = |cells: usize, unit: f32| {
            let least = (width / unit).floor().max(1.0) as usize;
            let most = (width / unit).ceil().max(1.0) as usize;
            (least..=most).contains(&cells)
        };
        assert!(
            near(side, 8.0) && near(top, 16.0),
            "{width} px: {side} and {top} cells"
        );
    }
}

/// What is seen of a frame in a smaller window is the same as in a large one.
#[test]
fn frames_that_are_cut() {
    for width in WIDTHS {
        for (dx, dy) in [
            (-3.0, -1.0),
            (-28.0, -11.0),
            (5.0, 3.0),
            (-1.0, 0.0),
            (0.0, -5.0),
            (12.0, 7.0),
        ] {
            let moved = |more: (f32, f32)| {
                boxed().size(1.0, 1.0).with([frame(width, (240.0, 192.0))
                    .f(PropId::OffsetX, (dx + more.0) * 8.0)
                    .f(PropId::OffsetY, (dy + more.1) * 16.0)])
            };
            let small = World::show(14, 6, &on_page([moved((0.0, 0.0))]));
            let large = World::show(80, 40, &on_page([moved((30.0, 14.0))]));
            for y in 0..6 {
                for x in 0..14 {
                    let (a, b) = (
                        small.terminal.cell(x, y),
                        large.terminal.cell(x + 30, y + 14),
                    );
                    assert_eq!(a, b, "{width} px by {dx}, {dy}: {x}, {y}");
                }
            }
        }
    }
}

/// One in front of half of another one.
#[test]
fn frames_that_overlap() {
    for (n, below) in WIDTHS.into_iter().enumerate() {
        let above = WIDTHS[WIDTHS.len() - 1 - n];
        let page = on_page([
            frame(below, (240.0, 96.0)),
            boxed()
                .size(160.0, 96.0)
                .fill(PAGE)
                .border(above, 0x4040_d0ff)
                .with([text("over")])
                .f(PropId::OffsetX, 80.0)
                .f(PropId::OffsetY, -48.0),
        ]);
        let world = World::show(40, 14, &page);
        let screen = &world.terminal;
        // Nothing of the one below is seen through the one above, however thick they are.
        for y in 4..9 {
            for x in 11..29 {
                assert!(
                    !shows(screen.cell(x, y), RED),
                    "{below} under {above} px: {x}, {y}\n{}",
                    screen.text()
                );
            }
        }
    }
}

/// Frames that are smaller than their own border.
#[test]
fn frames_without_an_inside() {
    for width in WIDTHS {
        for size in [
            (8.0, 16.0),
            (16.0, 16.0),
            (16.0, 32.0),
            (24.0, 32.0),
            (80.0, 16.0),
            (8.0, 80.0),
            (0.0, 0.0),
            (3.0, 3.0),
        ] {
            let page = on_page([row().with([frame(width, size), text("|")]), text("-")]);
            let mut world = World::show(20, 8, &page);
            let (x, _) = world.terminal.find("|").expect("what is after it");
            for y in 0..8 {
                for x in x + 1..20 {
                    assert!(
                        !shows(world.terminal.cell(x, y), RED),
                        "{width} px, {size:?}"
                    );
                }
            }
            world.resize(1, 1);
            world.check();
            world.resize(3, 2);
            world.check();
        }
    }
}

#[test]
fn thick_frames() {
    let look = DARK;
    let one = |width: f32| {
        boxed()
            .size(160.0, 112.0)
            .border(width, look.focus)
            .fill(look.raised)
            .align(Align::Center)
            .with([text(&format!("{width} px"))])
    };
    let side = |width: f32, prop: PropId| {
        boxed()
            .size(160.0, 80.0)
            .fill(look.raised)
            .f(prop, width)
            .p(PropId::BorderColor, mosaic_scene::Value::Color(look.focus))
            .with([text(&format!("{width} px"))])
    };
    let list = |widths: &[f32]| {
        row()
            .gap(16.0)
            .with(widths.iter().map(|w| one(*w)).collect::<Vec<_>>())
    };
    let page = look.window().pad(16.0, 16.0).gap(16.0).with([
        list(&[1.0, 2.0, 3.0, 4.0]),
        list(&[6.0, 8.0, 12.0, 20.0]),
        row().gap(16.0).with([
            side(4.0, PropId::BorderStart),
            side(8.0, PropId::BorderStart),
            side(20.0, PropId::BorderEnd),
            side(8.0, PropId::BorderBottom),
        ]),
    ]);
    let world = World::show(92, 28, &page);
    world.save("thick_frames");
}
