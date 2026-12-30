//! After any edit, an update gives the boxes that a layout from nothing gives, and reports every box that changed.

mod common;

use std::ops::Range;

use common::{
    Arena, CURIOUS, Choices, Rng, add_parts, random_node, random_part, random_style,
    random_tree_by_size, random_words,
};
use mosaic_abi::{Extent, NodeKind};
use mosaic_layout::{Layout, LayoutStyle, Limit, Rect, Size, Tree};

/// None, a length, or something else.
fn random_limit(rng: &mut Rng, low: i32) -> Limit {
    match rng.below(4) {
        0 => Limit::NONE,
        1 => random_part(rng),
        _ => Limit::px(rng.from(low, 200)),
    }
}

const CHOICES: Choices = Choices {
    depth: 6,
    nodes: 60,
    programs: true,
    layers: true,
    grids: false,
};

/// Changes something somewhere, and tells `layout` about it. Returns what it did.
fn edit(
    arena: &mut Arena,
    layout: &mut Layout<u32>,
    rng: &mut Rng,
    detached: &mut Vec<u32>,
) -> String {
    let shown = all_inside(arena, 0);
    let id = rng.pick(&shown);
    let kind = arena.nodes[id as usize].kind.unwrap_or(NodeKind::Box);
    let container = matches!(
        kind,
        NodeKind::Row
            | NodeKind::Column
            | NodeKind::Box
            | NodeKind::Grid
            | NodeKind::Flow
            | NodeKind::Scroll
            | NodeKind::Layer
            | NodeKind::Custom
    );
    match rng.below(10) {
        0..4 => {
            // One property of a random style.
            let other = random_style(rng, kind);
            let which = rng.below(21);
            if which == 17 {
                arena.nodes[id as usize].apart =
                    rng.pick(&[None, Some(0.0), Some(-300.0), Some(70.5)]);
            }
            if which == 16 {
                arena.nodes[id as usize].room = rng.pick(&[None, Some(0.0), Some(0.25), Some(0.7)]);
            }
            if which == 18 {
                arena.nodes[id as usize].uses_width ^= true;
            }
            if which == 19 {
                arena.nodes[id as usize].uses_height ^= true;
            }
            let style = arena.style_mut(id);
            match which {
                0 => style.width = other.width,
                1 => style.height = other.height,
                2 => style.min_width = random_limit(rng, 0),
                3 => style.max_width = random_limit(rng, 10),
                4 => style.min_height = random_limit(rng, 0),
                5 => style.max_height = random_limit(rng, 10),
                6 => style.fill = if style.fill > 0.0 { 0.0 } else { 1.0 },
                7 => style.aspect = other.aspect,
                8 => style.pad = other.pad,
                9 => style.border = other.border,
                10 => (style.gap, style.line_gap) = (rng.from(0, 20), other.line_gap),
                11 => style.align = other.align,
                12 => style.align_self = other.align_self,
                13 => style.justify = other.justify,
                14 => (style.column_span, style.row_span) = (other.column_span, other.row_span),
                16..=19 => {}
                20 => style.rows = other.rows,
                _ => (style.columns, style.axis) = (other.columns, other.axis),
            }
            layout.changed_style(id);
            format!("property {which} of {id}")
        }
        4 => {
            *arena.style_mut(id) = random_style(rng, kind);
            layout.changed_style(id);
            format!("style of {id}")
        }
        5 | 6 if !container => {
            let node = &mut arena.nodes[id as usize];
            match kind {
                NodeKind::Text => node.words = random_words(rng),
                NodeKind::Image => {
                    node.picture = Size::new(rng.from(0, 9) * 20.0, rng.from(0, 9) * 20.0);
                }
                _ => {}
            }
            layout.changed_content(id);
            format!("content of {id}")
        }
        7 if container && arena.nodes[id as usize].children.len() > 1 => {
            let children = &mut arena.nodes[id as usize].children;
            let from = rng.below(children.len());
            let child = children.remove(from);
            let to = rng.below(children.len() + 1);
            children.insert(to, child);
            layout.changed_content(id);
            format!("order in {id}")
        }
        8 if container && !arena.nodes[id as usize].children.is_empty() => {
            let children = &mut arena.nodes[id as usize].children;
            let from = rng.below(children.len());
            let child = children.remove(from);
            arena.nodes[child as usize].parent = None;
            layout.changed_content(id);
            if rng.chance(50) {
                // Gone for good.
                for id in all_inside(arena, child) {
                    layout.forget(id);
                }
            } else {
                detached.push(child);
            }
            format!("remove {child} from {id}")
        }
        _ if container => {
            let child = if !detached.is_empty() && rng.chance(50) {
                // It may have changed while it was away.
                let child = detached.swap_remove(rng.below(detached.len()));
                arena.nodes[child as usize].parent = Some(id);
                arena.nodes[id as usize].children.push(child);
                child
            } else {
                random_node(
                    arena,
                    rng,
                    Some(id),
                    4,
                    Choices {
                        nodes: usize::MAX,
                        ..CHOICES
                    },
                )
            };
            let children = &mut arena.nodes[id as usize].children;
            children.pop();
            let to = rng.below(children.len() + 1);
            children.insert(to, child);
            layout.changed_content(id);
            format!("add {child} to {id}")
        }
        _ => {
            let style = arena.style_mut(id);
            style.width = Extent::Px(rng.from(0, 300));
            layout.changed_style(id);
            format!("width of {id}")
        }
    }
}

fn all_inside(arena: &Arena, top: u32) -> Vec<u32> {
    let mut found = vec![top];
    let mut i = 0;
    while i < found.len() {
        found.extend(&arena.nodes[found[i] as usize].children);
        i += 1;
    }
    found
}

fn boxes(arena: &Arena) -> Vec<Option<Rect>> {
    let mut boxes = vec![None; arena.nodes.len()];
    for id in arena.shown(0) {
        boxes[id as usize] = Some(arena.rect(id));
    }
    boxes
}

#[test]
fn edits_give_the_boxes_of_a_full_layout() {
    compare_edits(0..2500, false, |_| {});
}

#[test]
fn edits_of_views_with_a_direction_of_their_own() {
    compare_edits(0..2500, true, |_| {});
}

#[test]
fn edits_around_programs_that_look_at_heights() {
    compare_edits(0..4000, true, |arena| {
        for (id, node) in arena.nodes.iter_mut().enumerate() {
            node.program = CURIOUS[id % CURIOUS.len()];
        }
    });
}

/// Compares after random edits. With `turns` some nodes have a direction of their own. `prepare` gets the tree before anything looks at
/// it, and again after each edit.
fn compare_edits(seeds: Range<u64>, turns: bool, prepare: impl Fn(&mut Arena)) {
    let (mut reported, mut changed) = (0usize, 0usize);
    for seed in seeds {
        let mut arena = random_tree_by_size(seed, CHOICES);
        if seed % 2 == 1 {
            add_parts(&mut arena, seed);
        }
        prepare(&mut arena);
        let mut rng = Rng(seed ^ 0xED17);
        let mut layout = Layout::new();
        let mut window = Size::new(400.0, 300.0);
        let mut rtl = false;
        let mut detached = Vec::new();
        layout.update(&arena, &arena.roots(0), window, rtl);
        for step in 0..12 {
            let before = boxes(&arena);
            let directions = |arena: &Arena| -> Vec<bool> {
                let ids = 0..arena.nodes.len() as u32;
                ids.map(|id| arena.is_rtl(id, rtl)).collect()
            };
            let ran = directions(&arena);
            let mut done = Vec::new();
            for _ in 0..1 + rng.below(3) {
                done.push(edit(&mut arena, &mut layout, &mut rng, &mut detached));
            }
            if turns && rng.chance(40) {
                let id = rng.below(arena.nodes.len());
                let rtl = [None, Some(false), Some(true)][rng.below(3)];
                arena.nodes[id].rtl = rtl;
                arena.turns = true;
                done.push(format!("direction {rtl:?} of {id}"));
            }
            for (id, runs) in directions(&arena).into_iter().enumerate() {
                if ran.get(id).is_some_and(|ran| *ran != runs) {
                    layout.changed_style(id as u32);
                }
            }
            prepare(&mut arena);
            if rng.chance(15) {
                window = Size::new(rng.from(0, 900), rng.from(0, 700));
                done.push(format!("window {window:?}"));
            }
            if rng.chance(8) {
                rtl = !rtl;
                done.push(format!("rtl {rtl}"));
            }
            let mut moved = layout.update(&arena, &arena.roots(0), window, rtl).to_vec();
            let full = arena.fresh();
            full.layout(0, window, rtl);
            for id in full.shown(0) {
                let (is, should) = (arena.rect(id), full.rect(id));
                assert!(
                    is == should,
                    "seed {seed}, step {step}, node {id}: {is:?} instead of {should:?} after {done:?}"
                );
            }
            moved.sort_unstable();
            let count = moved.len();
            moved.dedup();
            assert_eq!(
                count,
                moved.len(),
                "seed {seed}, step {step}: reported twice"
            );
            reported += count;
            for (id, now) in boxes(&arena).into_iter().enumerate() {
                if now.is_some() && before.get(id).copied().flatten() != now {
                    changed += 1;
                    let was_away = before.get(id).copied().flatten().is_none();
                    assert!(
                        was_away || moved.binary_search(&(id as u32)).is_ok(),
                        "seed {seed}, step {step}: node {id} changed without a report after {done:?}"
                    );
                } else if now.is_none() && before.get(id).copied().flatten().is_some() {
                    // It went away. If a `layout` hides it, that is reported.
                    changed += 1;
                }
            }
        }
    }
    // The rest was away and came back with the same box.
    assert!(
        reported <= changed,
        "{reported} reported, {changed} changed"
    );
}

#[test]
fn nothing_changes_without_an_edit() {
    for seed in 0..3000 {
        let arena = random_tree_by_size(seed, CHOICES);
        let mut layout = Layout::new();
        let window = Size::new(500.0, 400.0);
        let roots = arena.roots(0);
        assert!(!layout.update(&arena, &roots, window, false).is_empty());
        assert!(layout.update(&arena, &roots, window, false).is_empty());
        for id in 0..arena.nodes.len() as u32 {
            layout.changed_style(id);
            layout.changed_content(id);
        }
        let moved = layout.update(&arena, &roots, window, false);
        assert!(moved.is_empty(), "seed {seed}: {moved:?} reported");
    }
}

#[test]
fn small_edits_touch_little() {
    // A long list of rows. The text of one changes, but stays as high as it was.
    let mut arena = Arena::default();
    let root = arena.add(None, NodeKind::Column, LayoutStyle::default());
    let mut texts = Vec::new();
    for _ in 0..1000 {
        let row = arena.add(Some(root), NodeKind::Row, LayoutStyle::default());
        texts.push(arena.text(row, &[20.0]));
        arena.text(row, &[30.0]);
    }
    let mut layout = Layout::new();
    let window = Size::new(500.0, 400.0);
    assert_eq!(layout.update(&arena, &[root], window, false).len(), 3001);
    arena.nodes[texts[500] as usize].words.widths[0] = 25.0;
    layout.changed_content(texts[500]);
    assert_eq!(
        layout.update(&arena, &[root], window, false),
        [texts[500], texts[500] + 1]
    );
}
