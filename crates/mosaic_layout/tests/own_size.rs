//! What goes by the size of its view has no say in that size. Boxes worked out by hand, and random trees whose content changes.

use mosaic_abi::NodeKind::{self, *};
use mosaic_abi::{Align, Extent};
use mosaic_layout::{Edges, Layout, LayoutStyle, Limit, Rect, Size};

mod common;
use common::{Arena, Choices, Rng, random_node, random_tree_by_size, random_words};

const FILL: Extent = Extent::Fill(1.0);
const WINDOW: Size = Size {
    width: 300.0,
    height: 200.0,
};

fn plain() -> LayoutStyle {
    LayoutStyle::default()
}

fn px(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        width: Extent::Px(width),
        height: Extent::Px(height),
        ..plain()
    }
}

/// `width: .fill`.
fn wide() -> LayoutStyle {
    LayoutStyle {
        width: FILL,
        ..plain()
    }
}

/// `height: .fill`.
fn high() -> LayoutStyle {
    LayoutStyle {
        height: FILL,
        ..plain()
    }
}

fn root(kind: NodeKind, style: LayoutStyle) -> Arena {
    let mut arena = Arena::default();
    arena.add(None, kind, style);
    arena
}

/// A column whose content goes by its width.
fn by_width(arena: &mut Arena, parent: u32, style: LayoutStyle) -> u32 {
    let id = arena.add(Some(parent), Column, style);
    arena.nodes[id as usize].uses_width = true;
    id
}

/// The same with its height.
fn by_height(arena: &mut Arena, parent: u32, style: LayoutStyle) -> u32 {
    let id = arena.add(Some(parent), Column, style);
    arena.nodes[id as usize].uses_height = true;
    id
}

/// The boxes of these nodes in a window of 300 by 200, as x, y, width and height.
fn boxes<const N: usize>(arena: &Arena, of: [u32; N]) -> [[f32; 4]; N] {
    let arena = arena.fresh();
    arena.layout(0, WINDOW, false);
    of.map(|id| {
        let Rect {
            x,
            y,
            width,
            height,
        } = arena.rect(id);
        [x, y, width, height]
    })
}

fn widths<const N: usize>(arena: &Arena, of: [u32; N]) -> [f32; N] {
    boxes(arena, of).map(|b| b[2])
}

fn heights<const N: usize>(arena: &Arena, of: [u32; N]) -> [f32; N] {
    boxes(arena, of).map(|b| b[3])
}

#[test]
fn nothing_gives_it_a_width_where_its_parent_hugs() {
    let mut arena = root(
        Column,
        LayoutStyle {
            width: Extent::Hug,
            ..plain()
        },
    );
    let view = by_width(&mut arena, 0, wide());
    arena.add(Some(view), Box, px(200.0, 10.0));
    assert_eq!(widths(&arena, [0, view]), [0.0, 0.0]);
    // Its padding, its border and its limits count, and what is beside it.
    arena.style_mut(view).pad = Edges::all(5.0);
    arena.style_mut(view).border = Edges::all(1.0);
    assert_eq!(widths(&arena, [0, view]), [12.0, 12.0]);
    arena.style_mut(view).min_width = Limit::px(50.0);
    assert_eq!(widths(&arena, [0, view]), [50.0, 50.0]);
    arena.add(Some(0), Box, px(80.0, 10.0));
    assert_eq!(widths(&arena, [0, view]), [80.0, 80.0]);
}

#[test]
fn it_gets_what_is_left_in_a_row() {
    let mut arena = root(Row, plain());
    let view = by_width(&mut arena, 0, wide());
    arena.add(Some(view), Box, px(500.0, 40.0));
    let after = arena.add(Some(0), Box, px(40.0, 40.0));
    assert_eq!(widths(&arena, [view]), [260.0]);
    assert_eq!(boxes(&arena, [after])[0][0], 260.0);
    // Whatever is between it and the row.
    let mut arena = root(Row, plain());
    let card = arena.add(
        Some(0),
        Box,
        LayoutStyle {
            pad: Edges::all(10.0),
            ..plain()
        },
    );
    let view = by_width(&mut arena, card, wide());
    arena.add(Some(view), Box, px(500.0, 40.0));
    arena.add(Some(0), Box, px(40.0, 40.0));
    assert_eq!(widths(&arena, [card, view]), [260.0, 240.0]);
    // Shares are equal, although each shows more than that.
    let mut arena = root(Row, plain());
    let days: [u32; 3] = std::array::from_fn(|_| {
        let day = arena.add(
            Some(0),
            Column,
            LayoutStyle {
                fill: 1.0,
                ..plain()
            },
        );
        let view = by_width(&mut arena, day, wide());
        arena.add(Some(view), Box, px(300.0, 10.0));
        day
    });
    assert_eq!(widths(&arena, days), [100.0; 3]);
}

#[test]
fn no_ratio_makes_a_width_of_a_height() {
    // Inside of it.
    let mut arena = root(Row, plain());
    let view = by_width(&mut arena, 0, wide());
    arena.add(
        Some(view),
        Box,
        LayoutStyle {
            aspect: 8.0,
            height: Extent::Px(75.0),
            ..plain()
        },
    );
    let after = arena.add(Some(0), Box, px(10.0, 10.0));
    assert_eq!(boxes(&arena, [after])[0][0], 290.0);
    // Its own, with a least height, and with a height where only `fill` says its width.
    let mut arena = root(Row, plain());
    let view = by_width(
        &mut arena,
        0,
        LayoutStyle {
            aspect: 2.0,
            min_height: Limit::px(300.0),
            ..wide()
        },
    );
    arena.add(Some(0), Box, px(10.0, 10.0));
    assert_eq!(widths(&arena, [view]), [290.0]);
    let mut arena = root(Column, plain());
    let view = by_width(
        &mut arena,
        0,
        LayoutStyle {
            aspect: 1.0,
            height: Extent::Px(75.0),
            fill: 1.0,
            ..plain()
        },
    );
    assert_eq!(widths(&arena, [view]), [300.0]);
}

#[test]
fn it_fills_where_its_style_says_nothing() {
    // `fill: true` says nothing about the width in a column.
    let shares = LayoutStyle {
        fill: 1.0,
        ..plain()
    };
    let start = LayoutStyle {
        align: Some(Align::Start),
        ..plain()
    };
    let mut arena = root(Column, start.clone());
    let view = by_width(&mut arena, 0, shares.clone());
    arena.add(Some(view), Box, px(50.0, 10.0));
    assert_eq!(widths(&arena, [view]), [300.0]);
    // Nor about the height in a row.
    let mut arena = root(
        Row,
        LayoutStyle {
            height: Extent::Hug,
            ..start
        },
    );
    let view = by_height(&mut arena, 0, shares);
    arena.add(Some(view), Box, px(50.0, 10.0));
    arena.add(Some(0), Box, px(50.0, 70.0));
    assert_eq!(heights(&arena, [view]), [70.0]);
}

#[test]
fn it_takes_the_height_that_there_is() {
    let mut arena = root(Column, high());
    let view = by_height(&mut arena, 0, high());
    arena.add(Some(view), Box, px(10.0, 250.0));
    assert_eq!(heights(&arena, [view]), [200.0]);
    let below = arena.add(Some(0), Box, px(10.0, 40.0));
    assert_eq!(heights(&arena, [view]), [160.0]);
    // It leaves its place to what needs it, down to its own limits.
    arena.style_mut(below).height = Extent::Px(500.0);
    assert_eq!(heights(&arena, [view]), [0.0]);
    arena.style_mut(view).min_height = Limit::px(30.0);
    assert_eq!(heights(&arena, [view]), [30.0]);
    // In a scroll, that is the part that shows.
    let mut arena = root(Scroll, high());
    let view = by_height(&mut arena, 0, high());
    arena.add(Some(view), Box, px(10.0, 250.0));
    assert_eq!(heights(&arena, [view]), [200.0]);
    // A part of a height that nobody has said.
    let mut arena = root(Scroll, high());
    let page = arena.add(Some(0), Column, plain());
    let view = by_height(
        &mut arena,
        page,
        LayoutStyle {
            height: Extent::Ratio(1.0),
            pad: Edges::all(3.0),
            ..plain()
        },
    );
    arena.add(Some(view), Box, px(10.0, 250.0));
    assert_eq!(heights(&arena, [view]), [6.0]);
}

#[test]
fn a_rail_is_as_high_as_what_is_beside_it() {
    let mut arena = root(
        Row,
        LayoutStyle {
            height: Extent::Hug,
            ..plain()
        },
    );
    let rail = by_height(&mut arena, 0, high());
    // Its width is that of its content.
    arena.add(Some(rail), Box, px(60.0, 500.0));
    arena.add(Some(0), Box, px(40.0, 100.0));
    assert_eq!(boxes(&arena, [rail]), [[0.0, 0.0, 60.0, 100.0]]);
    // In a box whose height a label says, it still takes that of the row, like a scroll.
    let mut arena = root(
        Row,
        LayoutStyle {
            height: Extent::Px(120.0),
            ..plain()
        },
    );
    let card = arena.add(Some(0), Box, plain());
    let view = by_height(&mut arena, card, high());
    arena.add(Some(view), Box, px(60.0, 500.0));
    arena.add(Some(card), Box, px(20.0, 20.0));
    assert_eq!(heights(&arena, [card, view]), [120.0, 120.0]);
}

#[test]
fn a_picture_has_its_place_before_it_is_there() {
    for height in [Extent::Auto, Extent::Hug] {
        let mut arena = root(
            Row,
            LayoutStyle {
                height: Extent::Hug,
                ..plain()
            },
        );
        let view = arena.add(Some(0), Image, LayoutStyle { height, ..plain() });
        arena.nodes[view as usize].uses_height = true;
        arena.add(Some(0), Box, px(40.0, 70.0));
        for picture in [Size::new(0.0, 0.0), Size::new(120.0, 80.0)] {
            arena.nodes[view as usize].picture = picture;
            assert_eq!(boxes(&arena, [view]), [[0.0, 0.0, 260.0, 70.0]]);
        }
    }
}

const CHOICES: Choices = Choices {
    depth: 6,
    nodes: 60,
    programs: true,
    layers: true,
    grids: true,
};

fn inside(arena: &Arena, top: u32) -> Vec<u32> {
    let mut found = vec![top];
    let mut i = 0;
    while i < found.len() {
        found.extend(&arena.nodes[found[i] as usize].children);
        i += 1;
    }
    found
}

/// Gives a view something else to show.
fn change_content(arena: &mut Arena, id: u32, rng: &mut Rng) {
    let node = &mut arena.nodes[id as usize];
    match node.kind {
        Some(Text) => node.words = random_words(rng),
        Some(Image) => node.picture = Size::new(rng.from(0, 9) * 20.0, rng.from(0, 9) * 20.0),
        Some(TextInput) => {
            node.words = random_words(rng);
            node.one_line = node.one_line.map(|_| node.words.height);
        }
        Some(Icon | Canvas | Platform) => {}
        _ => {
            node.children.clear();
            for _ in 0..rng.below(4) {
                let choices = Choices {
                    nodes: usize::MAX,
                    ..CHOICES
                };
                random_node(arena, rng, Some(id), 4, choices);
            }
        }
    }
}

#[test]
fn what_it_shows_changes_nothing_around_it() {
    let mut looked_at = 0;
    for seed in 0..6000 {
        let mut arena = random_tree_by_size(seed, CHOICES);
        let mut rng = Rng(seed ^ 0x0_51CE);
        // The baseline of a view is that of what it shows, and says where its line stands.
        let lines_up = seed % 2 == 0;
        for node in &mut arena.nodes {
            for align in [&mut node.style.align, &mut node.style.align_self] {
                if !lines_up && *align == Some(Align::Baseline) {
                    *align = Some(Align::Center);
                }
            }
        }
        let id = rng.below(arena.nodes.len()) as u32;
        // A program that places its children can make its width from their heights.
        let mut all = 0..arena.nodes.len() as u32;
        let is_placed = all.any(|other| {
            other != id
                && arena.nodes[other as usize].kind == Some(Custom)
                && inside(&arena, other).contains(&id)
        });
        let both = lines_up || is_placed || rng.chance(50);
        let node = &mut arena.nodes[id as usize];
        node.uses_width = true;
        node.uses_height = both;
        let mut layout = Layout::new();
        layout.update(&arena, &arena.roots(0), WINDOW, false);
        let within = inside(&arena, id);
        let outside: Vec<u32> = (0..arena.nodes.len() as u32)
            .filter(|other| *other == id || !within.contains(other))
            .collect();
        for _ in 0..4 {
            let before: Vec<Rect> = outside.iter().map(|&id| arena.rect(id)).collect();
            change_content(&mut arena, id, &mut rng);
            layout.changed_content(id);
            layout.update(&arena, &arena.roots(0), WINDOW, false);
            for (&other, before) in outside.iter().zip(before) {
                let now = arena.rect(other);
                let kind = arena.nodes[id as usize].kind;
                let same = if !both || lines_up && other != id {
                    now.width == before.width
                } else if lines_up {
                    now.size() == before.size()
                } else {
                    now == before
                };
                assert!(
                    same,
                    "seed {seed}: {other} was {before:?} and is {now:?} after a change in {id}, {kind:?}"
                );
            }
            looked_at += 1;
        }
    }
    assert_eq!(looked_at, 24_000);
}
