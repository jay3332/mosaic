//! Scrolls: how far they are scrolled, and views that stick to their edges.

use mosaic_abi::{Axis, EventId, Sticky};
use mosaic_layout::{content_size, sticky_shift};

use crate::input::Bars;
use crate::node::{Content, Flags};
use crate::place::Grid;
use crate::tree::View;
use crate::wish::{ScrollStyle, Wish};
use crate::{EventData, NodeId, Point, Scene, Size, motion};

/// What a `Scroll` node has.
#[derive(Debug, Default)]
pub(crate) struct ScrollNode {
    /// How far it is scrolled in px. In a right-to-left window `x` is 0 or negative.
    pub offset: Point,
    /// How far it is pulled beyond its end. `motion` moves it back.
    pub pull: Point,
    /// Size of the part that is visible.
    pub viewport: Size,
    /// Size of everything inside.
    pub content: Size,
    /// Follows what is added at the end.
    pub sticks: bool,
    /// It showed the end when its content was last laid out, or it is new.
    pub at_end: bool,
    /// What the program last heard. Before that, it takes all of it for 0.
    pub told: Option<(Point, Size, Size)>,
    /// The position that the program has given last.
    pub given: Option<Wish>,
    /// The same, as long as it leads the scroll somewhere.
    pub wish: Option<Wish>,
    pub bars: Bars,
    /// What its position on the screen is rounded to.
    pub grid: Grid,
}

impl ScrollNode {
    /// How far what is inside is moved to the left and up, in device pixels.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        (
            self.grid.round_x((self.offset.x + self.pull.x) * scale),
            self.grid.round_y((self.offset.y + self.pull.y) * scale),
        )
    }

    /// Whether something is different from what the program knows.
    fn has_news(&self) -> bool {
        self.told.unwrap_or_default() != (self.offset, self.viewport, self.content)
    }

    /// The offset within what there is to see.
    pub fn clamped(&self, offset: Point, rtl: bool) -> Point {
        let x = (self.content.width - self.viewport.width).max(0.0);
        let y = (self.content.height - self.viewport.height).max(0.0);
        let finite = |v: f32| if v.is_nan() { 0.0 } else { v };
        Point {
            x: if rtl {
                finite(offset.x).clamp(-x, 0.0)
            } else {
                finite(offset.x).clamp(0.0, x)
            },
            y: finite(offset.y).clamp(0.0, y),
        }
    }

    /// The largest offset, the way the axis goes.
    pub fn end(&self, axis: Axis, rtl: bool) -> Point {
        let x = if rtl { f32::MIN } else { f32::MAX };
        self.clamped(
            match axis {
                Axis::Horizontal => Point::new(x, self.offset.y),
                Axis::Vertical | Axis::Both => Point::new(self.offset.x, f32::MAX),
            },
            rtl,
        )
    }
}

impl Scene {
    pub(crate) fn update_scroll_style(&mut self, ix: u32) {
        let ScrollStyle { sticks, wish } = self.scroll_style(ix);
        let grid = self.grid;
        let node = &mut self.nodes[ix];
        if let Some(scroll) = node.scroll_mut() {
            scroll.sticks = sticks;
        } else {
            node.content = Content::Scroll(Box::new(ScrollNode {
                sticks,
                grid,
                at_end: true,
                ..ScrollNode::default()
            }));
        }
        node.set(Flags::SCROLL_CHECK);
        self.wish(ix, wish);
    }

    /// Brings scrolls up to date after layout.
    pub(crate) fn update_scrolls(&mut self) {
        for at in 0..self.scrolls.len() {
            let ix = self.scrolls[at];
            if !self.nodes[ix].has(Flags::SCROLL_CHECK.and(Flags::ATTACHED)) {
                continue;
            }
            // It has no size until it is there again, and keeps its place.
            if self.is_left_out(ix) {
                continue;
            }
            self.nodes[ix].clear(Flags::SCROLL_CHECK);
            let (viewport, content) = self.scroll_sizes(ix);
            let (axis, rtl) = (self.nodes[ix].layout.axis, self.nodes[ix].is_rtl());
            let Some(scroll) = self.nodes[ix].scroll_mut() else {
                continue;
            };
            scroll.content = content;
            scroll.viewport = viewport;
            let follows = scroll.sticks && scroll.at_end;
            let to = if follows {
                scroll.end(axis, rtl)
            } else {
                scroll.clamped(scroll.offset, rtl)
            };
            self.set_offset(ix, to);
            if let Some(scroll) = self.nodes[ix].scroll_mut()
                && follows
            {
                scroll.at_end = true;
            }
        }
    }

    /// Whether a `layout` hides a node, or something around it, by not placing it.
    fn is_left_out(&self, ix: u32) -> bool {
        let mut at = Some(ix);
        while let Some(ix) = at {
            if self.nodes[ix].is_layer() {
                return false;
            }
            if self.nodes[ix].cache.is_hidden() {
                return true;
            }
            at = self.nodes.parent(ix);
        }
        false
    }

    /// The size of the part of a scroll that is visible and of everything inside, as layout has just made them.
    pub(crate) fn scroll_sizes(&self, ix: u32) -> (Size, Size) {
        let content = content_size(&self.finished_tree(), ix).into();
        let node = &self.nodes[ix];
        let (rect, b) = (node.rect(), node.layout.border);
        let viewport = Size {
            width: (rect.width - b.start.max(0.0) - b.end.max(0.0)).max(0.0),
            height: (rect.height - b.top.max(0.0) - b.bottom.max(0.0)).max(0.0),
        };
        (viewport, content)
    }

    /// Boxes for functions of the layout crate that only look at them.
    pub(crate) fn finished_tree(&self) -> View<'_> {
        View {
            nodes: &self.nodes,
            fonts: &self.fonts,
            pictures: &self.pictures,
            host: None,
            ran: None,
        }
    }

    /// Scrolls to an offset, or as close to it as possible. True if that changed anything.
    pub(crate) fn set_offset(&mut self, ix: u32, to: Point) -> bool {
        let (axis, rtl) = (self.nodes[ix].layout.axis, self.nodes[ix].is_rtl());
        let Some(scroll) = self.nodes[ix].scroll_mut() else {
            return false;
        };
        let to = scroll.clamped(to, rtl);
        let end = scroll.end(axis, rtl);
        let left = match axis {
            Axis::Horizontal => end.x - to.x,
            Axis::Vertical | Axis::Both => end.y - to.y,
        };
        let at_end = left.abs() <= 1.0;
        let (changed, pull) = (scroll.offset != to, scroll.pull);
        scroll.at_end = at_end;
        self.move_content(ix, to, pull);
        changed
    }

    /// Pulls a scroll beyond its end, or lets it go back.
    pub(crate) fn set_pull(&mut self, ix: u32, pull: Point) {
        if let Some(scroll) = self.nodes[ix].scroll() {
            let offset = scroll.offset;
            self.move_content(ix, offset, pull);
        }
    }

    fn move_content(&mut self, ix: u32, offset: Point, pull: Point) {
        let scale = self.window.scale;
        let Some(scroll) = self.nodes[ix].scroll_mut() else {
            return;
        };
        let before = (scroll.offset, scroll.pull);
        let pixels = scroll.pixels(scale);
        (scroll.offset, scroll.pull) = (offset, pull);
        if scroll.pixels(scale) == pixels {
            return;
        }
        // Only now, because what is remembered has to be painted again.
        (scroll.offset, scroll.pull) = before;
        self.remember(ix);
        if let Some(scroll) = self.nodes[ix].scroll_mut() {
            (scroll.offset, scroll.pull) = (offset, pull);
        }
        self.mark_paint(ix, Flags::SCROLLED);
        self.scroll_moved = true;
    }

    /// Scrolls a `Scroll` to an offset in px, or as close to it as possible.
    pub fn scroll_to(&mut self, node: NodeId, offset: Point) {
        if let Some(ix) = self.nodes.find(node) {
            self.drop_wish(ix);
            motion::hold(self, ix);
            self.set_pull(ix, Point::default());
            self.set_offset(ix, offset);
        }
    }

    /// How far a `Scroll` is scrolled, the size of its visible part, and of everything inside.
    pub fn scroll_state(&self, node: NodeId) -> Option<(Point, Size, Size)> {
        let scroll = self.nodes[self.nodes.find(node)?].scroll()?;
        Some((scroll.offset, scroll.viewport, scroll.content))
    }

    /// Raises `scroll` where something is different from what the program knows.
    pub(crate) fn tell_scrolls(&mut self) {
        for at in 0..self.scrolls.len() {
            let ix = self.scrolls[at];
            let node = &self.nodes[ix];
            if !node.listens(EventId::Scroll) || node.has(Flags::SCROLL_CHECK) {
                continue;
            }
            let Some(scroll) = self.nodes[ix].scroll_mut() else {
                continue;
            };
            if !scroll.has_news() {
                continue;
            }
            let now = (scroll.offset, scroll.viewport, scroll.content);
            scroll.told = Some(now);
            let data = EventData::Scroll {
                // The program counts from the start side.
                offset: Point::new(now.0.x.abs(), now.0.y),
                viewport: now.1,
                content: now.2,
            };
            self.raise(ix, EventId::Scroll, data);
        }
    }

    /// Whether a scroll has something to tell that has to wait for the next frame, because it has told something in this one.
    pub(crate) fn has_scroll_news(&self) -> bool {
        self.scrolls.iter().any(|&ix| {
            let node = &self.nodes[ix];
            node.listens(EventId::Scroll)
                && !node.has(Flags::SCROLL_CHECK)
                && node.scroll().is_some_and(ScrollNode::has_news)
        })
    }

    /// Moves views with `sticky` to where they are now.
    pub(crate) fn update_stickies(&mut self) {
        for at in 0..self.stickies.len() {
            let ix = self.stickies[at];
            let node = &self.nodes[ix];
            if !node.has(Flags::ATTACHED) {
                continue;
            }
            let shift = self.stuck_by(ix);
            if shift != self.nodes[ix].stuck() {
                self.remember(ix);
                self.nodes[ix].own().stuck = shift;
                self.mark_paint(ix, Flags::MOVED);
            }
        }
    }

    /// How far a view with `sticky` is moved, as its scroll is scrolled now.
    pub(crate) fn stuck_by(&self, ix: u32) -> Point {
        let along_y = matches!(self.nodes[ix].layout.sticky, Sticky::Top | Sticky::Bottom);
        let position = self
            .scroll_around(ix, along_y)
            .and_then(|scroll| self.nodes[scroll].scroll())
            .map(|s| {
                // What is painted counts, so that it doesn't tremble at the edge.
                let (x, y) = s.pixels(self.window.scale);
                let scale = self.window.scale;
                mosaic_layout::Point::new(x as f32 / scale, y as f32 / scale)
            })
            .unwrap_or_default();
        sticky_shift(&self.finished_tree(), ix, position, self.rtl).into()
    }

    /// The nearest scroll around a node that goes up and down, or sideways.
    pub(crate) fn scroll_around(&self, ix: u32, along_y: bool) -> Option<u32> {
        let mut at = ix;
        loop {
            if self.nodes[at].is_layer() {
                return None;
            }
            at = self.nodes.parent(at)?;
            let node = &self.nodes[at];
            let axis = node.layout.axis;
            if node.scroll().is_some()
                && (axis == Axis::Both || (axis == Axis::Vertical) == along_y)
            {
                return Some(at);
            }
        }
    }
}
