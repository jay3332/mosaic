//! What the scene asks of the program, and what a frame gives back.

use std::ops::Range;

use mosaic_abi::EventId;
use mosaic_paint::{IRect, Pixmap};

use crate::{Canvas, EventData, ImageRef, Items, NodeId, Scene, Size};

/// The program behind a scene. An interpreter and compiled programs implement it.
///
/// Every method that gets the scene may change it in any way, except by calling [`Scene::frame`] or [`Scene::input`].
/// None is called for a view that was removed, also while its `exit` transition still shows it.
pub trait Host {
    /// One turn: runs what listens to the event, and brings views up to date. True when a handler has used the key or the wheel.
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool;

    /// Runs the `arrange` of a `layout`, for a node of kind `Custom`: places its children and returns its own size,
    /// without padding and border. `Limits` in the standard library are the size of its content box; a side without
    /// a limit is [`UNLIMITED`](crate::UNLIMITED). Called again whenever something it saw changed, maybe several
    /// times.
    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, node: NodeId, limits: Size) -> Size;

    /// Runs the `paint` of a `draw`, for a node of kind `Canvas`. Called after its size changed and after
    /// [`Scene::redraw`]; until then the scene repeats what was drawn.
    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size);

    /// A node has a new size for someone that [`Scene::watch_size`] was called for: sets `self.width` and `self.height`
    /// of that instance. `watcher` is its number, which counts the calls for this node from 0.
    /// [`settle`](Self::settle) follows when all are told.
    fn resized(&mut self, scene: &mut Scene, node: NodeId, watcher: usize, size: Size);

    /// The pointer, a press or the focus came to a node or left it, and [`Scene::watch_state`] was called for that. What holds now is said
    /// by [`Scene::is`]. It is called before the events that belong to it.
    fn state_changed(&mut self, _scene: &mut Scene, _node: NodeId) {}

    /// The focus has come to a `TextInput` or has left them all: see [`Scene::is_typing`]. It is called before the events that belong to it.
    fn typing_changed(&mut self, _scene: &mut Scene, _is_typing: bool) {}

    /// A finger has rested on a view with `carry` for so long that it has come loose. The finger covers it, so it should feel that.
    fn came_loose(&mut self) {}

    /// Makes exactly these items of a lazy container exist, each as one child, in order: keeps those that are there
    /// already, makes the others before, between or after them, and removes the rest.
    ///
    /// The ranges are in order and don't touch. Nearly always it is one. An item that is pressed or has the focus stays
    /// however far away it is, so it can have a range of its own. A program that can't leave out what is between them
    /// makes that too, and says so with [`Scene::name_items`].
    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]);

    /// Fires timers that are due, and finishes the turn: watches, tasks and view updates.
    fn settle(&mut self, scene: &mut Scene, now: f64);

    /// Runs `mount`s and `appear` handlers of what is new, in tree order, and finishes the turn. Called in every
    /// frame, after layout.
    fn mounted(&mut self, scene: &mut Scene, now: f64);

    /// Whether the condition of a `drop` holds. `handler` is its place in what [`Scene::set_drops`] got. `from` is the view that
    /// is carried, or nothing for files and text from outside. Must not change anything.
    fn may_drop(
        &mut self,
        scene: &mut Scene,
        target: NodeId,
        handler: usize,
        from: Option<NodeId>,
    ) -> bool {
        let _ = (scene, target, handler, from);
        true
    }

    /// The items between which a `drop` with `before` puts a value. Nothing if there is no list for them.
    fn drop_items(&mut self, scene: &mut Scene, target: NodeId, handler: usize) -> Option<Items> {
        let _ = (scene, target, handler);
        None
    }

    /// Asked right after a [`Carried`](crate::Carried) was told: the item that shows now what was carried.
    fn dropped(&mut self, scene: &mut Scene, target: NodeId, handler: usize) -> Option<NodeId> {
        let _ = (scene, target, handler);
        None
    }

    /// When the next timer is due.
    fn wake_at(&self) -> Option<f64>;

    /// A picture is on the screen, or close to it, that the scene doesn't have yet. Called once for each. Answer with
    /// [`Scene::set_image`], now or later.
    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef) {
        let _ = (scene, image);
    }

    /// A [drawing](crate::Picture::drawing) is shown larger than it is, and should have so many pixels there. Answer with
    /// [`Scene::set_image`] and the same picture with these as [`larger`](crate::Picture::larger), now or later. Until then the pixels are
    /// enlarged that it has.
    fn larger_image_wanted(&mut self, scene: &mut Scene, image: ImageRef, width: u32, height: u32) {
        let _ = (scene, image, width, height);
    }
}

/// What [`Scene::frame`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Pixels of the last frame to copy to another place, before anything is painted.
    pub moves: Vec<Move>,
    /// What to paint again, in device pixels. Each part has to be painted with one call of [`Scene::paint`]: a view
    /// that blurs what is behind it must be painted as a whole.
    pub damage: Vec<IRect>,
    /// When to call [`Scene::frame`] again, if nothing happens before. A time that isn't later than this frame's means
    /// with the next picture of the display.
    pub next: Option<f64>,
}

impl Frame {
    /// True when the last picture is still right.
    pub fn is_unchanged(&self) -> bool {
        self.moves.is_empty() && self.damage.is_empty()
    }
}

/// Pixels that move within the window, because something scrolled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// The part of the window that they stay in.
    pub area: IRect,
    /// How far to the right.
    pub x: i32,
    /// How far down.
    pub y: i32,
}

impl Move {
    /// Moves the pixels in a picture that holds the last frame.
    pub fn apply(&self, pixmap: &mut Pixmap) {
        let area = self.area.intersect(&pixmap.bounds());
        let (width, height) = (area.width() as i32, area.height() as i32);
        let (x, y) = (self.x, self.y);
        if x.unsigned_abs() as i64 >= i64::from(width)
            || y.unsigned_abs() as i64 >= i64::from(height)
        {
            return;
        }
        let stride = pixmap.width() as usize;
        let pixels = pixmap.pixels_mut();
        let from_x = (area.left + (-x).max(0)) as usize;
        let to_x = (area.left + x.max(0)) as usize;
        let length = (width - x.abs()) as usize;
        let mut row = |to: i32| {
            let from = (to - y) as usize * stride + from_x;
            pixels.copy_within(from..from + length, to as usize * stride + to_x);
        };
        let rows = area.top + y.max(0)..area.bottom + y.min(0);
        // In an order that never reads a row that was written already.
        if y > 0 {
            rows.rev().for_each(&mut row);
        } else {
            rows.for_each(&mut row);
        }
    }
}

/// The children of a `layout`, for measuring and placing them. Their order is that in the scene, without layers.
///
/// Children can hold other `layout`s, which run while one is measured. That is why the host has to pass itself on.
pub struct ArrangeCx<'a> {
    pub(crate) children: &'a mut dyn Arrange,
}

/// What [`ArrangeCx`] needs, whatever the types behind it are.
pub(crate) trait Arrange {
    fn len(&self) -> usize;
    fn natural_width(&self, child: usize) -> f32;
    fn measure(&mut self, host: &mut dyn Host, child: usize, width: Option<f32>) -> Size;
    fn place(
        &mut self,
        host: &mut dyn Host,
        child: usize,
        at: crate::Point,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Size;
}

impl ArrangeCx<'_> {
    /// How many children there are.
    pub fn len(&self) -> usize {
        self.children.len()
    }

    /// True without children.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Width of a child without wrapping. 0 for one that doesn't exist.
    pub fn natural_width(&self, child: usize) -> f32 {
        self.children.natural_width(child)
    }

    /// Size of a child at a width, or at its natural width, without placing it.
    pub fn measure(&mut self, host: &mut dyn Host, child: usize, width: Option<f32>) -> Size {
        self.children.measure(host, child, width)
    }

    /// Puts a child at a distance from the start and top of the content box, and returns its size. Without a width or
    /// height it takes its natural one. Children that are never placed are hidden.
    pub fn place(
        &mut self,
        host: &mut dyn Host,
        child: usize,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Size {
        self.children
            .place(host, child, crate::Point { x, y }, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_pixels() {
        let (w, h) = (7, 6);
        let pixels: Vec<u32> = (0..w * h).collect();
        let area = IRect::new(1, 1, 5, 4);
        for (x, y) in [
            (0, 1),
            (0, -2),
            (2, 0),
            (-1, 0),
            (3, 3),
            (-4, -3),
            (5, 0),
            (0, -4),
        ] {
            let mut moved = Pixmap::from_pixels(w, h, pixels.clone()).unwrap();
            Move { area, x, y }.apply(&mut moved);
            for py in 0..h as i32 {
                for px in 0..w as i32 {
                    let one = |x, y| IRect::new(x, y, 1, 1);
                    let from = (px - x, py - y);
                    let kept = area.contains(&one(px, py)) && area.contains(&one(from.0, from.1));
                    let (fx, fy) = if kept { from } else { (px, py) };
                    assert_eq!(moved.get(px, py), pixels[(fy * w as i32 + fx) as usize]);
                }
            }
        }
    }
}
