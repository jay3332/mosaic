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
/// Only the nearest `Scroll` counts, as in CSS. If there is none, or it doesn't scroll along the axis of the edge, nothing moves.
pub fn sticky_shift<T: Tree>(tree: &T, id: T::Id, position: Point, window_rtl: bool) -> Point {
    let edge = tree.style(id).sticky;
    let along_y = match edge {
        Sticky::Off => return Point::default(),
        Sticky::Top | Sticky::Bottom => true,
        Sticky::Start | Sticky::End => false,
    };
    let Some(parent) = tree.parent(id) else {
        return Point::default();
    };
    let mut view = tree.cache(id).rect();
    let parent_style = tree.style(parent);
    let parent_rect = tree.cache(parent).rect();
    let (left, right) = {
        let (start, end) = (
            parent_style.lead_x(),
            parent_style.inset_x() - parent_style.lead_x(),
        );
        match tree.is_rtl(parent, window_rtl) {
            true => (end, start),
            false => (start, end),
        }
    };
    let mut limits = Rect {
        x: left,
        y: parent_style.lead_y(),
        width: parent_rect.width - left - right,
        height: parent_rect.height - parent_style.inset_y(),
    };
    let mut at = parent;
    loop {
        let style = tree.style(at);
        let rect = tree.cache(at).rect();
        if tree.kind(at) == NodeKind::Scroll {
            if style.axis != Axis::Both && (style.axis == Axis::Vertical) != along_y {
                return Point::default();
            }
            let rtl = tree.is_rtl(at, window_rtl);
            let (start, end) = (length(style.border.start), length(style.border.end));
            let left = if rtl { end } else { start };
            let visible = Rect {
                x: left + position.x,
                y: length(style.border.top) + position.y,
                width: rect.width - start - end,
                height: rect.height - length(style.border.top) - length(style.border.bottom),
            };
            if at == parent {
                // Directly in the scroll, it may go wherever content goes.
                let content = content_size(tree, at);
                let first = if rtl {
                    visible.width - content.width
                } else {
                    0.0
                };
                let (pad_left, pad_right) = if rtl {
                    (length(style.pad.end), length(style.pad.start))
                } else {
                    (length(style.pad.start), length(style.pad.end))
                };
                limits = Rect {
                    x: left + first + pad_left,
                    y: length(style.border.top) + length(style.pad.top),
                    width: content.width - pad_left - pad_right,
                    height: content.height - length(style.pad.top) - length(style.pad.bottom),
                };
            }
            return stick(edge, view, limits, visible, tree.is_rtl(id, window_rtl));
        }
        let Some(next) = tree.parent(at) else {
            return Point::default();
        };
        if tree.kind(at) == NodeKind::Layer {
            return Point::default();
        }
        for moved in [&mut view, &mut limits] {
            moved.x += rect.x;
            moved.y += rect.y;
        }
        at = next;
    }
}
