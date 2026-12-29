//! Trees that are very deep, very wide, or full of numbers that make no sense.

use mosaic_abi::{Align, Axis, Extent, NodeKind, Sticky};
use mosaic_layout::{
    Edges, Layout, LayoutStyle, Limit, Point, Size, Tracks, UNLIMITED, content_size, sticky_shift,
};

mod common;
use common::{Arena, Choices, Program, Rng, random_extent, random_style, random_tree_by_size};

const WINDOW: Size = Size {
    width: 800.0,
    height: 600.0,
};

/// A chain of containers with a text at the end and one next to every link.
fn chain(depth: usize, kind: impl Fn(usize) -> (NodeKind, LayoutStyle)) -> Arena {
    let mut arena = Arena::default();
    let mut at = None;
    for i in 0..depth {
        let (kind, style) = kind(i);
        at = Some(arena.add(at, kind, style));
        if let Some(at) = at
            && i % 7 == 3
        {
            arena.text(at, &[5.0, 9.0]);
        }
    }
    if let Some(at) = at {
        arena.text(at, &[20.0, 30.0]);
    }
    arena
}

/// Runs on a small stack, so that anything recursive fails.
fn on_small_stack(run: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(run);
    thread.expect("a thread").join().expect("no panic");
}

fn deep(kinds: &'static [NodeKind], look: fn(usize) -> LayoutStyle) {
    on_small_stack(move || {
        let arena = chain(10_000, |i| (kinds[i % kinds.len()], look(i)));
        let mut layout = Layout::new();
        let last = arena.nodes.len() as u32 - 1;
        assert!(layout.update(&arena, &[0], WINDOW, false).len() > 10_000);
        assert!(arena.rect(last).height > 0.0);
        // From the very bottom up, and from the very top down.
        layout.changed_style(last);
        layout.update(&arena, &[0], WINDOW, false);
        layout.update(&arena, &[0], Size::new(500.0, 500.0), true);
        let fresh = arena.fresh();
        fresh.layout(0, Size::new(500.0, 500.0), true);
        for id in 0..=last {
            assert_eq!(arena.rect(id), fresh.rect(id), "{id}");
        }
    });
}

/// A limit of any kind with this number.
fn random_limit(rng: &mut Rng, v: f32) -> Limit {
    match rng.below(4) {
        0 => Limit::HUG,
        1 => Limit::part(v),
        _ => Limit::px(v),
    }
}

#[test]
fn ten_thousand_rows_and_columns_deep() {
    deep(&[NodeKind::Row, NodeKind::Column], |_| {
        LayoutStyle::default()
    });
}

#[test]
fn ten_thousand_deep_with_every_kind() {
    use NodeKind::*;
    deep(&[Row, Box, Grid, Column, Flow, Scroll, Row], |i| {
        LayoutStyle {
            fill: (i % 3) as f32,
            columns: match i % 4 {
                0 => common::fit(10.0),
                1 => Tracks::List([Extent::Hug, Extent::Fill(1.0)].into()),
                _ => Tracks::Count(1),
            },
            axis: Axis::ALL[i % 3],
            ..LayoutStyle::default()
        }
    });
}

#[test]
fn ten_thousand_baselines_deep() {
    // To line up its children, every row has to finish everything inside them.
    use NodeKind::*;
    deep(&[Row, Grid, Flow], |_| LayoutStyle {
        align: Some(Align::Baseline),
        ..LayoutStyle::default()
    });
}

#[test]
fn deep_trees_of_random_views_with_random_changes() {
    on_small_stack(|| {
        for seed in 0..12 {
            let mut rng = Rng(seed);
            let kinds = [
                NodeKind::Row,
                NodeKind::Row,
                NodeKind::Column,
                NodeKind::Box,
                NodeKind::Grid,
                NodeKind::Flow,
                NodeKind::Scroll,
            ];
            let mut arena = Arena::default();
            let mut at = arena.add(None, NodeKind::Row, LayoutStyle::default());
            for _ in 0..4000 {
                let kind = rng.pick(&kinds);
                let mut style = random_style(&mut rng, kind);
                if rng.chance(70) {
                    style.align = Some(Align::Baseline);
                }
                if rng.chance(60) {
                    (style.width, style.height) = (Extent::Auto, Extent::Auto);
                }
                if rng.chance(20) {
                    arena.text(at, &[8.0, 3.0]);
                }
                at = arena.add(Some(at), kind, style);
            }
            let mut layout = Layout::new();
            for step in 0..30 {
                let window = Size::new(rng.from(100, 900), rng.from(100, 900));
                layout.update(&arena, &[0], window, step % 7 == 6);
                let id = rng.below(arena.nodes.len()) as u32;
                let kind = arena.nodes[id as usize].kind.unwrap_or(NodeKind::Box);
                *arena.style_mut(id) = random_style(&mut rng, kind);
                layout.changed_style(id);
            }
        }
    });
}

#[test]
fn work_is_linear_in_depth() {
    use NodeKind::*;
    let time = |depth: usize| {
        let arena = chain(depth, |i| {
            let style = LayoutStyle {
                align: (i % 2 == 0).then_some(Align::Baseline),
                ..LayoutStyle::default()
            };
            ([Row, Grid, Row, Box, Column][i % 5], style)
        });
        let start = std::time::Instant::now();
        for _ in 0..5 {
            arena.fresh().layout(0, WINDOW, false);
        }
        start.elapsed().as_secs_f64()
    };
    time(1000);
    // Twenty times as deep. Anything quadratic would be 400 times slower. Others may be using the machine at the same time.
    assert!((0..5).any(|_| time(40_000) < time(2_000) * 100.0));
}

#[test]
fn programs_inside_programs_stop_at_64() {
    let programs = |depth| {
        let mut arena = chain(depth, |_| (NodeKind::Custom, LayoutStyle::default()));
        for node in &mut arena.nodes {
            node.program = Program::Stack;
        }
        arena
    };
    let arena = programs(200);
    let mut layout = Layout::new();
    layout.update(&arena, &[0], WINDOW, false);
    assert!(layout.too_deep().is_some());

    let arena = programs(60);
    layout = Layout::new();
    layout.update(&arena, &[0], WINDOW, false);
    assert_eq!(layout.too_deep(), None);
    assert!(arena.rect(arena.nodes.len() as u32 - 1).height > 0.0);
}

#[test]
fn numbers_that_make_no_sense() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        -1.0,
        0.0,
        -0.0,
        1e-40,
        1e20,
        3.0,
        UNLIMITED,
    ];
    for seed in 0..4000 {
        let choices = Choices {
            depth: 5,
            nodes: 30,
            programs: true,
            layers: true,
            grids: false,
        };
        let mut arena = random_tree_by_size(seed, choices);
        let mut rng = Rng(seed);
        let edges = [Sticky::Top, Sticky::End, Sticky::Bottom, Sticky::Start];
        for (id, node) in arena.nodes.iter_mut().enumerate() {
            node.style.sticky = edges[id % 4];
            for _ in 0..rng.below(4) {
                let v = rng.pick(&odd);
                let extent = match rng.below(4) {
                    0 => Extent::Px(v),
                    1 => Extent::Fill(v),
                    2 => Extent::Ratio(v),
                    _ => random_extent(&mut rng, false),
                };
                let style = &mut node.style;
                match rng.below(14) {
                    0 => style.width = extent,
                    1 => style.height = extent,
                    2 => style.min_width = random_limit(&mut rng, v),
                    3 => style.max_width = random_limit(&mut rng, v),
                    4 => style.min_height = random_limit(&mut rng, v),
                    5 => style.max_height = random_limit(&mut rng, v),
                    6 => style.fill = v,
                    7 => style.aspect = v,
                    8 => style.pad = Edges::all(v),
                    9 => style.border = Edges::xy(v, 1.0),
                    10 => style.gap = v,
                    11 => style.line_gap = v,
                    12 => {
                        let ends = [0, 1, 3, u16::MAX];
                        style.columns = match rng.below(3) {
                            0 => Tracks::Fit {
                                least: v,
                                most: rng.pick(&ends),
                                fills: rng.chance(50),
                            },
                            1 => Tracks::Count(rng.pick(&ends)),
                            _ => Tracks::List([extent, Extent::Px(v)].into()),
                        };
                        let rows = [extent, Extent::Px(v)];
                        style.rows = rng.chance(50).then(|| rows.to_vec().into());
                    }
                    _ => {
                        node.picture = Size::new(v, rng.pick(&odd));
                        style.column_span = rng.pick(&[0, 1, u16::MAX]);
                        style.row_span = rng.pick(&[0, 1, 50]);
                        node.words.widths.fill(v);
                    }
                }
            }
        }
        let mut layout = Layout::new();
        let sizes = [
            WINDOW,
            Size::new(-5.0, f32::NAN),
            Size::new(0.0, 0.0),
            Size::new(1e30, 1e30),
        ];
        for (i, window) in sizes.into_iter().enumerate() {
            layout.update(&arena, &arena.roots(0), window, i % 2 == 1);
            for (id, node) in arena.nodes.iter().enumerate() {
                let r = node.cache.rect();
                let all = [r.x, r.y, r.width, r.height];
                assert!(
                    all.iter().all(|v| v.is_finite()) && r.width >= 0.0 && r.height >= 0.0,
                    "seed {seed}, window {i}, node {id}: {r:?} {:?} {:?}",
                    node.kind,
                    node.style
                );
                let content = content_size(&arena, id as u32);
                let shift = sticky_shift(&arena, id as u32, Point::new(3.0, 5.0), i % 2 == 1);
                let all = [content.width, content.height, shift.x, shift.y];
                assert!(
                    all.iter().all(|v| v.is_finite()),
                    "seed {seed}, window {i}, node {id}: content {content:?}, moves by {shift:?}"
                );
            }
        }
    }
}

#[test]
fn an_endless_edge_of_a_scroll_leaves_its_baseline_a_number() {
    let mut arena = Arena::default();
    let row = arena.add(None, NodeKind::Row, LayoutStyle::default());
    let inner = arena.add(Some(row), NodeKind::Row, LayoutStyle::default());
    let style = LayoutStyle {
        pad: Edges::all(f32::INFINITY),
        align_self: Some(Align::Baseline),
        ..LayoutStyle::default()
    };
    let scroll = arena.add(Some(inner), NodeKind::Scroll, style);
    arena.layout(0, WINDOW, false);
    assert_eq!(arena.rect(scroll).y, 0.0);
}

#[test]
fn an_endless_baseline_of_a_text() {
    for ascent in [f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::NAN] {
        for kind in [NodeKind::Row, NodeKind::Flow, NodeKind::Grid] {
            let style = LayoutStyle {
                align: Some(Align::Baseline),
                ..LayoutStyle::default()
            };
            let mut arena = Arena::default();
            arena.add(None, kind, style);
            for _ in 0..2 {
                let text = arena.text(0, &[5.0]);
                arena.nodes[text as usize].words.ascent = ascent;
            }
            arena.add(Some(0), NodeKind::Canvas, LayoutStyle::default());
            arena.layout(0, WINDOW, false);
            for id in 0..4 {
                let y = arena.rect(id).y;
                assert!(y.abs() <= UNLIMITED, "{kind:?} {ascent} {id}: {y}");
            }
        }
    }
}

#[test]
fn sizes_that_multiply_stop_at_the_largest() {
    use NodeKind::*;
    // Ten times as large as the view around it, 40 times.
    for kind in [Row, Column, Box, Grid, Flow, Scroll] {
        let large = LayoutStyle {
            width: Extent::Ratio(10.0),
            height: Extent::Ratio(10.0),
            ..LayoutStyle::default()
        };
        let mut arena = chain(40, |_| (kind, large.clone()));
        *arena.style_mut(0) = LayoutStyle::default();
        arena.layout(0, WINDOW, false);
        for id in 0..arena.nodes.len() as u32 {
            let r = arena.rect(id);
            let sane = |v: f32| (0.0..=UNLIMITED).contains(&v);
            assert!(sane(r.width) && sane(r.height), "{kind:?} {id}: {r:?}");
            assert!(r.x.is_finite() && r.y.is_finite(), "{kind:?} {id}: {r:?}");
        }
    }

    // Every grid is eight times as wide as what is in it.
    let mut arena = Arena::default();
    let row = arena.add(None, Row, LayoutStyle::default());
    let mut at = row;
    for _ in 0..45 {
        let style = LayoutStyle {
            width: Extent::Hug,
            columns: Tracks::Count(8),
            ..LayoutStyle::default()
        };
        at = arena.add(Some(at), Grid, style);
    }
    arena.text(at, &[10.0]);
    let beside = arena.text(row, &[50.0]);
    arena.layout(row, WINDOW, false);
    assert_eq!((arena.rect(1).width, arena.rect(beside).x), (750.0, 750.0));
}

#[test]
fn trees_without_anything() {
    use NodeKind::*;
    for kind in [
        Row, Column, Box, Grid, Flow, Scroll, Text, TextInput, Image, Icon, Canvas, Platform,
        Custom, SceneView,
    ] {
        let mut arena = Arena::default();
        let root = arena.add(None, kind, LayoutStyle::default());
        arena.layout(root, WINDOW, false);
        assert_eq!(
            arena.rect(root).width,
            if kind == Icon { 0.0 } else { 800.0 },
            "{kind:?}"
        );
    }
    let empty: &[u32] = &[];
    let mut layout = Layout::new();
    assert_eq!(
        layout.update(&Arena::default(), empty, WINDOW, false),
        empty
    );
}

#[test]
fn a_very_wide_row() {
    let mut arena = Arena::default();
    arena.add(None, NodeKind::Row, LayoutStyle::default());
    for i in 0..50_000 {
        // Each stops at another width, which could take as many rounds as there are children.
        let style = LayoutStyle {
            width: Extent::Fill(1.0),
            max_width: Limit::px(1.0 + i as f32 / 1000.0),
            ..LayoutStyle::default()
        };
        arena.add(Some(0), NodeKind::Canvas, style);
    }
    let start = std::time::Instant::now();
    arena.layout(0, Size::new(1e6, 100.0), false);
    let sum: f64 = (1..=50_000).map(|id| f64::from(arena.rect(id).width)).sum();
    assert!((sum - 1e6).abs() < 1.0, "{sum}");
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

/// A grid with columns of 10px, for views that cover this many columns and rows. Those that cover one row are 10px high.
fn grid_of(columns: usize, spans: &[(u16, u16)]) -> Arena {
    let mut arena = Arena::default();
    let grid = LayoutStyle {
        columns: Tracks::List(vec![Extent::Px(10.0); columns].into()),
        align: Some(Align::TopStart),
        ..LayoutStyle::default()
    };
    arena.add(None, NodeKind::Grid, grid);
    for &(column_span, row_span) in spans {
        let style = LayoutStyle {
            height: Extent::Px(10.0 * f32::from(row_span)),
            column_span,
            row_span,
            ..LayoutStyle::default()
        };
        arena.add(Some(0), NodeKind::Canvas, style);
    }
    arena
}

#[test]
fn cells_are_filled_in_order() {
    for seed in 0..3000 {
        let mut rng = Rng(seed);
        let columns = 1 + rng.below(5);
        let spans: Vec<(u16, u16)> = (0..rng.below(16))
            .map(|_| (1 + rng.below(columns) as u16, 1 + rng.below(6) as u16))
            .collect();
        let arena = grid_of(columns, &spans);
        arena.layout(0, WINDOW, false);
        // Cell by cell, as the specification says it.
        let mut taken = std::collections::HashSet::new();
        let (mut row, mut column) = (0, 0);
        for (id, &(wide, high)) in (1..).zip(&spans) {
            let (wide, high) = (usize::from(wide), usize::from(high));
            loop {
                if columns - column < wide {
                    (row, column) = (row + 1, 0);
                    continue;
                }
                match (column..column + wide).rfind(|&c| taken.contains(&(row, c))) {
                    Some(last) => column = last + 1,
                    None => break,
                }
            }
            for r in row..row + high {
                taken.extend((column..column + wide).map(|c| (r, c)));
            }
            assert_eq!(
                arena.rect(id).x,
                column as f32 * 10.0,
                "seed {seed}, view {id}"
            );
            column += wide;
        }
    }
}

#[test]
fn high_and_wide_views_in_a_grid_take_no_longer_than_others() {
    let time = |spans: &[(u16, u16)]| {
        let arena = grid_of(1000, spans);
        let start = std::time::Instant::now();
        arena.layout(0, WINDOW, false);
        start.elapsed().as_secs_f64()
    };
    // Others may be using the machine at the same time.
    let is_quick = |spans: &[(u16, u16)]| (0..5).any(|_| time(spans) < 1.0);
    // Below each high one, a thousand rows have no room for the next.
    let beside: Vec<_> = (0..2000).flat_map(|_| [(1, 1000), (1000, 1)]).collect();
    assert!(is_quick(&beside));
    // Each covers another number of rows.
    let all: Vec<_> = (0..4000)
        .map(|i| (1 + i * 7 % 1000, 1 + i % 1000))
        .collect();
    assert!(is_quick(&all));
}

#[test]
fn more_columns_than_can_be_counted() {
    let arena = grid_of(65_600, &[(1, 1); 65_600]);
    arena.layout(0, WINDOW, false);
    // Those that are left over go to the next row, and not on top of the first ones.
    let (first, over) = (arena.rect(1), arena.rect(65_536));
    assert_eq!((first.x, first.y), (0.0, 0.0));
    assert_eq!((over.x, over.y), (0.0, 10.0));
    assert_eq!(arena.rect(65_535).x, 655_340.0);
}
