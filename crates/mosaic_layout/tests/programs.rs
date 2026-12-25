//! Layouts written in Mosaic that ask for more than others, and what runs them how often.

use mosaic_abi::{Extent, NodeKind};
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
