//! What can be smaller than its content, and what has no say in how large its place is. Boxes worked out by hand.

use mosaic_abi::NodeKind::{self, *};
use mosaic_abi::{Align, Axis, Extent};
use mosaic_layout::{Edges, LayoutStyle, Limit, Size, Tracks};

mod common;
use common::{Arena, Program};

const FILL: Extent = Extent::Fill(1.0);

fn plain() -> LayoutStyle {
    LayoutStyle::default()
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        width: Extent::Px(width),
        height: Extent::Px(height),
        ..plain()
    }
}

fn cuts() -> LayoutStyle {
    LayoutStyle {
        clip: true,
        ..plain()
    }
}

fn fills() -> LayoutStyle {
    LayoutStyle {
        fill: 1.0,
        ..plain()
    }
}

fn aligned(align: Align) -> LayoutStyle {
    LayoutStyle {
        align: Some(align),
        ..plain()
    }
}

fn root(kind: NodeKind, style: LayoutStyle) -> Arena {
    let mut arena = Arena::default();
    arena.add(None, kind, style);
    arena
}

/// Lays a tree out in a window of 300 by 200, and gives the sizes of these nodes.
fn sizes<const N: usize>(arena: &Arena, of: [u32; N]) -> [(f32, f32); N] {
    let arena = arena.fresh();
    arena.layout(0, Size::new(300.0, 200.0), false);
    of.map(|id| (arena.rect(id).width, arena.rect(id).height))
}

#[test]
fn what_is_cut_makes_room_in_a_column() {
    // A list that is cut above a line of text.
    let mut arena = root(Column, sized(100.0, 200.0));
    let list = arena.add(Some(0), Box, cuts());
    let lines = arena.add(Some(list), Column, plain());
    for _ in 0..20 {
        arena.add(Some(lines), Box, sized(10.0, 24.0));
    }
    let status = arena.add(Some(0), Box, sized(100.0, 20.0));
    assert_eq!(
        sizes(&arena, [list, lines, status]),
        // A box stretches what is in it.
        [(100.0, 180.0), (100.0, 180.0), (100.0, 20.0)]
    );
    // Also through views that pass their height on, and where the window decides.
    arena.style_mut(0).width = Extent::Auto;
    arena.style_mut(0).height = FILL;
    assert_eq!(sizes(&arena, [0, list])[0].1, 200.0);
    let inner = arena.fresh();
    let mut arena = root(Column, plain());
    let page = arena.add(Some(0), Column, fills());
    let list = arena.add(Some(page), Box, cuts());
    arena.add(Some(list), Box, sized(10.0, 480.0));
    let status = arena.add(Some(0), Box, sized(100.0, 20.0));
    assert_eq!(
        sizes(&arena, [page, list, status]).map(|size| size.1),
        [180.0, 180.0, 20.0]
    );
    // It keeps its padding and border, and a least height that is said.
    arena.style_mut(list).pad = Edges::all(3.0);
    arena.style_mut(0).height = Extent::Px(22.0);
    assert_eq!(sizes(&arena, [list])[0].1, 6.0);
    arena.style_mut(list).min_height = Limit::px(50.0);
    assert_eq!(sizes(&arena, [list])[0].1, 50.0);
    // Without `clip` nothing gives way.
    let mut whole = inner;
    whole.style_mut(1).clip = false;
    assert_eq!(sizes(&whole, [1])[0].1, 480.0);
}

#[test]
fn what_is_cut_makes_room_in_a_row() {
    let mut arena = root(Row, sized(100.0, 50.0));
    let words = arena.add(Some(0), Box, cuts());
    let text = arena.text(words, &[90.0]);
    let icon = arena.add(Some(0), Box, sized(40.0, 10.0));
    let [(words_width, _), (_, _), (icon_width, _)] = sizes(&arena, [words, text, icon]);
    assert_eq!((words_width, icon_width), (60.0, 40.0));
    arena.style_mut(words).clip = false;
    assert_eq!(sizes(&arena, [words])[0].0, 90.0);
    // It isn't stretched in a row as a scroll is, so a round picture stays round.
    let mut arena = root(Row, sized(100.0, 50.0));
    let face = arena.add(Some(0), Box, cuts());
    arena.add(Some(face), Box, sized(20.0, 20.0));
    let list = arena.add(Some(0), Scroll, plain());
    arena.add(Some(list), Box, sized(20.0, 20.0));
    assert_eq!(sizes(&arena, [face, list]), [(20.0, 20.0), (20.0, 50.0)]);
}

#[test]
fn a_row_gives_way_only_with_what_it_stretches() {
    let mut arena = root(Column, sized(100.0, 60.0));
    let row = arena.add(Some(0), Row, aligned(Align::Stretch));
    let cut = arena.add(Some(row), Box, cuts());
    arena.add(Some(cut), Box, sized(20.0, 90.0));
    let status = arena.add(Some(0), Box, sized(20.0, 20.0));
    let heights = |arena: &Arena| sizes(arena, [row, cut, status]).map(|size| size.1);
    assert_eq!(heights(&arena), [40.0, 40.0, 20.0]);
    // In the middle it would stick out of a lower row, above and below.
    arena.style_mut(row).align = Some(Align::Center);
    assert_eq!(heights(&arena), [90.0, 90.0, 20.0]);
}

#[test]
fn a_field_with_several_lines_keeps_one() {
    let mut arena = root(Column, sized(100.0, 90.0));
    let field = arena.add(Some(0), TextInput, plain());
    let node = &mut arena.nodes[field as usize];
    node.words.widths = vec![60.0; 5];
    node.words.height = 16.0;
    node.one_line = Some(16.0);
    node.style.pad = Edges::all(4.0);
    let below = arena.add(Some(0), Box, sized(10.0, 30.0));
    let field_height = |arena: &Arena| sizes(arena, [field])[0].1;
    assert_eq!(field_height(&arena), 60.0);
    arena.style_mut(below).height = Extent::Px(80.0);
    assert_eq!(field_height(&arena), 24.0);
    // One that has a single line is always as high as that.
    arena.nodes[field as usize].one_line = None;
    assert_eq!(field_height(&arena), 88.0);
}

#[test]
fn a_field_that_is_lower_than_a_line_stands_on_its_edge() {
    let mut arena = root(Row, aligned(Align::Baseline));
    let word = arena.text(0, &[30.0]);
    // It is found through views around it, too.
    let around = arena.add(Some(0), Column, plain());
    let field = arena.add(Some(around), TextInput, sized(50.0, 6.0));
    let words = &mut arena.nodes[field as usize].words;
    words.widths = vec![30.0];
    (words.height, words.ascent) = (16.0, 12.0);
    let top = |arena: &Arena| {
        let arena = arena.fresh();
        arena.layout(0, Size::new(300.0, 200.0), false);
        arena.rect(around).y - arena.rect(word).y
    };
    // One line stays in the middle, here 5px above the field.
    assert_eq!(top(&arena), 5.0);
    arena.nodes[field as usize].one_line = Some(16.0);
    assert_eq!(top(&arena), 6.0);
    arena.style_mut(field).height = Extent::Px(14.0);
    assert_eq!(top(&arena), 0.0);
}

#[test]
fn what_fills_a_box_is_as_large_as_the_rest() {
    let mut arena = root(Column, aligned(Align::Start));
    let card = arena.add(Some(0), Box, plain());
    let cover = arena.add(Some(card), Box, fills());
    arena.add(Some(cover), Box, sized(200.0, 100.0));
    // Alone it makes the box fill.
    assert_eq!(sizes(&arena, [card])[0], (300.0, 200.0));
    let name = arena.text(card, &[80.0]);
    assert_eq!(sizes(&arena, [card, cover, name]), [(80.0, 16.0); 3]);
    // Each axis by itself. A bar at the side is as high as the text, and its width counts.
    *arena.style_mut(cover) = LayoutStyle {
        width: Extent::Px(120.0),
        height: FILL,
        ..plain()
    };
    assert_eq!(sizes(&arena, [card, cover]), [(120.0, 16.0), (120.0, 16.0)]);
    // What it says about its least size still holds.
    *arena.style_mut(cover) = LayoutStyle {
        min_height: Limit::px(40.0),
        ..fills()
    };
    assert_eq!(sizes(&arena, [card, cover]), [(80.0, 40.0); 2]);
    // In a grid each cell has its own size, as before.
    let mut arena = root(Column, aligned(Align::Start));
    let grid = arena.add(Some(0), Grid, plain());
    arena.style_mut(grid).columns = mosaic_layout::Tracks::List([Extent::Hug].into());
    let wide = arena.add(Some(grid), Box, fills());
    arena.add(Some(wide), Box, sized(200.0, 100.0));
    arena.text(grid, &[80.0]);
    assert_eq!(sizes(&arena, [wide]), [(200.0, 100.0)]);
}

#[test]
fn a_long_word_breaks_where_a_text_has_its_line_for_itself() {
    let mut arena = root(Column, sized(120.0, 100.0));
    arena.style_mut(0).align = Some(Align::Center);
    let word = arena.text(0, &[173.0]);
    for kind in [Column, Box, Grid] {
        arena.nodes[0].kind = Some(kind);
        assert_eq!(sizes(&arena, [word])[0].0, 120.0, "{kind:?}");
    }
    // Beside others it is the least that a text needs, as far as that fits the line.
    let icon = arena.add(Some(0), Box, sized(24.0, 24.0));
    let widths = |arena: &Arena| sizes(arena, [word, icon]).map(|size| size.0);
    for kind in [Row, Flow] {
        arena.nodes[0].kind = Some(kind);
        for style in [plain(), fills()] {
            *arena.style_mut(word) = style;
            assert_eq!(widths(&arena), [120.0, 24.0], "{kind:?}");
            arena.style_mut(word).max_width = Limit::px(150.0);
            assert_eq!(widths(&arena), [150.0, 24.0], "{kind:?}");
        }
        *arena.style_mut(word) = plain();
        arena.nodes[word as usize].words.widths = vec![70.0, 70.0];
        let left = if kind == Row { 96.0 } else { 120.0 };
        assert_eq!(widths(&arena), [left, 24.0], "{kind:?}");
        arena.nodes[word as usize].words.widths = vec![173.0];
    }
    // There is room without end along a scroll.
    arena.nodes[0].kind = Some(Scroll);
    arena.style_mut(0).axis = Axis::Horizontal;
    assert_eq!(widths(&arena), [173.0, 24.0]);
}

#[test]
fn the_line_of_a_field_is_in_its_middle() {
    let mut arena = root(Row, aligned(Align::Baseline));
    let label = arena.text(0, &[30.0]);
    let field = arena.add(Some(0), TextInput, sized(100.0, 48.0));
    let node = &mut arena.nodes[field as usize];
    node.words.widths = vec![60.0];
    node.words.height = 16.0;
    node.words.ascent = 12.0;
    node.style.pad.top = 10.0;
    let ys = |arena: &Arena| {
        let arena = arena.fresh();
        arena.layout(0, Size::new(300.0, 200.0), false);
        [label, field].map(|id| arena.rect(id).y)
    };
    // 10 and 22 above a line of 16.
    assert_eq!(ys(&arena), [21.0, 0.0]);
    // Also in one that is lower than its line, and where the field stands in something else.
    arena.style_mut(field).height = Extent::Px(20.0);
    assert_eq!(ys(&arena), [7.0, 0.0]);
    arena.style_mut(field).height = Extent::Px(48.0);
    arena.nodes[0].kind = Some(Grid);
    arena.style_mut(0).columns = Tracks::Count(2);
    assert_eq!(ys(&arena), [21.0, 0.0]);
    arena.nodes[0].kind = Some(Row);
    // With several lines the first one is at the top.
    arena.nodes[field as usize].one_line = Some(16.0);
    assert_eq!(ys(&arena), [10.0, 0.0]);
}

#[test]
fn a_layer_beside_a_view_hugs() {
    let mut arena = root(Column, plain());
    let menu = arena.add(Some(0), Layer, plain());
    let entry = arena.add(Some(menu), Row, plain());
    arena.text(entry, &[70.0]);
    arena.add(Some(entry), Box, fills());
    let list = arena.add(Some(menu), Scroll, fills());
    arena.add(Some(list), Box, sized(20.0, 60.0));
    // In the middle of the window it fills that.
    assert_eq!(sizes(&arena, [menu]), [(300.0, 200.0)]);
    arena.style_mut(menu).beside = true;
    assert_eq!(sizes(&arena, [menu, entry]), [(70.0, 76.0), (70.0, 16.0)]);
    arena.style_mut(menu).width = FILL;
    assert_eq!(sizes(&arena, [menu, entry])[1].0, 300.0);
    // Never wider than the window.
    arena.style_mut(menu).width = Extent::Auto;
    arena.text(menu, &[400.0]);
    assert_eq!(sizes(&arena, [menu, entry])[1].0, 300.0);
}

#[test]
fn a_program_that_takes_all_the_height_hugs_what_it_placed() {
    let mut arena = root(Column, plain());
    let one_of = arena.add(Some(0), Custom, plain());
    arena.nodes[one_of as usize].program = Program::Whole;
    arena.style_mut(one_of).pad = Edges::all(2.0);
    let shown = arena.text(one_of, &[40.0, 40.0]);
    // Not placed, and so without a say.
    let other = arena.add(Some(one_of), Box, sized(10.0, 170.0));
    let below = arena.text(0, &[40.0]);
    let all = sizes(&arena, [one_of, shown, below]);
    assert_eq!(all, [(300.0, 20.0), (296.0, 16.0), (300.0, 16.0)]);
    assert_eq!(sizes(&arena, [other]), [(0.0, 0.0)]);
    // With a height of its own it hears that one.
    arena.style_mut(one_of).fill = 1.0;
    assert_eq!(sizes(&arena, [one_of, shown])[1].1, 180.0);
}

#[test]
fn padding_is_added_to_an_icon() {
    let mut arena = root(Row, sized(200.0, 100.0));
    let icon = arena.add(Some(0), Icon, plain());
    arena.nodes[icon as usize].picture = Size::new(32.0, 32.0);
    arena.style_mut(icon).pad = Edges::xy(16.0, 4.0);
    assert_eq!(sizes(&arena, [icon]), [(64.0, 40.0)]);
    arena.style_mut(icon).height = Extent::Px(28.0);
    assert_eq!(sizes(&arena, [icon]), [(60.0, 36.0)]);
    arena.style_mut(icon).width = Extent::Px(20.0);
    assert_eq!(sizes(&arena, [icon]), [(52.0, 36.0)]);
}

#[test]
fn the_window_has_a_height() {
    let mut arena = root(Box, plain());
    arena.style_mut(0).width = Extent::Ratio(1.0);
    arena.style_mut(0).height = Extent::Ratio(1.0);
    let list = arena.add(Some(0), Scroll, plain());
    *arena.style_mut(list) = LayoutStyle {
        width: Extent::Ratio(1.0),
        height: Extent::Ratio(1.0),
        axis: Axis::Vertical,
        ..plain()
    };
    arena.add(Some(list), Box, sized(20.0, 960.0));
    assert_eq!(sizes(&arena, [0, list]), [(300.0, 200.0); 2]);
}
