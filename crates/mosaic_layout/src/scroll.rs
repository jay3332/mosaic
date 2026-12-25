//! Scrolling: how large content is, and views that stick to an edge.

use mosaic_abi::{Axis, NodeKind, Sticky};

use crate::{
    Point, Rect, Size, Tree,
    tree::{Flags, length},
};

/// Size of what a `Scroll` shows when scrolled all the way: its children and padding, and at least its own box without the border.
///
/// The largest scroll position along an axis is this minus the size of the box without the border.
pub fn content_size<T: Tree>(tree: &T, scroll: T::Id) -> Size {
    let style = tree.style(scroll);
    let rect = tree.cache(scroll).rect();
    let border = style.border;
    let (start_border, end_border) = (length(border.start), length(border.end));
    let mut size = Size {
        width: (rect.width - start_border - end_border).max(0.0),
        height: (rect.height - length(border.top) - length(border.bottom)).max(0.0),
    };
    let (mut left, mut right, mut bottom) = (f32::MAX, f32::MIN, f32::MIN);
    for &child in tree.children(scroll) {
        let cache = tree.cache(child);
        if !cache.has(Flags::LAYER) {
            let rect = cache.rect();
            left = left.min(rect.x);
            right = right.max(rect.right());
            bottom = bottom.max(rect.bottom());
        }
    }
    if left <= right {
        // From the edge where content starts: in a right-to-left tree, that is the right one, and content continues to the left.
        let width = if tree.cache(scroll).has(Flags::RTL) {
            rect.width - start_border - left
        } else {
            right - start_border
        } + length(style.pad.end);
        if style.axis != Axis::Vertical {
            size.width = size.width.max(width);
        }
        if style.axis != Axis::Horizontal {
            size.height = size
                .height
                .max(bottom - length(border.top) + length(style.pad.bottom));
        }
    }
    size
}

/// How far a view moves to stay at an edge of what is visible.
///
/// `view` is its box before moving, `parent` the content box of the view it is in, which it never leaves, and `visible` the part of the
/// content that shows. All three are in the same coordinates. `rtl` swaps start and end.
pub fn stick(edge: Sticky, view: Rect, parent: Rect, visible: Rect, rtl: bool) -> Point {
    // Moves [at, at + size] forward to the start of what is visible, or back to its end, without leaving the parent.
    let forward =
        |at: f32, end: f32, visible: f32, limit: f32| (visible - at).min(limit - end).max(0.0);
    let back =
        |at: f32, end: f32, visible: f32, limit: f32| (visible - end).max(limit - at).min(0.0);
    let left = || {
        Point::new(
            forward(view.x, view.right(), visible.x, parent.right()),
            0.0,
        )
    };
    let right = || Point::new(back(view.x, view.right(), visible.right(), parent.x), 0.0);
    match edge {
        Sticky::Off => Point::default(),
        Sticky::Top => Point::new(
            0.0,
            forward(view.y, view.bottom(), visible.y, parent.bottom()),
        ),
        Sticky::Bottom => Point::new(0.0, back(view.y, view.bottom(), visible.bottom(), parent.y)),
        Sticky::Start if rtl => right(),
        Sticky::Start => left(),
        Sticky::End if rtl => left(),
        Sticky::End => right(),
    }
}

/// How far a view with `sticky` moves from its box when the `Scroll` around it is at `position`: the distance scrolled right and down.
/// (Where a `Scroll` runs from right to left, its content continues to the left and `position.x` is 0 or negative, as in browsers.)
///
/// Only the nearest `Scroll` counts, as in CSS. If there is none, or it doesn't scroll along the axis of the edge, nothing moves. If views around
/// it stick too, its box is where they have taken it.
pub fn sticky_shift<T: Tree>(tree: &T, id: T::Id, position: Point, window_rtl: bool) -> Point {
    if tree.style(id).sticky == Sticky::Off {
        return Point::default();
    }
    // Where the view is in the scroll, and in each view on the way there that sticks too.
    let rect = tree.cache(id).rect();
    let mut place = Point::new(rect.x, rect.y);
    let mut around = Vec::new();
    let mut at = id;
    let scroll = loop {
        let Some(parent) = tree.parent(at) else {
            return Point::default();
        };
        match tree.kind(parent) {
            NodeKind::Scroll => break parent,
            NodeKind::Layer => return Point::default(),
            _ => {}
        }
        if tree.style(parent).sticky != Sticky::Off {
            around.push((parent, place));
        }
        let rect = tree.cache(parent).rect();
        place = Point::new(place.x + rect.x, place.y + rect.y);
        at = parent;
    };
    let mut moved = Point::default();
    for (outer, inside) in around.into_iter().rev() {
        let place = Point::new(place.x - inside.x + moved.x, place.y - inside.y + moved.y);
        let shift = shift_at(tree, outer, place, scroll, position, window_rtl);
        moved = Point::new(moved.x + shift.x, moved.y + shift.y);
    }
    let place = Point::new(place.x + moved.x, place.y + moved.y);
    shift_at(tree, id, place, scroll, position, window_rtl)
}

/// How far a view moves that is at `place` in the scroll around it.
fn shift_at<T: Tree>(
    tree: &T,
    id: T::Id,
    place: Point,
    scroll: T::Id,
    position: Point,
    window_rtl: bool,
) -> Point {
    let edge = tree.style(id).sticky;
    let along_y = matches!(edge, Sticky::Top | Sticky::Bottom);
    let style = tree.style(scroll);
    if style.axis != Axis::Both && (style.axis == Axis::Vertical) != along_y {
        return Point::default();
    }
    // Each view has its start where its own direction begins.
    let sides = |rtl: bool, start: f32, end: f32| if rtl { (end, start) } else { (start, end) };
    let rtl = tree.is_rtl(scroll, window_rtl);
    let border = &style.border;
    let (left, right) = sides(rtl, length(border.start), length(border.end));
    let rect = tree.cache(scroll).rect();
    let visible = Rect {
        x: left + position.x,
        y: length(border.top) + position.y,
        width: rect.width - left - right,
        height: rect.height - length(border.top) - length(border.bottom),
    };
    let rect = tree.cache(id).rect();
    let view = Rect::new(place.x, place.y, rect.width, rect.height);
    let limits = match tree.parent(id) {
        Some(parent) if parent != scroll => {
            let style = tree.style(parent);
            let size = tree.cache(parent).rect();
            let lead = style.lead_x();
            let (left, right) = sides(
                tree.is_rtl(parent, window_rtl),
                lead,
                style.inset_x() - lead,
            );
            Rect {
                x: place.x - rect.x + left,
                y: place.y - rect.y + style.lead_y(),
                width: size.width - left - right,
                height: size.height - style.inset_y(),
            }
        }
        // Directly in the scroll, it may go wherever content goes.
        _ => {
            let content = content_size(tree, scroll);
            let first = if rtl {
                visible.width - content.width
            } else {
                0.0
            };
            let pad = &style.pad;
            let (pad_left, pad_right) = sides(rtl, length(pad.start), length(pad.end));
            Rect {
                x: left + first + pad_left,
                y: length(border.top) + length(pad.top),
                width: content.width - pad_left - pad_right,
                height: content.height - length(pad.top) - length(pad.bottom),
            }
        }
    };
    stick(edge, view, limits, visible, tree.is_rtl(id, window_rtl))
}
