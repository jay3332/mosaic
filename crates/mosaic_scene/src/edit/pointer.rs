//! Selecting with a pointer.

use std::ops::Range;

use mosaic_abi::{Interaction, NodeKind};
use mosaic_paint::Point as PxPoint;
use mosaic_text::{Cursor, Paragraph};

use crate::geometry::When;
use crate::{Button, Point, Pointer, PointerKind, Scene};

use super::change;
use super::field::{block_of, content_box, field, prepare, scroll_by, select};
use super::moves::Selection;
use super::texts;

/// By what a selection grows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Unit {
    Character,
    Word,
    Line,
}

/// A pointer that is held down and selects.
pub(super) struct Dragging {
    /// Where it was pressed.
    pub node: u32,
    /// Where it is now, in px of the window.
    pub pointer: Point,
    /// How far from that a finger is that holds a handle.
    pub grip: Point,
    pub unit: Unit,
    /// What was selected first, in characters as they are shown in that node. It stays selected.
    pub origin: Range<usize>,
    /// It moves the caret and selects nothing.
    pub caret_only: bool,
    /// The pointer is beyond an edge, and something is scrolled as long as it stays there.
    pub scrolls: bool,
    /// When that was last done.
    pub last: f64,
}

/// The unit around a position. All of it if words are a secret.
fn around(text: &Paragraph, at: Cursor, unit: Unit, secret: bool) -> Range<usize> {
    match unit {
        Unit::Character => at.index..at.index,
        _ if secret => 0..text.len(),
        Unit::Word => text.word_at(at),
        Unit::Line => text.hard_line_at(at.index),
    }
}

/// What is selected from a first unit to a position.
fn extend(origin: &Range<usize>, at: Cursor, unit: &Range<usize>, by: Unit) -> Selection {
    if by == Unit::Character {
        return Selection {
            anchor: origin.start,
            caret: at,
            column: None,
        };
    }
    if unit.start < origin.start {
        Selection::new(origin.end, unit.start)
    } else {
        Selection::new(origin.start, unit.end.max(origin.end))
    }
}

/// A point of the window in px relative to the corner of a node.
pub(super) fn to_local(scene: &Scene, ix: u32, at: Point) -> Option<Point> {
    let back = scene.geometry().window_of(ix, When::Now).invert()?;
    let at = back.apply(PxPoint::new(at.x, at.y));
    Some(Point::new(at.x, at.y))
}

/// The position closest to a point, which is relative to the corner of the node. In characters as they are shown.
pub(super) fn hit(scene: &Scene, ix: u32, at: Point) -> Cursor {
    let inner = content_box(scene, ix);
    let node = &scene.nodes[ix];
    let offset = field(scene, ix).map_or(Point::default(), |input| {
        input.offset(inner.width, inner.height)
    });
    block_of(node).map_or(Cursor::default(), |block| {
        block
            .paragraph
            .borrow()
            .hit(at.x - inner.x + offset.x, at.y - inner.y + offset.y)
    })
}

/// A selection in what is shown as one in the text.
fn in_text(scene: &Scene, ix: u32, shown: Selection) -> Selection {
    let Some(input) = field(scene, ix) else {
        return shown;
    };
    Selection {
        anchor: input.to_text(shown.anchor),
        caret: Cursor {
            index: input.to_text(shown.caret.index),
            ..shown.caret
        },
        column: None,
    }
}

pub(super) fn press(scene: &mut Scene, ix: u32, at: Point, pointer: &Pointer) -> bool {
    if pointer.button == Button::Middle || scene.nodes[ix].is(Interaction::Disabled) {
        return false;
    }
    let is_field = scene.nodes[ix].kind == NodeKind::TextInput;
    if is_field {
        texts::clear(scene);
        change::settle(scene, ix);
    }
    prepare(scene, ix);
    let touch = pointer.kind == PointerKind::Touch;
    let unit = match pointer.clicks {
        ..=1 => Unit::Character,
        2 => Unit::Word,
        _ => Unit::Line,
    };
    let cursor = hit(scene, ix, at);
    let secondary = pointer.button == Button::Secondary;
    if secondary && is_selected(scene, ix, cursor.index) {
        // A menu for what is selected.
        return false;
    }
    scene.edit.handles.by_touch = touch;
    let secret = field(scene, ix).is_some_and(|input| input.secure);
    let Some(range) = block_of(&scene.nodes[ix])
        .map(|block| around(&block.paragraph.borrow(), cursor, unit, secret))
    else {
        return false;
    };
    let extends = pointer.modifiers.shift && unit == Unit::Character && !touch;
    let mut node = ix;
    let origin = if is_field {
        let origin = match field(scene, ix) {
            Some(input) if extends => {
                let anchor = input.shown_selection().anchor;
                anchor..anchor
            }
            _ => range.clone(),
        };
        let to = extend(&origin, cursor, &range, unit);
        select(scene, ix, in_text(scene, ix, to));
        origin
    } else if let Some(anchor) = texts::anchor(scene).filter(|_| extends) {
        texts::extend_to(scene, texts::End { node: ix, cursor });
        node = anchor.node;
        anchor.cursor.index..anchor.cursor.index
    } else {
        let to = extend(&range, cursor, &range, unit);
        texts::set(scene, ix, to);
        range
    };
    let window = scene.geometry().window_of(ix, When::Now);
    let pointer = window.apply(PxPoint::new(at.x, at.y));
    let selects = !secondary && !(touch && unit == Unit::Character);
    scene.edit.dragging = selects.then(|| Dragging {
        node,
        pointer: Point::new(pointer.x, pointer.y),
        grip: Point::default(),
        unit,
        origin,
        caret_only: false,
        scrolls: false,
        last: scene.now,
    });
    selects
}

/// Whether a position is inside of what is selected.
fn is_selected(scene: &Scene, ix: u32, at: usize) -> bool {
    let range = match field(scene, ix) {
        Some(input) => input.shown_selection().range(),
        None => texts::selected_in(scene, ix),
    };
    !range.is_empty() && (range.start..=range.end).contains(&at)
}

/// The pointer is somewhere else in the window.
pub(super) fn drag(scene: &mut Scene, pointer: Point) {
    let now = scene.now;
    let Some(dragging) = &mut scene.edit.dragging else {
        return;
    };
    let grip = dragging.grip;
    dragging.pointer = Point::new(pointer.x - grip.x, pointer.y - grip.y);
    let was_scrolling = dragging.scrolls;
    follow(scene);
    let scrolls = way(scene).is_some();
    if let Some(dragging) = &mut scene.edit.dragging {
        dragging.scrolls = scrolls;
        if !was_scrolling {
            dragging.last = now;
        }
    }
}

/// Selects up to where the pointer is.
fn follow(scene: &mut Scene) {
    let Some(Dragging {
        node,
        pointer,
        unit,
        ref origin,
        caret_only,
        ..
    }) = scene.edit.dragging
    else {
        return;
    };
    let origin = origin.clone();
    if scene.nodes[node].kind != NodeKind::TextInput {
        let Some((over, cursor)) = texts::nearest(scene, node, pointer) else {
            return;
        };
        let Some(range) = block_of(&scene.nodes[over])
            .map(|block| around(&block.paragraph.borrow(), cursor, unit, false))
        else {
            return;
        };
        if over == node {
            let to = extend(&origin, cursor, &range, unit);
            if !(scene.edit.handles.by_touch && to.is_empty()) {
                texts::set(scene, node, to);
            }
        } else {
            let before = texts::is_before(scene, over, node);
            let (anchor, to) = match (before, unit) {
                (_, Unit::Character) => (origin.start, cursor),
                (true, _) => (origin.end, range.start.into()),
                (false, _) => (origin.start, range.end.into()),
            };
            let anchor = texts::End {
                node,
                cursor: anchor.into(),
            };
            let caret = texts::End {
                node: over,
                cursor: to,
            };
            texts::between(scene, anchor, caret);
        }
        return;
    }
    prepare(scene, node);
    let Some(at) = to_local(scene, node, pointer) else {
        return;
    };
    // Beyond the edges, the text is scrolled gradually.
    let inner = content_box(scene, node);
    let at = Point {
        x: at.x.clamp(inner.x, inner.right()),
        y: at.y.clamp(inner.y, (inner.bottom() - 1.0).max(inner.y)),
    };
    let cursor = hit(scene, node, at);
    let secret = field(scene, node).is_some_and(|input| input.secure);
    let Some(range) = block_of(&scene.nodes[node])
        .map(|block| around(&block.paragraph.borrow(), cursor, unit, secret))
    else {
        return;
    };
    let to = if caret_only {
        Selection::at(cursor)
    } else {
        extend(&origin, cursor, &range, unit)
    };
    if scene.edit.handles.by_touch && !caret_only && to.is_empty() {
        // The two handles would lie on each other.
        return;
    }
    select(scene, node, in_text(scene, node, to));
    // The pointer is there, so it can be seen as far as it has to be.
    scene.edit.reveal = false;
}

/// How far a position is beyond two edges.
fn beyond(at: f32, from: f32, to: f32) -> f32 {
    at - at.clamp(from, to.max(from))
}

/// Finds what has to be scrolled to see more in the direction in which the pointer has left it: the field, or a `Scroll`
/// around. The result is that node, and how far the pointer is beyond its edge.
fn way(scene: &Scene) -> Option<(u32, Point)> {
    let &Dragging { node, pointer, .. } = scene.edit.dragging.as_ref()?;
    let open = |by: f32, now: f32, least: f32, most: f32| {
        let closed = by < 0.0 && now <= least || by > 0.0 && now >= most;
        if closed { 0.0 } else { by }
    };
    if let Some(input) = field(scene, node) {
        let at = to_local(scene, node, pointer)?;
        let inner = content_box(scene, node);
        let now = input.offset(inner.width, inner.height);
        let (least, most) = input.limits(inner.width, inner.height);
        let x = beyond(at.x, inner.x, inner.right());
        let y = beyond(at.y, inner.y, inner.bottom());
        let by = Point {
            x: open(x, now.x, least.x, most.x),
            y: open(y, now.y, least.y, most.y),
        };
        if by != Point::default() {
            return Some((node, by));
        }
    }
    let mut at = node;
    while !scene.nodes[at].is_layer() {
        at = scene.nodes.parent(at)?;
        let Some(scroll) = scene.nodes[at].scroll() else {
            continue;
        };
        let local = to_local(scene, at, pointer)?;
        let [top, _, _, left] = scene
            .geometry()
            .borders(&scene.nodes[at])
            .map(|v| v / scene.window.scale);
        let rtl = scene.nodes[at].is_rtl();
        let (now, view) = (scroll.offset, scroll.viewport);
        let least = scroll.clamped(Point::new(f32::MIN, f32::MIN), rtl);
        let most = scroll.clamped(Point::new(f32::MAX, f32::MAX), rtl);
        let by = Point {
            x: open(
                beyond(local.x, left, left + view.width),
                now.x,
                least.x,
                most.x,
            ),
            y: open(
                beyond(local.y, top, top + view.height),
                now.y,
                least.y,
                most.y,
            ),
        };
        if by != Point::default() {
            return Some((at, by));
        }
    }
    None
}

/// Goes on scrolling while the pointer is held beyond an edge.
pub(super) fn advance(scene: &mut Scene, now: f64) {
    let Some(dragging) = scene.edit.dragging.as_mut().filter(|d| d.scrolls) else {
        return;
    };
    let time = (now - dragging.last).clamp(0.0, 50.0) as f32;
    dragging.last = now;
    let Some((ix, by)) = way(scene) else {
        if let Some(dragging) = &mut scene.edit.dragging {
            dragging.scrolls = false;
        }
        return;
    };
    // Faster the further away the pointer is, in px per ms.
    let step = |by: f32| by.signum() * (by.abs() * 0.01 + 0.05).min(4.0) * time;
    let by = Point {
        x: if by.x == 0.0 { 0.0 } else { step(by.x) },
        y: if by.y == 0.0 { 0.0 } else { step(by.y) },
    };
    if let Some(offset) = scene.nodes[ix].scroll().map(|scroll| scroll.offset) {
        scene.drop_wish(ix);
        scene.set_offset(ix, Point::new(offset.x + by.x, offset.y + by.y));
    } else {
        scroll_by(scene, ix, by);
    }
    follow(scene);
}

/// When there is more to scroll.
pub(super) fn next(scene: &Scene) -> Option<f64> {
    let dragging = scene.edit.dragging.as_ref()?;
    dragging.scrolls.then_some(scene.now)
}
