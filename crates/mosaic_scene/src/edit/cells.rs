//! Painting fields in a terminal, which shows the caret itself.

use mosaic_abi::Interaction;
use mosaic_paint::IRect;

use crate::cells::{CellWalk, Letters, Underline};
use crate::node::Node;
use crate::place::Place;

use super::field::InputNode;
use super::paint::{GRAY, or_faint};

/// The color behind the selected part of a `Text`.
pub(crate) fn selected_color(node: &Node) -> u32 {
    or_faint(0, node)
}

/// Paints what is inside a `TextInput` with these edges: what is selected, and the text.
pub(crate) fn paint(
    walk: &mut CellWalk<'_>,
    node: &Node,
    input: &InputNode,
    place: Place,
    edges: IRect,
) {
    let (start, inside) = walk.content_box(node, place);
    let [top, right, bottom, left] = walk.geometry.insets(&node.layout);
    let rect = node.full_rect(walk.geometry.rtl);
    let (width, height) = (
        (rect.width - left - right).max(0.0),
        (rect.height - top - bottom).max(0.0),
    );
    walk.settle(&input.block, node);
    // The caret is thinner than its cell, so what is scrolled ends between cells, and the next one is meant.
    let offset = input.offset(width, height);
    let grid = walk.geometry.grid;
    let whole = |v: f32, cell: u8| ((v / f32::from(cell) - 0.01).ceil() as i32) * i32::from(cell);
    let at = start.moved(-whole(offset.x, grid.x), -whole(offset.y, grid.y));
    let before = walk.clip;
    let border = walk.geometry.inside(&node.layout, edges);
    walk.clip = before.intersect(&inside).intersect(&border);

    let own = &node.inherited;
    let color = if !input.text().is_empty() {
        own.color
    } else if input.placeholder_color & 0xff != 0 {
        input.placeholder_color
    } else {
        // Half as strong as the text.
        (own.color & 0xffff_ff00) | ((own.color & 0xff) / 2)
    };
    let composed = input.composed();
    let selected = input.shown_selection().range();
    let is_selected = !selected.is_empty() && !input.text().is_empty();
    if is_selected && (composed.is_some() || input.is_active()) {
        let color = or_faint(input.selection_color, node);
        walk.select(&input.block, selected, at, color);
    } else if is_selected && node.is(Interaction::Focused) {
        walk.select(&input.block, selected, at, GRAY);
    }
    walk.block(&input.block, at, |span| Letters {
        color,
        weight: own.text.weight,
        italic: own.text.italic,
        underline: match composed.is_some() && span == 1 {
            true => Underline::Single,
            false => Underline::None,
        },
        strikethrough: false,
        link: None,
    });
    walk.clip = before;
}
