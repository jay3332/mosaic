//! Painting fields, and what is selected in texts.

use mosaic_abi::Interaction;
use mosaic_paint::IRect;

use crate::node::Node;
use crate::paint::Walk;
use crate::place::{Place, round, thickness, to_px};
use crate::text::{Block, Ink, TextNode};

use super::caret::caret_rect;
use super::field::{CARET, InputNode};

/// For handles and what is selected, if nothing says otherwise.
const BLUE: u32 = 0x3b82_f6ff;

/// How opaque the color of a selection is that is made from another color.
const FAINT: u32 = 0x4d;

/// What is selected while the window doesn't have the keyboard.
pub(super) const GRAY: u32 = 0x8080_804d;

/// The color for what belongs to the system more than to the text.
pub(super) fn accent(node: &Node) -> u32 {
    let ring = node.inherited.focus_ring;
    if ring & 0xff != 0 { ring } else { BLUE }
}

pub(super) fn or_faint(own: u32, node: &Node) -> u32 {
    if own & 0xff != 0 {
        own
    } else {
        accent(node) & 0xffff_ff00 | FAINT
    }
}

/// Paints what is behind selected characters of a paragraph that starts at `at`.
fn selection(
    walk: &mut Walk<'_>,
    block: &Block,
    range: std::ops::Range<usize>,
    at: Place,
    cut: IRect,
    color: u32,
) {
    let s = walk.geometry.scale;
    let color = walk.filler.color(color);
    for rect in block.paragraph.borrow().selection(range) {
        let area = at
            .edges(rect.x * s, rect.y * s, rect.right() * s, rect.bottom() * s)
            .intersect(&cut);
        if !area.intersect(&walk.clip).is_empty() {
            walk.painter.fill_rect(to_px(area), color);
        }
    }
}

/// Paints what is behind the selected part of a `Text`. `cut` is what cuts the text, if something does.
pub(crate) fn paint_selected(
    walk: &mut Walk<'_>,
    node: &Node,
    text: &TextNode,
    at: Place,
    cut: Option<IRect>,
) {
    let s = walk.geometry.scale;
    let [_, right, _, left] = walk.geometry.insets(&node.layout);
    let width = node.full_rect(walk.geometry.rtl).width;
    text.block.settle(walk.fonts, width - left - right);
    let cut = cut.unwrap_or_else(|| {
        let [left, top, right, bottom] = text.block.extent().map(|v| v * s);
        at.edges(left, top, right, bottom)
    });
    let range = text.selected.0 as usize..text.selected.1 as usize;
    let color = or_faint(0, node);
    selection(walk, &text.block, range, at, cut, color);
}

/// Paints what is inside a `TextInput` with these edges: what is selected, the text, and the caret.
pub(crate) fn paint(
    walk: &mut Walk<'_>,
    node: &Node,
    input: &InputNode,
    place: Place,
    edges: IRect,
) {
    let s = walk.geometry.scale;
    let (start, inside) = walk.content_box(node, place);
    let [top, right, bottom, left] = walk.geometry.insets(&node.layout);
    let rect = node.full_rect(walk.geometry.rtl);
    let (width, height) = (
        (rect.width - left - right).max(0.0),
        (rect.height - top - bottom).max(0.0),
    );
    input.block.settle(walk.fonts, rect.width - left - right);
    let offset = input.offset(width, height);
    let at = start.moved(-round(offset.x * s), -round(offset.y * s));
    // Letters reach a little beyond their lines. What is scrolled out can be seen up to the border above and below, but
    // not at the sides, where it would look like a mistake.
    let border = walk.geometry.inside(&node.layout, edges);
    let reach = if offset.x == 0.0 { round(4.0 * s) } else { 0 };
    let cut = IRect {
        left: inside.left.saturating_sub(reach),
        right: inside.right.saturating_add(reach),
        ..border
    }
    .intersect(&border);

    let own = node.inherited.color;
    let color = if !input.text().is_empty() {
        own
    } else if input.placeholder_color & 0xff != 0 {
        input.placeholder_color
    } else {
        // Half as strong as the text.
        (own & 0xffff_ff00) | ((own & 0xff) / 2)
    };
    let active = input.is_active();
    let composed = input.composed();
    let selected = input.shown_selection().range();
    if composed.is_none() && !selected.is_empty() && !input.text().is_empty() {
        let waits = !active && node.is(Interaction::Focused);
        if active {
            let color = or_faint(input.selection_color, node);
            selection(walk, &input.block, selected.clone(), at, cut, color);
        } else if waits {
            selection(walk, &input.block, selected.clone(), at, cut, GRAY);
        }
    }
    walk.block(&input.block, node, at, Some(cut), |span| Ink {
        color,
        underline: composed.is_some() && span == 1,
        strikethrough: false,
    });
    if composed.is_some() && !selected.is_empty() {
        clause(walk, input, node, selected, at, cut, color);
    }
    if input.editor.as_ref().is_some_and(|editor| editor.caret_on) {
        let caret = caret_rect(input, node.inherited.text.size, width, height);
        let area = start.edges(
            caret.left * s,
            caret.top * s,
            caret.right * s,
            caret.bottom * s,
        );
        let area = IRect {
            right: area.left.saturating_add(thickness(CARET * s) as i32),
            ..area
        };
        let color = if input.caret_color & 0xff != 0 {
            input.caret_color
        } else {
            own
        };
        let color = walk.filler.color(color);
        let area = area.intersect(&border);
        if !area.is_empty() {
            walk.painter.fill_rect(to_px(area), color);
        }
    }
}

/// Paints a thick line under the part of what is being composed that the input method is at.
fn clause(
    walk: &mut Walk<'_>,
    input: &InputNode,
    node: &Node,
    range: std::ops::Range<usize>,
    at: Place,
    cut: IRect,
    color: u32,
) {
    let s = walk.geometry.scale;
    let size = node.inherited.text.size;
    let color = walk.filler.color(color);
    let paragraph = input.block.paragraph.borrow();
    for rect in paragraph.selection(range) {
        let line = paragraph
            .lines()
            .iter()
            .find(|line| (line.top() - rect.y).abs() < 0.01);
        let Some(line) = line else { continue };
        let top = line.baseline() + size * 0.1;
        let area = at.edges(rect.x * s, top * s, rect.right() * s, top * s);
        let area = IRect {
            bottom: area
                .top
                .saturating_add(thickness((size * 0.125).max(2.0) * s) as i32),
            ..area
        };
        let area = area.intersect(&cut);
        if !area.is_empty() {
            walk.painter.fill_rect(to_px(area), color);
        }
    }
}
