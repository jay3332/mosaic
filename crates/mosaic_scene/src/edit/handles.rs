//! Handles at the ends of selected text, for fingers. They lie above everything else in the window.

use mosaic_paint::{Affine, Color, IRect, Painter, Point as PxPoint, RRect, Rect as PxRect};
use mosaic_text::Cursor;

use crate::geometry::When;
use crate::place::{overlap, round, union};
use crate::{Point, Scene, System};

use super::field::{block_of, content_box, field, rights};
use super::paint::accent;
use super::pointer::{Dragging, Unit};
use super::texts;

/// Radius of a drop, and of the dot on a line, in px.
const DROP: f32 = 10.0;
const DOT: f32 = 5.5;

/// Fingers are less exact than what they see.
const REACH: f32 = 22.0;

/// What a handle is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    /// The first end of a selection.
    First,
    Last,
    /// The caret.
    Caret,
}

/// A handle on the screen, in device pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Handle {
    what: What,
    /// The upper and the lower end of the caret that it stands for.
    top: (i32, i32),
    bottom: (i32, i32),
    color: u32,
    /// A line with a dot, or a drop.
    dot: bool,
    /// Device pixels per px.
    scale: f32,
}

/// The handles of the window.
#[derive(Default)]
pub(super) struct Handles {
    /// The last thing that selected was a finger.
    pub by_touch: bool,
    shown: [Option<Handle>; 2],
}

impl Handles {
    /// What they cover.
    pub fn areas(&self, out: &mut Vec<IRect>) {
        out.extend(self.shown.iter().flatten().map(Handle::area));
    }
}

impl Handle {
    /// The round part: its center and radius.
    fn knob(&self) -> (PxPoint, f32) {
        let ((_, top), (x, bottom)) = (self.top, self.bottom);
        if self.dot {
            let r = DOT * self.scale;
            let (x, y) = match self.what {
                What::First => (self.top.0 as f32, top as f32 - r),
                _ => (x as f32, bottom as f32 + r),
            };
            return (PxPoint::new(x, y), r);
        }
        let r = DROP * self.scale;
        let (x, y) = (x as f32, bottom as f32);
        let center = match self.what {
            What::First => PxPoint::new(x - r, y + r),
            What::Last => PxPoint::new(x + r, y + r),
            What::Caret => PxPoint::new(x, y + r * std::f32::consts::SQRT_2),
        };
        (center, r)
    }

    fn line(&self) -> PxRect {
        let half = self.scale.round().max(1.0);
        PxRect {
            left: self.top.0.min(self.bottom.0) as f32 - half,
            top: self.top.1 as f32,
            right: self.top.0.max(self.bottom.0) as f32 + half,
            bottom: self.bottom.1 as f32,
        }
    }

    fn area(&self) -> IRect {
        let (c, r) = self.knob();
        let knob = PxRect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r);
        let all = if self.dot {
            union(&knob, &self.line())
        } else {
            // To the tip.
            let (x, y) = (self.bottom.0 as f32, self.bottom.1 as f32);
            union(&knob, &PxRect::new(x, y, 0.0, 0.0))
        };
        all.outer().grow(1)
    }

    fn paint(&self, painter: &mut dyn Painter) {
        let color = Color::hex(self.color);
        let (center, r) = self.knob();
        if self.dot {
            painter.fill_rect(self.line(), color);
            painter.fill_rrect(&RRect::circle(center, r), &color.into());
            return;
        }
        // Round but for the corner at the tip.
        let square = PxRect::new(center.x - r, center.y - r, 2.0 * r, 2.0 * r);
        let radii = match self.what {
            What::First => [r, 0.0, r, r],
            _ => [0.0, r, r, r],
        };
        let shape = RRect::new(square, radii);
        if self.what == What::Caret {
            painter.save();
            painter.transform(&Affine::rotate(45.0).around(center));
            painter.fill_rrect(&shape, &color.into());
            painter.restore();
        } else {
            painter.fill_rrect(&shape, &color.into());
        }
    }
}

/// The handle at a position in a node, if that can be seen.
fn handle(scene: &Scene, ix: u32, what: What, cursor: Cursor) -> Option<Handle> {
    let geometry = scene.geometry();
    let found = geometry.locate(ix, When::Now, scene.window.pixels())?;
    let node = &scene.nodes[ix];
    let inner = content_box(scene, ix);
    let caret = block_of(node)?.paragraph.borrow().caret(cursor);
    let (mut x, mut y) = (inner.x + caret.x, inner.y + caret.y);
    let mut color = accent(node);
    if let Some(input) = field(scene, ix) {
        let offset = input.offset(inner.width, inner.height);
        (x, y) = (x - offset.x, y - offset.y);
        let middle = y + caret.height / 2.0;
        if x < inner.x - 1.0
            || x > inner.right() + 1.0
            || middle < inner.y
            || middle > inner.bottom()
        {
            return None;
        }
        if input.caret_color & 0xff != 0 {
            color = input.caret_color;
        }
    }
    let m = geometry.window_of(ix, When::Now);
    let scale = scene.window.scale;
    let on_screen = |y: f32| {
        let p = m.apply(PxPoint::new(x, y));
        (round(p.x * scale), round(p.y * scale))
    };
    let (top, bottom) = (on_screen(y), on_screen(y + caret.height));
    let (x, y) = (top.0.midpoint(bottom.0), top.1.midpoint(bottom.1));
    let clip = found.clip;
    let visible = clip.left <= x && x <= clip.right && clip.top <= y && y <= clip.bottom;
    visible.then_some(Handle {
        what,
        top,
        bottom,
        // Something is under it.
        color: color | 0xff,
        dot: scene.system == System::Apple,
        scale,
    })
}

/// The ends of what is selected in texts, the one that comes first in the tree first.
fn ends(scene: &Scene) -> Option<[texts::End; 2]> {
    let marked = scene.edit.marked.as_ref()?;
    let (first, _) = marked.ends()?;
    let (a, b) = (marked.anchor, marked.caret);
    let in_order = if a.node == b.node {
        a.cursor.index <= b.cursor.index
    } else {
        // Nothing may be selected in the first one, if the end is at its end.
        a.node == first || (b.node != first && texts::is_before(scene, a.node, b.node))
    };
    Some(if in_order { [a, b] } else { [b, a] })
}

/// Which handles there have to be.
fn wanted(scene: &Scene) -> [Option<Handle>; 2] {
    if !scene.edit.handles.by_touch {
        return [None; 2];
    }
    if let Some([a, b]) = ends(scene) {
        return [
            handle(scene, a.node, What::First, Cursor::new(a.cursor.index)),
            handle(scene, b.node, What::Last, Cursor::after(b.cursor.index)),
        ];
    }
    let Some(ix) = scene.edit.active else {
        return [None; 2];
    };
    let Some(input) = field(scene, ix).filter(|i| !i.is_composing() && !i.text().is_empty()) else {
        return [None; 2];
    };
    let selection = input.shown_selection();
    let range = selection.range();
    if !range.is_empty() {
        return [
            handle(scene, ix, What::First, Cursor::new(range.start)),
            handle(scene, ix, What::Last, Cursor::after(range.end)),
        ];
    }
    // Apple systems have none for the caret: there, it is moved itself.
    let caret = scene.system != System::Apple && rights(scene, ix).is_some();
    [
        caret
            .then(|| handle(scene, ix, What::Caret, selection.caret))
            .flatten(),
        None,
    ]
}

/// Decides which handles there are, once everything is in its place.
pub(super) fn finish(scene: &mut Scene) {
    let new = wanted(scene);
    let old = std::mem::replace(&mut scene.edit.handles.shown, new);
    if old != new {
        for handle in old.iter().chain(&new).flatten() {
            scene.damage.add(handle.area());
        }
    }
}

/// Takes hold of the handle at a point of the window. The result is the node that positions are relative to.
pub(super) fn grab(scene: &mut Scene, at: Point) -> Option<u32> {
    let scale = scene.window.scale;
    let (x, y) = (at.x * scale, at.y * scale);
    let distance = |handle: &Handle| {
        let (c, _) = handle.knob();
        (c.x - x).hypot(c.y - y)
    };
    let handles = scene.edit.handles.shown.iter().flatten();
    let handle = *handles.min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    if distance(&handle) > REACH * scale {
        return None;
    }
    let other = |[first, last]: [usize; 2]| match handle.what {
        What::First => last,
        _ => first,
    };
    let (node, origin) = if let Some([a, b]) = ends(scene) {
        let end = if handle.what == What::First { b } else { a };
        (end.node, end.cursor.index)
    } else {
        let ix = scene.edit.active?;
        let range = field(scene, ix)?.shown_selection().range();
        (ix, other([range.start, range.end]))
    };
    // The finger moves the middle of the caret, however far away from that it is.
    let middle = Point {
        x: (handle.top.0 + handle.bottom.0) as f32 / 2.0 / scale,
        y: (handle.top.1 + handle.bottom.1) as f32 / 2.0 / scale,
    };
    scene.edit.dragging = Some(Dragging {
        node,
        pointer: middle,
        grip: Point::new(at.x - middle.x, at.y - middle.y),
        unit: Unit::Character,
        origin: origin..origin,
        caret_only: handle.what == What::Caret,
        scrolls: false,
        last: scene.now,
    });
    Some(node)
}

/// Paints the handles over everything else.
pub(crate) fn paint(state: &super::EditState, painter: &mut dyn Painter, clip: IRect) {
    for handle in state.handles.shown.iter().flatten() {
        if overlap(&handle.area(), &clip) {
            handle.paint(painter);
        }
    }
}
