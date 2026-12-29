//! Where a layer goes.

use mosaic_abi::Anchor;

use crate::{Point, Rect, Size};

/// Where a layer goes, in window coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    /// Its top left corner.
    pub at: Point,
    /// It is on the other side of its parent than its anchor says, because there was no room. An arrow or an entrance animation points the other way.
    pub flipped: bool,
}

/// Places a layer of size `size`.
///
/// `parent` is the box of the view the layer is in, `pointer` where the pointer is, and `window` the size of the window, all in window coordinates.
/// `gap` is the distance to the parent, or to the edge of the window for the anchors along it.
///
/// - A layer that doesn't fit on its side of the parent goes to the other side if there is more room there.
/// - Then it moves as little as needed to be inside the window. If it is larger than the window, its top start corner shows.
pub fn place_layer(
    anchor: Anchor,
    size: Size,
    parent: Rect,
    pointer: Point,
    window: Size,
    gap: f32,
    rtl: bool,
) -> Placement {
    let gap = gap.max(0.0);
    if rtl {
        // Everything below is written for left to right.
        let mirrored = Rect {
            x: window.width - parent.right(),
            ..parent
        };
        let pointer = Point::new(window.width - pointer.x, pointer.y);
        let mut placed = place_layer(anchor, size, mirrored, pointer, window, gap, false);
        placed.at.x = window.width - placed.at.x - size.width;
        return placed;
    }
    let middle = Point {
        x: (window.width - size.width) / 2.0,
        y: (window.height - size.height) / 2.0,
    };
    let last = Point {
        x: window.width - size.width - gap,
        y: window.height - size.height - gap,
    };
    let mut flipped = false;
    // Before or after [from, to] along one axis: where it was asked to be, or the other side if that has more room.
    let mut beside = |after: bool, from: f32, to: f32, length: f32, limit: f32| {
        let (room_before, room_after) = (from - gap, limit - to - gap);
        let (room, other) = if after {
            (room_after, room_before)
        } else {
            (room_before, room_after)
        };
        flipped = length > room && other > room;
        if after != flipped {
            to + gap
        } else {
            from - gap - length
        }
    };
    let centered = parent.x + (parent.width - size.width) / 2.0;
    let mut below =
        |after: bool| beside(after, parent.y, parent.bottom(), size.height, window.height);
    let at = match anchor {
        Anchor::Window => middle,
        Anchor::WindowTop => Point::new(middle.x, gap),
        Anchor::WindowBottom => Point::new(middle.x, last.y),
        Anchor::WindowStart => Point::new(gap, middle.y),
        Anchor::WindowEnd => Point::new(last.x, middle.y),
        Anchor::WindowBottomEnd => last,
        Anchor::WindowTopEnd => Point::new(last.x, gap),
        Anchor::WindowTopStart => Point::new(gap, gap),
        Anchor::WindowBottomStart => Point::new(gap, last.y),
        // Whoever knows the caret gives its line as the parent.
        Anchor::Below | Anchor::Caret => Point::new(parent.x, below(true)),
        Anchor::BelowEnd => Point::new(parent.right() - size.width, below(true)),
        Anchor::BelowCenter => Point::new(centered, below(true)),
        Anchor::Above => Point::new(parent.x, below(false)),
        Anchor::AboveCenter => Point::new(centered, below(false)),
        Anchor::After | Anchor::Before => Point::new(
            beside(
                anchor == Anchor::After,
                parent.x,
                parent.right(),
                size.width,
                window.width,
            ),
            parent.y,
        ),
        Anchor::Pointer => Point::new(
            beside(true, pointer.x, pointer.x, size.width, window.width),
            pointer.y,
        ),
    };
    Placement {
        at: Point {
            x: at.x.min(window.width - size.width).max(0.0),
            y: at.y.min(window.height - size.height).max(0.0),
        },
        flipped,
    }
}
