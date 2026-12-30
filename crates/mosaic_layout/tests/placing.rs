//! What happens after layout: scrolling, views that stick, layers, and cells of terminals.

use mosaic_abi::{Align, Anchor, Axis, Extent, NodeKind, Sticky};
use mosaic_layout::{
    Cell, Edges, LayoutStyle, Limit, Placement, Point, Rect, Size, Tracks, content_size,
    place_layer, stick, sticky_shift,
};

mod common;
use common::Arena;

fn block(arena: &mut Arena, parent: u32, width: f32, height: f32) -> u32 {
    let style = LayoutStyle {
        width: Extent::Px(width),
        height: Extent::Px(height),
        ..LayoutStyle::default()
    };
    arena.add(Some(parent), NodeKind::Canvas, style)
}

/// A scroll of 100 x 80 with padding and a border.
fn scroll(axis: Axis) -> Arena {
    let mut arena = Arena::default();
    arena.add(
        None,
        NodeKind::Scroll,
        LayoutStyle {
            width: Extent::Px(100.0),
            height: Extent::Px(80.0),
            pad: Edges {
                top: 1.0,
                end: 2.0,
                bottom: 3.0,
                start: 4.0,
            },
            border: Edges {
                top: 5.0,
                end: 6.0,
                bottom: 7.0,
                start: 8.0,
            },
            axis,
            ..LayoutStyle::default()
        },
    );
    arena
}

const WINDOW: Size = Size {
    width: 1000.0,
    height: 1000.0,
};

#[test]
fn content_of_a_scroll() {
    for rtl in [false, true] {
        for axis in [Axis::Vertical, Axis::Horizontal, Axis::Both] {
            let mut arena = scroll(axis);
            arena.layout(0, WINDOW, rtl);
            // At least what is inside the border.
            assert_eq!(content_size(&arena, 0), Size::new(86.0, 68.0), "{axis:?}");
            block(&mut arena, 0, 200.0, 300.0);
            arena.fresh().layout(0, WINDOW, rtl);
            let arena = arena.fresh();
            arena.layout(0, WINDOW, rtl);
            let expected = match axis {
                Axis::Vertical => Size::new(86.0, 304.0),
                Axis::Horizontal => Size::new(206.0, 68.0),
                Axis::Both => Size::new(206.0, 304.0),
            };
            assert_eq!(content_size(&arena, 0), expected, "{axis:?} {rtl}");
        }
    }
}

#[test]
fn nothing_begins_before_the_start_of_a_scroll() {
    for rtl in [false, true] {
        for axis in [Axis::Vertical, Axis::Horizontal, Axis::Both] {
            for align in [Align::Start, Align::Center, Align::End, Align::Stretch] {
                let mut arena = scroll(axis);
                let large = block(&mut arena, 0, 200.0, 300.0);
                let small = block(&mut arena, 0, 10.0, 20.0);
                for id in [large, small] {
                    arena.style_mut(id).align_self = Some(align);
                }
                arena.layout(0, WINDOW, rtl);
                // The room inside is 80 by 64, after 12 and 6 of padding and border.
                let from_start = |id| {
                    let rect = arena.rect(id);
                    let x = if rtl { 100.0 - rect.right() } else { rect.x };
                    Point::new(x, rect.y)
                };
                assert_eq!(
                    from_start(large),
                    Point::new(12.0, 6.0),
                    "{axis:?} {align:?}"
                );
                let left = match align {
                    Align::Center => 0.5,
                    Align::End => 1.0,
                    _ => 0.0,
                };
                let expected = if axis == Axis::Horizontal {
                    Point::new(212.0, 6.0 + 44.0 * left)
                } else {
                    Point::new(12.0 + 70.0 * left, 306.0)
                };
                assert_eq!(from_start(small), expected, "{axis:?} {align:?}");
            }
        }
    }
}

#[test]
fn a_header_sticks_until_its_section_ends() {
    let mut arena = scroll(Axis::Vertical);
    let mut headers = Vec::new();
    for _ in 0..3 {
        let section = arena.add(Some(0), NodeKind::Column, LayoutStyle::default());
        let header = block(&mut arena, section, 50.0, 20.0);
        arena.style_mut(header).sticky = Sticky::Top;
        block(&mut arena, section, 50.0, 100.0);
        headers.push(header);
    }
    arena.layout(0, WINDOW, false);
    let shifts = |y: f32| -> Vec<f32> {
        headers
            .iter()
            .map(|&id| {
                let shift = sticky_shift(&arena, id, Point::new(0.0, y), false);
                assert_eq!(shift.x, 0.0);
                shift.y
            })
            .collect()
    };
    // The first section starts below 1 px of padding.
    assert_eq!(shifts(0.0), [0.0, 0.0, 0.0]);
    assert_eq!(shifts(1.0), [0.0, 0.0, 0.0]);
    assert_eq!(shifts(41.0), [40.0, 0.0, 0.0]);
    // It is pushed out by the end of its section.
    assert_eq!(shifts(111.0), [100.0, 0.0, 0.0]);
    assert_eq!(shifts(131.0), [100.0, 10.0, 0.0]);
}

#[test]
fn sticking_to_other_edges() {
    let around = Rect::new(0.0, 0.0, 500.0, 500.0);
    let view = Rect::new(200.0, 200.0, 50.0, 20.0);
    let seen = |x, y| Rect::new(x, y, 100.0, 100.0);
    assert_eq!(
        stick(Sticky::Off, view, around, seen(300.0, 300.0), false),
        Point::default()
    );
    assert_eq!(
        stick(Sticky::Bottom, view, around, seen(0.0, 50.0), false),
        Point::new(0.0, -70.0)
    );
    assert_eq!(
        stick(Sticky::Bottom, view, around, seen(0.0, 150.0), false),
        Point::default()
    );
    assert_eq!(
        stick(Sticky::Start, view, around, seen(230.0, 0.0), false),
        Point::new(30.0, 0.0)
    );
    assert_eq!(
        stick(Sticky::End, view, around, seen(80.0, 0.0), false),
        Point::new(-70.0, 0.0)
    );
    assert_eq!(
        stick(Sticky::Start, view, around, seen(80.0, 0.0), true),
        Point::new(-70.0, 0.0)
    );
    assert_eq!(
        stick(Sticky::End, view, around, seen(230.0, 0.0), true),
        Point::new(30.0, 0.0)
    );
    // It never leaves its parent.
    assert_eq!(
        stick(Sticky::Start, view, around, seen(900.0, 0.0), false),
        Point::new(250.0, 0.0)
    );
    assert_eq!(
        stick(Sticky::Bottom, view, around, seen(0.0, -900.0), false),
        Point::new(0.0, -200.0)
    );
}

#[test]
fn only_the_nearest_scroll_makes_a_view_stick() {
    let mut arena = scroll(Axis::Vertical);
    let sideways = arena.add(
        Some(0),
        NodeKind::Scroll,
        LayoutStyle {
            axis: Axis::Horizontal,
            ..LayoutStyle::default()
        },
    );
    let inside = block(&mut arena, sideways, 50.0, 20.0);
    block(&mut arena, 0, 50.0, 500.0);
    arena.style_mut(inside).sticky = Sticky::Top;
    arena.layout(0, WINDOW, false);
    assert_eq!(
        sticky_shift(&arena, inside, Point::new(0.0, 60.0), false),
        Point::default()
    );
    arena.style_mut(inside).sticky = Sticky::Off;
    arena.style_mut(sideways).sticky = Sticky::Top;
    assert_eq!(
        sticky_shift(&arena, sideways, Point::new(0.0, 60.0), false),
        Point::new(0.0, 59.0)
    );
}

#[test]
fn what_sticks_moves_what_sticks_in_it() {
    let mut arena = scroll(Axis::Vertical);
    let outer = arena.add(Some(0), NodeKind::Column, LayoutStyle::default());
    block(&mut arena, outer, 50.0, 10.0);
    let inner = block(&mut arena, outer, 50.0, 10.0);
    block(&mut arena, outer, 50.0, 20.0);
    block(&mut arena, 0, 50.0, 300.0);
    arena.style_mut(outer).sticky = Sticky::Top;
    arena.style_mut(inner).sticky = Sticky::Top;
    arena.layout(0, WINDOW, false);
    let shift = |id: u32, y: f32| sticky_shift(&arena, id, Point::new(0.0, y), false);
    // There is 1 px of padding above the outer one, and the inner one is 10 px further down in it.
    for y in [0.0, 1.0, 6.0, 16.0, 200.0] {
        assert_eq!(shift(outer, y), Point::new(0.0, (y - 1.0).max(0.0)));
        // It is in sight already where the outer one has taken it.
        assert_eq!(shift(inner, y), Point::default());
    }
    // At the end of the content the outer one stops, and the inner one goes on to its own end.
    let end = 1.0 + 40.0 + 300.0;
    assert_eq!(shift(outer, end - 10.0), Point::new(0.0, 300.0));
    assert_eq!(shift(inner, end - 10.0), Point::new(0.0, 20.0));
}

fn place(anchor: Anchor, size: [f32; 2], parent: [f32; 4], gap: f32, rtl: bool) -> Placement {
    place_layer(
        anchor,
        Size::new(size[0], size[1]),
        Rect::new(parent[0], parent[1], parent[2], parent[3]),
        Point::new(300.0, 200.0),
        Size::new(400.0, 300.0),
        gap,
        rtl,
    )
}

#[test]
fn layers_next_to_their_parent() {
    let parent = [100.0, 100.0, 80.0, 20.0];
    let at = |anchor, rtl| {
        let placed = place(anchor, [60.0, 50.0], parent, 5.0, rtl);
        assert!(!placed.flipped);
        [placed.at.x, placed.at.y]
    };
    assert_eq!(at(Anchor::Below, false), [100.0, 125.0]);
    assert_eq!(at(Anchor::BelowCenter, false), [110.0, 125.0]);
    assert_eq!(at(Anchor::BelowEnd, false), [120.0, 125.0]);
    assert_eq!(at(Anchor::Above, false), [100.0, 45.0]);
    assert_eq!(at(Anchor::AboveCenter, false), [110.0, 45.0]);
    assert_eq!(at(Anchor::After, false), [185.0, 100.0]);
    assert_eq!(at(Anchor::Before, false), [35.0, 100.0]);
    assert_eq!(at(Anchor::Pointer, false), [305.0, 200.0]);
    assert_eq!(at(Anchor::Below, true), [120.0, 125.0]);
    assert_eq!(at(Anchor::BelowEnd, true), [100.0, 125.0]);
    assert_eq!(at(Anchor::After, true), [35.0, 100.0]);
    assert_eq!(at(Anchor::Before, true), [185.0, 100.0]);
    assert_eq!(at(Anchor::Pointer, true), [235.0, 200.0]);
}

#[test]
fn layers_along_the_window() {
    let at = |anchor, rtl| {
        let placed = place(anchor, [100.0, 50.0], [0.0; 4], 10.0, rtl).at;
        [placed.x, placed.y]
    };
    assert_eq!(at(Anchor::Window, false), [150.0, 125.0]);
    assert_eq!(at(Anchor::WindowTop, false), [150.0, 10.0]);
    assert_eq!(at(Anchor::WindowBottom, false), [150.0, 240.0]);
    assert_eq!(at(Anchor::WindowStart, false), [10.0, 125.0]);
    assert_eq!(at(Anchor::WindowEnd, false), [290.0, 125.0]);
    assert_eq!(at(Anchor::WindowTopEnd, false), [290.0, 10.0]);
    assert_eq!(at(Anchor::WindowBottomEnd, false), [290.0, 240.0]);
    assert_eq!(at(Anchor::WindowTopStart, false), [10.0, 10.0]);
    assert_eq!(at(Anchor::WindowBottomStart, false), [10.0, 240.0]);
    assert_eq!(at(Anchor::WindowStart, true), [290.0, 125.0]);
    assert_eq!(at(Anchor::WindowTopStart, true), [290.0, 10.0]);
    assert_eq!(at(Anchor::WindowBottomEnd, true), [10.0, 240.0]);
}

#[test]
fn layers_flip_and_stay_in_the_window() {
    // No room below, and more above.
    let placed = place(
        Anchor::Below,
        [60.0, 120.0],
        [100.0, 200.0, 80.0, 20.0],
        5.0,
        false,
    );
    assert_eq!(
        placed,
        Placement {
            at: Point::new(100.0, 75.0),
            flipped: true
        }
    );
    // No room on either side: where there is more, moved into the window.
    let placed = place(
        Anchor::Below,
        [60.0, 250.0],
        [100.0, 100.0, 80.0, 20.0],
        0.0,
        false,
    );
    assert_eq!(
        placed,
        Placement {
            at: Point::new(100.0, 50.0),
            flipped: false
        }
    );
    let placed = place(
        Anchor::After,
        [150.0, 20.0],
        [300.0, 100.0, 80.0, 20.0],
        0.0,
        false,
    );
    assert_eq!(
        placed,
        Placement {
            at: Point::new(150.0, 100.0),
            flipped: true
        }
    );
    // Mirrored, the same happens on the other side.
    let placed = place(
        Anchor::After,
        [150.0, 20.0],
        [20.0, 100.0, 80.0, 20.0],
        0.0,
        true,
    );
    assert_eq!(
        placed,
        Placement {
            at: Point::new(100.0, 100.0),
            flipped: true
        }
    );
    // Larger than the window: the top start corner shows.
    let huge = |rtl| place(Anchor::Window, [500.0, 900.0], [0.0; 4], 0.0, rtl).at;
    assert_eq!(huge(false), Point::new(0.0, 0.0));
    assert_eq!(huge(true), Point::new(-100.0, 0.0));
}

#[test]
fn a_layer_hugs_within_the_window() {
    let mut arena = Arena::default();
    let root = arena.add(None, NodeKind::Row, LayoutStyle::default());
    arena.text(root, &[10.0]);
    let layer = arena.add(Some(root), NodeKind::Layer, LayoutStyle::default());
    let text = arena.text(layer, &[60.0; 3]);
    let scroll = arena.add(Some(layer), NodeKind::Scroll, LayoutStyle::default());
    block(&mut arena, scroll, 10.0, 500.0);
    arena.layout(root, Size::new(300.0, 100.0), false);
    // The layer takes no space in the row.
    assert_eq!(arena.rect(root), Rect::new(0.0, 0.0, 300.0, 16.0));
    assert_eq!(arena.rect(layer), Rect::new(0.0, 0.0, 188.0, 100.0));
    assert_eq!(arena.rect(scroll).height, 84.0);
    arena.fresh().layout(root, Size::new(100.0, 100.0), false);
    let arena = arena.fresh();
    arena.layout(root, Size::new(100.0, 100.0), false);
    assert_eq!(arena.rect(layer).width, 100.0);
    assert_eq!(arena.rect(text).height, 48.0);
}

#[test]
fn a_layer_with_a_ratio_keeps_room_for_its_padding() {
    let mut arena = Arena::default();
    let root = arena.add(None, NodeKind::Row, LayoutStyle::default());
    let style = LayoutStyle {
        aspect: 2.0,
        pad: Edges::all(20.0),
        ..LayoutStyle::default()
    };
    let layer = arena.add(Some(root), NodeKind::Layer, style);
    arena.text(layer, &[200.0]);
    // In a window lower than the padding, the padding decides how high it is, and so how wide.
    arena.layout(root, Size::new(300.0, 10.0), false);
    let rect = arena.rect(layer);
    assert_eq!([rect.width, rect.height], [80.0, 40.0]);
    arena.layout(root, Size::new(300.0, 100.0), false);
    let rect = arena.rect(layer);
    assert_eq!([rect.width, rect.height], [200.0, 100.0]);
}

#[test]
fn terminals_round_to_cells() {
    let style = LayoutStyle {
        width: Extent::Px(83.0),
        height: Extent::Px(3.0),
        min_width: Limit::px(4.0),
        pad: Edges::all(8.0),
        border: Edges::all(1.0),
        gap: 11.0,
        columns: Tracks::List([Extent::Px(20.0), Extent::Fill(1.0)].into()),
        rows: Some(vec![Extent::Px(20.0), Extent::Px(50.0), Extent::Hug].into()),
        ..LayoutStyle::default()
    };
    let cells = style.quantized(NodeKind::Grid, Cell::TERMINAL);
    assert_eq!(
        (cells.width, cells.height),
        (Extent::Px(80.0), Extent::Px(16.0))
    );
    assert_eq!(cells.min_width, Limit::px(8.0));
    assert!(!cells.max_width.is_set());
    assert_eq!(cells.pad, Edges::xy(8.0, 16.0));
    assert_eq!(cells.border, Edges::xy(8.0, 16.0));
    assert_eq!(cells.gap, 8.0);
    assert_eq!(
        cells.columns,
        Tracks::List([Extent::Px(24.0), Extent::Fill(1.0)].into())
    );
    let rows = vec![Extent::Px(16.0), Extent::Px(48.0), Extent::Hug];
    assert_eq!(cells.rows, Some(rows.into()));
    // Doing it again changes nothing.
    let twice = cells.quantized(NodeKind::Grid, Cell::TERMINAL);
    assert_eq!(format!("{twice:?}"), format!("{cells:?}"));
    // Nothing stays nothing.
    let nothing = LayoutStyle {
        width: Extent::Px(0.0),
        ..LayoutStyle::default()
    };
    let nothing = nothing.quantized(NodeKind::Row, Cell::TERMINAL);
    assert_eq!(
        (nothing.width, nothing.border),
        (Extent::Px(0.0), Edges::ZERO)
    );
}
