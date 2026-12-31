//! Scenes in a terminal.

use mosaic_abi::{
    Align, Axis, Blend, EventId, Extent, Justify, NodeKind, Overflow, PropId, TextAlign, TextWrap,
};
use mosaic_paint::IRect;
use mosaic_text::{Cells, FontDb};

use super::{Spec, World, block, column, px, row, text, view};
use crate::Input;
use crate::test_util::Random;
use crate::{
    Button, CellPainter, CellsBar, CellsBox, CellsDrawing, CellsIcon, CellsLines, CellsPicture,
    CellsText, CellsTint, Checks, Key, Modifiers, NamedKey, NodeId, Paint, Point, PointerAction,
    PointerKind, ProblemKind, Value,
};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;

/// A terminal of so many columns and lines, with cells of 8 by 16 px.
fn terminal(columns: i32, lines: i32) -> World {
    let cells = Cells {
        width: 8.0,
        height: 16.0,
        joins: true,
    };
    World::with(
        FontDb::cells(cells),
        columns as f32 * 8.0,
        lines as f32 * 16.0,
    )
}

/// Notes what it is given.
#[derive(Debug, Default)]
struct Notes {
    boxes: Vec<(CellsBox, u32)>,
    borders: Vec<(IRect, CellsLines)>,
    focus: Vec<IRect>,
    tints: Vec<IRect>,
    /// Column, line, letters, and whether they take two cells.
    letters: Vec<(i32, i32, String, bool)>,
    bars: Vec<CellsBar>,
    /// Everything in order, in a few words.
    order: Vec<String>,
}

impl CellPainter for Notes {
    fn layer(&mut self, _: u32) {
        self.order.push("layer".into());
    }

    fn open(&mut self, _: IRect, opacity: f32, blend: Blend) {
        self.order.push(match blend {
            Blend::Normal => format!("open {opacity}"),
            blend => format!("open {opacity} {blend:?}"),
        });
    }

    fn close(&mut self) {
        self.order.push("close".into());
    }

    fn fill(&mut self, area: &CellsBox, paint: &Paint) {
        let Paint::Solid(color) = paint else { return };
        self.boxes.push((*area, *color));
        self.order.push(format!("fill {color:08x}"));
    }

    fn border(&mut self, area: &CellsBox, lines: &CellsLines) {
        self.borders.push((area.edges, *lines));
        self.order.push("border".into());
    }

    fn focus(&mut self, area: &CellsBox, _: Option<&CellsLines>, _: u32) {
        self.focus.push(area.edges);
        self.order.push("focus".into());
    }

    fn tint(&mut self, tint: &CellsTint) {
        self.tints.push(tint.area.intersect(&tint.clip));
        self.order.push("tint".into());
    }

    fn text(&mut self, line: &CellsText<'_>) {
        for letter in line.letters() {
            match self.letters.last_mut() {
                Some((_, _, all, _)) if letter.joined => all.push(letter.letter),
                _ => {
                    self.letters
                        .push((letter.column, line.row, letter.letter.into(), letter.wide))
                }
            }
        }
        self.order.push("text".into());
    }

    fn icon(&mut self, icon: &CellsIcon<'_>) {
        self.order.push(format!("icon {}", icon.name));
    }

    fn picture(&mut self, _: &CellsPicture<'_>) {
        self.order.push("picture".into());
    }

    fn drawing(&mut self, _: &mut CellsDrawing<'_>) {
        self.order.push("drawing".into());
    }

    fn bar(&mut self, bar: &CellsBar) {
        self.bars.push(*bar);
        self.order.push("bar".into());
    }
}

fn look_at(world: &World, area: IRect) -> Notes {
    let mut notes = Notes::default();
    world.scene.paint_cells(&mut notes, area);
    notes
}

fn everything(world: &mut World) -> Notes {
    world.frame();
    look_at(world, world.scene.window.pixels())
}

/// The letters of a line, with a space for every cell that has none.
fn line(notes: &Notes, line: i32) -> String {
    let mut all = String::new();
    let mut at = 0;
    for (column, _, letter, wide) in notes.letters.iter().filter(|l| l.1 == line) {
        while at < *column {
            all.push(' ');
            at += 1;
        }
        all.push_str(letter);
        at += 1 + i32::from(*wide);
    }
    all.trim_end().to_owned()
}

fn cells(left: i32, top: i32, right: i32, bottom: i32) -> IRect {
    IRect {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn sizes_are_whole_cells() {
    let mut random = Random::new(5);
    for _ in 0..300 {
        let r = &mut random;
        let mut world = terminal(60, 40);
        let any = |r: &mut Random, inside: Vec<Spec>| {
            let kind = [
                NodeKind::Row,
                NodeKind::Column,
                NodeKind::Flow,
                NodeKind::Box,
            ][r.below(4) as usize];
            let mut size = |most: f32| r.below(100) as f32 / 100.0 * most;
            let values = [
                (PropId::Gap, size(20.0)),
                (PropId::PadStart, size(20.0)),
                (PropId::PadTop, size(20.0)),
                (PropId::BorderTop, size(2.0)),
                (PropId::BorderStart, size(2.0)),
            ];
            let mut spec = values
                .iter()
                .fold(view(kind), |s, (prop, v)| s.f(*prop, *v));
            if r.below(3) == 0 {
                spec = spec.size(r.below(200) as f32 + 0.3, r.below(90) as f32 + 0.7);
            }
            spec.fill(BLUE).with(inside)
        };
        let leaves: Vec<Spec> = (0..6)
            .map(|n| text(["Some words", "x", "字"][n % 3]))
            .collect();
        let mut leaves = leaves.into_iter();
        let inner: Vec<Spec> = (0..3)
            .map(|_| any(r, leaves.by_ref().take(2).collect()))
            .collect();
        let all = any(r, inner);
        let top = world.add(all);
        world.frame();
        let mut work = vec![top];
        while let Some(node) = work.pop() {
            // What is in the middle of something can still be between cells. It is painted at the nearest one.
            let [_, _, width, height] = world.at(node);
            let is_whole = |v: f32, cell: f32| (v / cell - (v / cell).round()).abs() < 1e-3;
            assert!(
                is_whole(width, 8.0) && is_whole(height, 16.0),
                "{node:?} is {width}x{height}\n{}",
                world.scene.dump(top)
            );
            work.extend(world.scene.children(node));
        }
    }
}

#[test]
fn parts_of_a_whole_have_no_gaps() {
    let mut world = terminal(50, 3);
    let part = |by: f32, color| {
        view(NodeKind::Box)
            .p(PropId::Width, Value::Extent(Extent::Ratio(by)))
            .f(PropId::Height, 16.0)
            .fill(color)
    };
    world.add(
        row()
            .wide()
            .with([part(0.33, RED), part(0.21, BLUE), part(0.46, RED)]),
    );
    let notes = everything(&mut world);
    let edges: Vec<IRect> = notes.boxes.iter().map(|(b, _)| b.edges).collect();
    assert_eq!(
        edges,
        [cells(0, 0, 16, 1), cells(16, 0, 27, 1), cells(27, 0, 50, 1)]
    );
    let exact = notes.boxes[0].0.exact;
    assert!((exact[2] - 16.5).abs() < 0.01, "{exact:?}");
}

#[test]
fn thin_things_keep_what_they_mean() {
    let mut world = terminal(20, 6);
    world.add(column().size(160.0, 96.0).with([
        block(160.0, 1.0, RED),
        block(3.0, 32.0, BLUE),
        block(160.0, 40.0, RED),
        // As high as its least height, it isn't thin.
        block(3.0, 3.0, BLUE).f(PropId::MinHeight, 32.0),
    ]));
    let notes = everything(&mut world);
    let seen: Vec<_> = notes
        .boxes
        .iter()
        .map(|(b, _)| (b.edges, b.meant))
        .collect();
    assert_eq!(
        seen,
        [
            (cells(0, 0, 20, 1), [0.0, 1.0]),
            (cells(0, 1, 1, 3), [3.0, 0.0]),
            (cells(0, 3, 20, 6), [0.0, 0.0]),
            (cells(0, 6, 1, 8), [3.0, 0.0]),
        ]
    );
}

/// Letters are there whatever the size of the font is, also beyond the box of their text.
#[test]
fn letters_of_no_size() {
    let mut world = terminal(20, 6);
    let font = crate::Font {
        size: f32::NAN,
        ..crate::Font::default()
    };
    let words = text("one two three").p(PropId::Font, Value::Font(std::rc::Rc::new(font)));
    let node = world.add(column().with([words.size(40.0, 16.0)]));
    world.frame();
    world.scene.remove(world.child(node, 0));
    let frame = world.frame();
    assert!(frame.damage.iter().any(|d| d.bottom >= 48), "{frame:?}");
}

/// What was painted goes away with its view, also where it isn't in the cells of that.
#[test]
fn what_is_beyond_its_cells_goes_too() {
    let mut world = terminal(20, 6);
    world.host.draw = Some(Box::new(|_, canvas, _| {
        let line = crate::Rect::new(0.0, 1.0, 40.0, 4.0);
        canvas.fill_rect(line, &Paint::Solid(BLUE), 0.0);
    }));
    // Of its one and a half lines, the second has the drawing.
    let drawing = view(NodeKind::Canvas)
        .f(PropId::Width, 40.0)
        .p(PropId::Height, Value::Extent(Extent::Ratio(0.25)))
        .f(PropId::PadTop, 16.0);
    // Spaces at the end of a line have no room there.
    let spaces = text(" \t\t ")
        .p(PropId::Width, px(0.0))
        .p(PropId::Wrap, Value::Enum(TextWrap::Off as u8))
        .p(PropId::Selectable, Value::Bool(true));
    let node = world.add(column().size(160.0, 96.0).with([drawing, spaces]));
    let [drawing, spaces] = [0, 1].map(|n| world.child(node, n));
    world.frame();
    world.scene.select(spaces, 0, 4);
    world.frame();
    let second = look_at(&world, IRect::new(0, 16, 160, 16));
    assert!(second.order.contains(&"drawing".into()), "{second:?}");
    // A text without a width covers what its letters can reach, and no more than that is marked.
    let tints = look_at(&world, world.scene.window.pixels()).tints;
    assert!(
        !tints.is_empty() && tints.iter().all(|t| t.right <= 3),
        "{tints:?}"
    );
    world.scene.remove(drawing);
    let damage = world.frame().damage;
    assert!(damage.iter().any(|d| d.bottom > 16), "{damage:?}");
}

/// The part of a bar that is done says that it is as high as the bar.
#[test]
fn what_fills_something_thin_is_thin() {
    let mut world = terminal(20, 6);
    let all = Value::Extent(Extent::Ratio(1.0));
    let part = view(NodeKind::Box)
        .p(PropId::Width, Value::Extent(Extent::Ratio(0.5)))
        .p(PropId::Height, all.clone())
        .fill(BLUE);
    let whole = view(NodeKind::Box)
        .p(PropId::Width, all.clone())
        .p(PropId::Height, all)
        .fill(BLUE);
    world.add(column().size(160.0, 96.0).with([
        block(160.0, 6.0, RED).with([part]),
        block(2.0, 32.0, RED).with([whole.clone()]),
        block(160.0, 48.0, RED).with([whole]),
        block(160.0, 4.0, RED).with([block(16.0, 16.0, BLUE)]),
    ]));
    let notes = everything(&mut world);
    let blue = notes.boxes.iter().filter(|(_, color)| *color == BLUE);
    let seen: Vec<_> = blue.map(|(b, _)| (b.edges, b.meant)).collect();
    assert_eq!(
        seen,
        [
            (cells(0, 0, 10, 1), [0.0, 6.0]),
            (cells(0, 1, 1, 3), [2.0, 0.0]),
            (cells(0, 3, 20, 6), [0.0, 0.0]),
            // With a size of its own, it says for itself how high it is.
            (cells(0, 6, 2, 7), [0.0, 0.0]),
        ]
    );
}

/// What is painted again when something thin gets as high as its cell, or what is in it no longer fills it.
#[test]
fn what_fills_something_thin_changes_with_it() {
    let mut world = terminal(20, 6);
    let px = |v: f32| Value::Extent(Extent::Px(v));
    let all = Value::Extent(Extent::Ratio(1.0));
    let inside = view(NodeKind::Box)
        .p(PropId::Width, all.clone())
        .slot(PropId::Height, 0)
        .fill(BLUE);
    let around = view(NodeKind::Box)
        .p(PropId::Width, all.clone())
        .slot(PropId::Height, 0)
        .with([inside]);
    let around = world.add(around);
    let inside = world.child(around, 0);
    world.set(inside, 0, all);
    let there = cells(0, 0, 20, 1);
    let mut now = |changed, value: Value| {
        world.set(changed, 0, value);
        let damage = world.frame().damage;
        let window = world.scene.window.pixels();
        let notes = look_at(&mut world, window);
        (damage.len(), notes.boxes[0].0.edges, notes.boxes[0].0.meant)
    };
    assert_eq!(now(around, px(6.0)), (1, there, [0.0, 6.0]));
    assert_eq!(now(around, px(16.0)), (1, there, [0.0, 0.0]));
    assert_eq!(now(around, px(6.0)), (1, there, [0.0, 6.0]));
    assert_eq!(now(inside, px(16.0)), (1, there, [0.0, 0.0]));
}

#[test]
fn a_border_takes_cells_if_there_is_room() {
    let mut world = terminal(20, 8);
    world.add(
        column().with([
            view(NodeKind::Row)
                .size(80.0, 16.0)
                .border(1.0, RED)
                .with([text("Name")]),
            view(NodeKind::Row)
                .size(80.0, 48.0)
                .border(1.0, RED)
                .with([text("Name")]),
        ]),
    );
    let notes = everything(&mut world);
    let rooms: Vec<_> = notes
        .borders
        .iter()
        .map(|(at, lines)| (*at, lines.room))
        .collect();
    assert_eq!(
        rooms,
        [
            (cells(0, 0, 10, 1), [false, true, false, true]),
            (cells(0, 1, 10, 4), [true; 4]),
        ]
    );
    assert_eq!(line(&notes, 0), " Name");
    assert_eq!(line(&notes, 2), " Name");
}

#[test]
fn letters_are_in_their_cells() {
    let mut world = terminal(24, 8);
    world.add(
        column().size(192.0, 128.0).with([
            text("a漢b"),
            text("e\u{301}👍🏽x"),
            text("right")
                .wide()
                .p(PropId::TextAlign, Value::Enum(TextAlign::End as u8)),
            text("this is broken into several lines")
                .wide()
                .p(PropId::TextAlign, Value::Enum(TextAlign::Justify as u8)),
            text("too long for one line of it")
                .wide()
                .p(PropId::MaxLines, Value::I32(1))
                .p(PropId::Overflow, Value::Enum(Overflow::Ellipsis as u8)),
        ]),
    );
    let notes = everything(&mut world);
    let at = |row: i32| {
        notes
            .letters
            .iter()
            .filter(|l| l.1 == row)
            .map(|l| (l.0, l.2.as_str(), l.3))
            .collect::<Vec<_>>()
    };
    assert_eq!(at(0), [(0, "a", false), (1, "漢", true), (3, "b", false)]);
    assert_eq!(
        at(1),
        [(0, "e\u{301}", false), (1, "👍🏽", true), (3, "x", false)]
    );
    assert_eq!(line(&notes, 2), format!("{:>24}", "right"));
    let justified = line(&notes, 3);
    assert_eq!(justified.chars().count(), 24, "{justified:?}");
    assert!(justified.starts_with("this") && justified.ends_with("into"));
    // Spaces that are stretched aren't wide characters.
    assert!(at(3).iter().all(|(_, _, wide)| !wide));
    assert_eq!(line(&notes, 4), "several lines");
}

#[test]
fn bars_are_painted_with_the_cells_that_their_ends_are_in() {
    let mut world = terminal(20, 6);
    let bar = view(NodeKind::Box)
        .p(PropId::Width, Value::Extent(Extent::Ratio(0.52)))
        .f(PropId::Height, 16.0)
        .fill(RED);
    let bar = world.add(row().size(160.0, 16.0).with([bar]));
    world.frame();
    // 10.4 cells: its edge is at 10, but a part of the next cell belongs to it.
    let next = IRect::new(80, 0, 8, 16);
    let notes = look_at(&world, next);
    assert_eq!(notes.boxes.len(), 1, "{:?}", world.scene.dump(bar));
    assert_eq!(notes.boxes[0].0.edges, cells(0, 0, 10, 1));
    // When it goes, that cell is painted again.
    let node = world.child(bar, 0);
    world.scene.remove(node);
    let frame = world.frame();
    assert!(frame.damage.iter().any(|d| d.right > 80), "{frame:?}");
}

#[test]
fn everything_in_order() {
    let mut world = terminal(20, 6);
    let faint = column()
        .fill(BLUE)
        .f(PropId::Opacity, 0.5)
        .with([text("in")]);
    world.add(column().with([faint, text("last")]));
    let layer = view(NodeKind::Layer).fill(RED).with([text("above")]);
    world.add(layer);
    let notes = everything(&mut world);
    let order: Vec<&str> = notes.order.iter().map(String::as_str).collect();
    assert_eq!(
        order,
        [
            "open 0.5",
            "fill 0000ffff",
            "text",
            "close",
            "text",
            "layer",
            "fill ff0000ff",
            "text"
        ]
    );
}

/// A box that is combined with what is behind it is a group of its own, also with nothing in it.
#[test]
fn a_blend_is_told() {
    let mut world = terminal(20, 6);
    let blend = |blend: Blend| Value::Enum(blend as u8);
    let plain = view(NodeKind::Box).fill(RED).size(16.0, 16.0);
    let darker = plain.clone().p(PropId::Blend, blend(Blend::Darken));
    world.add(column().with([plain.p(PropId::Blend, blend(Blend::Normal)), darker]));
    let notes = everything(&mut world);
    let order: Vec<&str> = notes.order.iter().map(String::as_str).collect();
    assert_eq!(
        order,
        ["fill ff0000ff", "open 1 Darken", "fill ff0000ff", "close"]
    );
}

#[test]
fn the_focus_comes_last() {
    let mut world = terminal(20, 6);
    let button = view(NodeKind::Row)
        .size(80.0, 16.0)
        .fill(BLUE)
        .p(PropId::Focusable, Value::Bool(true))
        .p(PropId::FocusRing, Value::Color(RED))
        .on(EventId::Click)
        .with([text("Save")]);
    let button = world.add(button);
    world.frame();
    world.scene.focus(Some(button), true);
    let notes = everything(&mut world);
    assert_eq!(notes.focus, [cells(0, 0, 10, 1)]);
    assert_eq!(notes.order.last().map(String::as_str), Some("focus"));
}

/// A line is all that a button in a terminal needs, and the focus is shown in it, also where a scroll cuts off what is
/// around it.
#[test]
fn a_button_in_one_line_is_large_enough() {
    let button = |name: &str| {
        view(NodeKind::Row)
            .size(16.0, 16.0)
            .fill(0xdddd_ddff)
            .p(PropId::Focusable, Value::Bool(true))
            .p(PropId::FocusRing, Value::Color(RED))
            .on(EventId::Click)
            .on(EventId::Key)
            .with([text(name)])
    };
    let buttons = || view(NodeKind::Scroll).with([row().with([button("A"), button("B")])]);
    let mut world = terminal(20, 6);
    world.add(buttons());
    world.frame();
    let found = world.scene.problems(Checks::default());
    assert!(found.is_empty(), "{found:?}");
    // In a window, both are too small, and their rings are cut off.
    let mut world = World::new(160.0, 96.0);
    world.add(buttons());
    world.frame();
    let found = world.scene.problems(Checks::default());
    for kind in [ProblemKind::Small, ProblemKind::FocusRing] {
        assert!(
            found.iter().any(|problem| problem.kind == kind),
            "{found:?}"
        );
    }
}

#[test]
fn a_field_shows_its_cursor_and_what_is_selected() {
    let mut world = terminal(20, 3);
    let field = world.add(
        view(NodeKind::TextInput)
            .size(160.0, 16.0)
            .p(PropId::Value, super::string("a漢b")),
    );
    world.frame();
    world.scene.focus(Some(field), true);
    world.frame();
    let mut press = |named, shift| {
        let mut key = Key {
            named,
            ..Key::default()
        };
        key.modifiers.shift = shift;
        world.input(Input::Key { time: 0.0, key });
    };
    press(NamedKey::Home, false);
    press(NamedKey::Right, false);
    press(NamedKey::Right, true);
    let notes = everything(&mut world);
    assert_eq!(notes.tints, [cells(1, 0, 3, 1)]);
}

#[test]
fn a_scroll_moves_by_lines() {
    let mut world = terminal(20, 5);
    let lines = (0..30).map(|n| text(&format!("Line {n}")));
    let list = view(NodeKind::Scroll)
        .p(PropId::Axis, Value::Enum(Axis::Vertical as u8))
        .size(160.0, 80.0);
    let list: NodeId = world.add(list.with([column().with(lines)]));
    world.frame();
    world.scene.scroll_to(list, Point::new(0.0, 45.0));
    let frame = world.frame();
    assert!(
        frame.moves.iter().all(|m| m.y % 16 == 0 && m.y != 0),
        "{frame:?}"
    );
    let notes = look_at(&world, world.scene.window.pixels());
    assert_eq!(line(&notes, 0), "Line 3");
    assert_eq!(line(&notes, 4), "Line 7");
    assert_eq!(notes.bars.len(), 1);
    let bar = notes.bars[0];
    assert!(
        bar.from > 0.4 && bar.to < 2.1 && bar.to - bar.from > 0.5,
        "{bar:?}"
    );
}

/// What shows the focus is over what is in a view, and stays there when that moves.
#[test]
fn the_focus_does_not_move_with_what_scrolls() {
    let mut world = terminal(20, 5);
    let lines = (0..30).map(|n| text(&format!("Line {n}")));
    let list = view(NodeKind::Scroll)
        .size(160.0, 80.0)
        .p(PropId::Focusable, Value::Bool(true))
        .p(PropId::FocusRing, Value::Color(RED));
    let list = world.add(list.with([column().with(lines)]));
    world.frame();
    world.scene.focus(Some(list), true);
    world.frame();
    world.scene.scroll_to(list, Point::new(0.0, 32.0));
    let damage = world.frame().damage;
    let is_new = |y: i32| damage.iter().any(|d| d.top <= y && d.bottom >= y + 16);
    assert!((0..5).all(|line| is_new(line * 16)), "{damage:?}");
}

#[test]
fn alignment_in_the_middle_goes_to_a_cell() {
    let mut world = terminal(21, 4);
    let bar = row()
        .size(168.0, 32.0)
        .p(PropId::Align, Value::Enum(Align::Center as u8))
        .p(PropId::Justify, Value::Enum(Justify::Center as u8));
    let word = text("four").p(PropId::Height, px(16.0));
    world.add(bar.with([word]));
    let notes = everything(&mut world);
    // There is no middle, so it is a little before it.
    assert_eq!(notes.letters[0].0, 8);
}

/// Programs start before they know what kind of terminal they are in.
#[test]
fn a_terminal_turns_out_to_be_another_one() {
    let fonts = |(width, height, joins)| {
        FontDb::cells(Cells {
            width,
            height,
            joins,
        })
    };
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} and others";
    let show = |world: &mut World| {
        let field = view(NodeKind::TextInput)
            .p(PropId::Value, super::string(family))
            .size(90.0, 20.0);
        let some = [text(family), field, text("short").size(61.0, 33.0)];
        world.add(column().color(BLUE).f(PropId::Gap, 9.0).with(some));
    };
    let usual = (8.0, 16.0, false);
    for after in [(8.0, 16.0, true), (10.0, 20.0, false), (7.0, 15.0, true)] {
        let mut world = World::with(fonts(usual), 240.0, 160.0);
        show(&mut world);
        let before = everything(&mut world);
        *world.scene.fonts() = fonts(after);
        world.scene.fonts_changed();
        let notes = everything(&mut world);
        let mut other = World::with(fonts(after), 240.0, 160.0);
        show(&mut other);
        let expected = everything(&mut other);
        assert_ne!(before.letters, expected.letters);
        assert_eq!(notes.letters, expected.letters);
        assert_eq!(notes.boxes, expected.boxes);
        let dump = |world: &World| world.scene.dump(world.scene.root());
        assert_eq!(dump(&world), dump(&other));
    }
}

#[test]
fn parts_of_a_text_have_a_background() {
    let mut world = terminal(12, 3);
    let span = |words: &str| view(NodeKind::Span).p(PropId::Text, super::string(words));
    let words = [span("Read "), span("the whole book").fill(BLUE), span(".")];
    world.add(text("").with(words));
    let notes = everything(&mut world);
    let filled: Vec<_> = notes.boxes.iter().map(|(area, _)| area.edges).collect();
    // The space at the end of the line hangs past it.
    assert_eq!(filled, [cells(5, 0, 8, 1), cells(0, 1, 10, 2)]);
    assert_eq!(notes.order[0], format!("fill {BLUE:08x}"));
}

#[test]
fn where_a_link_leads_is_painted() {
    let mut world = terminal(20, 3);
    let inner = view(NodeKind::Span)
        .p(PropId::Text, super::string("inner"))
        .slot(PropId::Href, 0);
    let links = [text("outer").slot(PropId::Href, 0), text("").with([inner])];
    let all = world.add(column().with(links));
    world.frame();
    let outer = world.child(all, 0);
    let inner = world.child(world.child(all, 1), 0);
    for (node, line) in [(outer, 0), (inner, 16)] {
        world.set(node, 0, super::string("/there"));
        let frame = world.frame();
        let covers = |r: &IRect| r.top <= line && r.bottom >= line + 16 && r.right >= 40;
        assert!(frame.damage.iter().any(covers), "{:?}", frame.damage);
    }
}

#[test]
fn spaces_at_the_end_of_a_line_are_not_painted() {
    let mut world = terminal(20, 5);
    let words = |words: &str| text(words).p(PropId::Underline, Value::Bool(true));
    let all = [words(" \t "), words("one  two  "), words("wrapped here")];
    world.add(column().p(PropId::Width, px(64.0)).with(all));
    let notes = everything(&mut world);
    let letters = |line: i32| -> Vec<(i32, &str)> {
        let own = notes.letters.iter().filter(|l| l.1 == line);
        own.map(|l| (l.0, l.2.as_str())).collect()
    };
    assert_eq!(letters(0), []);
    let own = ["o", "n", "e", " ", " ", "t", "w", "o"];
    assert_eq!(letters(1), (0..).zip(own).collect::<Vec<_>>());
    assert_eq!(letters(2).last(), Some(&(6, "d")));
    assert_eq!(line(&notes, 3), "here");
}

/// Its border is painted on the letters, because there is no line for it. It still moves with the box.
#[test]
fn the_border_of_a_single_line_moves() {
    let mut world = terminal(20, 3);
    let line = row()
        .border(1.0, RED)
        .p(PropId::Height, px(16.0))
        .slot(PropId::Width, 0);
    let node = world.add(line);
    world.set(node, 0, px(80.0));
    let notes = everything(&mut world);
    assert_eq!(notes.borders.len(), 1);
    world.set(node, 0, px(96.0));
    let frame = world.frame();
    // Where the line at the end was, and where it is.
    for x in [72, 88] {
        let covers = |r: &IRect| r.left <= x && r.right >= x + 8 && r.top <= 0 && r.bottom >= 16;
        assert!(frame.damage.iter().any(covers), "{:?}", frame.damage);
    }
}

/// It is in the line of the mouse, in front of all others, and those have made room.
#[test]
fn what_is_carried_goes_from_line_to_line() {
    let mut world = terminal(20, 5);
    let name = |name: &str| row().carry(1).with([text(name)]);
    let list = column().size(160.0, 80.0).takes(1, 1);
    world.add(list.with(["one", "two", "three"].map(name)));
    world.frame();
    let mut mouse = |action: PointerAction, to: f32| {
        world.input(Input::Pointer {
            time: world.now,
            action,
            position: Point::new(12.0, to * 16.0 + 8.0),
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        });
        for _ in 0..3 {
            world.frame();
            world.now += 2000.0;
        }
        let notes = everything(&mut world);
        [0, 1, 2, 3].map(|at| line(&notes, at))
    };
    assert_eq!(mouse(PointerAction::Down, 0.0), ["one", "two", "three", ""]);
    assert_eq!(mouse(PointerAction::Move, 1.0), ["two", "one", "three", ""]);
    assert_eq!(mouse(PointerAction::Move, 2.0), ["two", "three", "one", ""]);
}
