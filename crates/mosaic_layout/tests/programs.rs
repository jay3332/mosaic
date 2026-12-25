//! Layouts written in Mosaic that ask for more than others, and what runs them how often.

use mosaic_abi::{Align, Extent, NodeKind};
use mosaic_layout::{Layout, LayoutStyle, Size, UNLIMITED};

mod common;
use common::{Arena, Program};

fn window(width: f32, height: f32) -> Size {
    Size::new(width, height)
}

fn canvas(arena: &mut Arena, parent: u32, width: f32, height: f32) -> u32 {
    let style = LayoutStyle {
        width: Extent::Px(width),
        height: Extent::Px(height),
        ..LayoutStyle::default()
    };
    arena.add(Some(parent), NodeKind::Canvas, style)
}

/// A tree that begins with a `layout` that runs `program`.
fn program(arena: &mut Arena, parent: Option<u32>, program: Program) -> u32 {
    let id = arena.add(parent, NodeKind::Custom, LayoutStyle::default());
    arena.nodes[id as usize].program = program;
    id
}

#[test]
fn a_layout_goes_back_to_its_own_height() {
    let mut arena = Arena::default();
    let root = program(&mut arena, None, Program::Bottom);
    arena.style_mut(root).fill = 1.0;
    let child = canvas(&mut arena, root, 10.0, 20.0);
    let mut layout = Layout::new();
    layout.update(&arena, &[root], window(100.0, 300.0), false);
    assert_eq!(arena.rect(child).y, 280.0);
    // As high as its content, so its children are where they were when that height was found.
    layout.update(&arena, &[root], window(100.0, 20.0), false);
    assert_eq!(arena.rect(child).y, 0.0);
}

#[test]
fn another_writing_direction_gives_no_height() {
    let mut arena = Arena::default();
    let root = program(&mut arena, None, Program::Bottom);
    canvas(&mut arena, root, 10.0, 20.0);
    let mut layout = Layout::new();
    for rtl in [false, true] {
        layout.update(&arena, &[root], window(100.0, 20.0), rtl);
        let runs = arena.nodes[root as usize].runs.take();
        assert!(runs.iter().all(|run| run.height == UNLIMITED), "{runs:?}");
    }
}

#[test]
fn asking_for_a_size_moves_nothing() {
    let mut arena = Arena::default();
    // Places its child 99 wide, and then asks how high it would be with 20.
    let root = program(&mut arena, None, Program::Asks);
    let style = LayoutStyle {
        align: Some(Align::TopEnd),
        ..LayoutStyle::default()
    };
    let inner = arena.add(Some(root), NodeKind::Box, style);
    canvas(&mut arena, inner, 100.0, 5.0);
    let small = canvas(&mut arena, inner, 10.0, 5.0);
    arena.layout(root, window(500.0, 500.0), false);
    assert_eq!(arena.rect(inner).width, 99.0);
    assert_eq!(arena.rect(small).x, 89.0);
}

#[test]
fn the_65th_layout_never_runs() {
    let mut arena = Arena::default();
    let mut at = None;
    for _ in 0..80 {
        at = Some(program(&mut arena, at, Program::Stack));
    }
    let text = arena.text(79, &[20.0, 30.0]);
    let first_hidden = |arena: &Arena| arena.nodes.iter().position(|node| node.cache.is_hidden());
    let mut layout = Layout::new();
    // Whatever was known before, and however wide the window is.
    for (width, word) in [(500.0, 20.0), (30.0, 20.0), (30.0, 70.0), (500.0, 5.0)] {
        arena.nodes[text as usize].words.widths[0] = word;
        layout.changed_content(text);
        layout.update(&arena, &[0], window(width, 100.0), false);
        assert_eq!(first_hidden(&arena), Some(65));
        assert_eq!(arena.rect(64).height, 0.0);
    }

    // The same inside of fewer others, where all of it runs, and back.
    arena.nodes[19].children.clear();
    arena.nodes[20].parent = None;
    layout.changed_content(19);
    layout.update(&arena, &[20], window(500.0, 100.0), false);
    assert_eq!((first_hidden(&arena), layout.too_deep()), (None, None));
    arena.nodes[19].children.push(20);
    arena.nodes[20].parent = Some(19);
    layout.changed_content(19);
    layout.update(&arena, &[0], window(500.0, 100.0), false);
    assert_eq!(
        (first_hidden(&arena), layout.too_deep()),
        (Some(65), Some(64))
    );
}

#[test]
fn a_width_that_depends_on_a_height_follows_it() {
    let mut arena = Arena::default();
    let row = arena.add(None, NodeKind::Row, LayoutStyle::default());
    let turned = program(&mut arena, Some(row), Program::Turned);
    let column = arena.add(Some(turned), NodeKind::Column, LayoutStyle::default());
    let text = arena.text(column, &[50.0]);
    // So that it needs no width.
    arena.nodes[text as usize].words.cut = true;
    let mut layout = Layout::new();
    layout.update(&arena, &[row], window(500.0, 100.0), false);
    assert_eq!(arena.rect(turned).width, 16.0);
    // As wide as before, but higher.
    arena.nodes[text as usize].words.height = 40.0;
    layout.changed_content(text);
    layout.update(&arena, &[row], window(500.0, 100.0), false);
    assert_eq!(arena.rect(turned).width, 40.0);
}

#[test]
fn a_program_that_asks_twice_does_not_run_twice_as_often_in_each_other() {
    let runs = |depth: usize| -> usize {
        let mut arena = Arena::default();
        let mut at = None;
        for _ in 0..depth {
            let around = program(&mut arena, at, Program::Asks);
            at = Some(arena.add(Some(around), NodeKind::Column, LayoutStyle::default()));
        }
        arena.text(2 * depth as u32 - 1, &[100.0, 200.0, 300.0]);
        arena.layout(0, window(400.0, 300.0), false);
        arena
            .nodes
            .iter()
            .map(|node| node.runs.borrow().len())
            .sum()
    };
    // Anything that doubles is above a million.
    let few = runs(12);
    assert!(few < 1000, "{few}");
    let many = runs(48);
    assert!(many < 64 * few, "{few} {many}");
}

#[test]
fn a_hidden_view_that_becomes_the_root_is_shown() {
    let mut arena = Arena::default();
    let top = program(&mut arena, None, Program::Skips);
    canvas(&mut arena, top, 10.0, 10.0);
    let hidden = arena.add(Some(top), NodeKind::Row, LayoutStyle::default());
    let inside = canvas(&mut arena, hidden, 30.0, 10.0);
    let mut layout = Layout::new();
    layout.update(&arena, &[top], window(100.0, 100.0), false);
    assert!(arena.nodes[hidden as usize].cache.is_hidden());
    arena.nodes[top as usize].children.pop();
    arena.nodes[hidden as usize].parent = None;
    layout.changed_content(top);
    layout.update(&arena, &[hidden], window(100.0, 100.0), false);
    assert!(!arena.nodes[hidden as usize].cache.is_hidden());
    assert_eq!(arena.rect(inside).width, 30.0);
}
