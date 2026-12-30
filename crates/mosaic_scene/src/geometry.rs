//! Where nodes are on the screen, now and when they were last painted.

use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_layout::Rect;
use mosaic_paint::{Affine, IRect, Point as PxPoint, RRect};
use mosaic_text::FontDb;

use crate::Point;
use crate::glyphs::QuickMap;
use crate::look::{Look, origin_of};
use crate::node::{Content, Extra, Flags, NIL, Node, Nodes, Order};
use crate::place::{Grid, Place, thickness, to_px};

/// What a node looked like when it was last painted, apart from its box, which is in the node.
#[derive(Clone, Debug)]
pub(crate) struct Old {
    pub look: Rc<Look>,
    pub clip: bool,
    pub extra: Option<Extra>,
    pub stuck: Point,
    /// How far it was scrolled, in device pixels.
    pub scrolled: (i32, i32),
    /// Where it was in the window and whether it was shown, if it is a layer or carried.
    pub layer: (Point, bool),
    /// Whether it was an icon that was painted the other way round.
    pub mirrored: bool,
}

/// Which of two pictures a question is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum When {
    /// The one that is about to be painted.
    Now,
    /// The last one that was.
    Shown,
}

/// A node's own movements, from its layout, style and transition together.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Pose {
    /// To the right and down, in px.
    pub offset: Point,
    pub scale: f32,
    pub rotate: f32,
    pub opacity: f32,
    /// Wider and higher than it is, from its top left corner, after everything else.
    pub stretch: (f32, f32),
}

impl Pose {
    /// Where it is, as it is.
    const STILL: Self = Self {
        offset: Point { x: 0.0, y: 0.0 },
        scale: 1.0,
        rotate: 0.0,
        opacity: 1.0,
        stretch: (1.0, 1.0),
    };

    pub fn transforms(&self) -> bool {
        self.scale != 1.0 || self.rotate != 0.0 || self.stretch != (1.0, 1.0)
    }

    /// Turns and scales a box around its origin, where the box starts at a corner.
    pub fn turn(&self, look: &Look, rtl: bool, corner: PxPoint, size: (f32, f32)) -> Affine {
        let (x, y) = origin_of(look.origin, rtl);
        let center = PxPoint::new(corner.x + size.0 * x, corner.y + size.1 * y);
        let m = Affine::rotate(self.rotate).then_inner(&Affine::scale(self.scale, self.scale));
        let m = m.around(center);
        if self.stretch == (1.0, 1.0) {
            return m;
        }
        let stretch = Affine::scale(self.stretch.0, self.stretch.1).around(corner);
        stretch.then_inner(&m)
    }
}

/// Answers questions about positions.
#[derive(Clone, Copy)]
pub(crate) struct Geometry<'a> {
    pub nodes: &'a Nodes,
    pub old: &'a QuickMap<u32, Old>,
    /// Device pixels per px.
    pub scale: f32,
    pub grid: Grid,
    /// Who knows where things in space are.
    pub spaces: Option<&'a crate::space::Spaces>,
    /// A lifted node that is taken as if it were in its old place, or [`NIL`].
    pub still: u32,
}

/// A node on the screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Located {
    /// Its top left corner.
    pub place: Place,
    /// Its box.
    pub edges: IRect,
    /// Where its children are placed from.
    pub inner: Place,
    /// What can be seen of it at most, in pixels of the window.
    pub clip: IRect,
    /// From the coordinates of `edges` to pixels of the window, if something around it is turned or scaled. Its own
    /// turn is not part of it.
    pub m: Option<Affine>,
    /// Its own turn.
    pub turn: Option<Affine>,
    /// How far something around it that is blurred spreads it, in pixels, and what can be seen of that.
    pub spread: Option<(i32, IRect)>,
}

impl Located {
    /// A rectangle in the coordinates of `edges`, in pixels of the window.
    pub fn in_window(&self, r: IRect) -> IRect {
        let r = match &self.m {
            Some(m) => m.bounds(&to_px(r)).outer().grow(1).intersect(&self.clip),
            None => r.intersect(&self.clip),
        };
        match &self.spread {
            Some((by, clip)) if !r.is_empty() => r.grow(*by).intersect(clip),
            _ => r,
        }
    }

    /// The smallest rectangle around its box after its own turn, in pixels of the window.
    pub fn box_in_window(&self) -> IRect {
        match &self.turn {
            Some(turn) => self.in_window(turn.bounds(&to_px(self.edges)).outer().grow(1)),
            None => self.in_window(self.edges),
        }
    }
}

impl<'a> Geometry<'a> {
    pub fn old(&self, ix: u32, when: When) -> Option<&'a Old> {
        if when == When::Shown && self.nodes[ix].has(Flags::OLD) {
            self.old.get(&ix)
        } else {
            None
        }
    }

    /// Whether a node isn't painted with what it is in.
    pub fn is_apart(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        node.is_layer() || node.is_lifted() && self.still != ix
    }

    pub fn look(&self, ix: u32, when: When) -> &'a Look {
        if self.still == ix
            && let Some(lift) = self.nodes[ix].lift()
        {
            return &lift.look;
        }
        match self.old(ix, when) {
            Some(old) => &old.look,
            None => &self.nodes[ix].look,
        }
    }

    fn extra(&self, ix: u32, when: When) -> Option<&'a Extra> {
        match self.old(ix, when) {
            Some(old) => old.extra.as_ref(),
            None => self.nodes[ix].extra(),
        }
    }

    pub fn rect(&self, ix: u32, when: When) -> Rect {
        let node = &self.nodes[ix];
        match when {
            When::Now => node.rect(),
            When::Shown => node.shown,
        }
    }

    pub fn pose(&self, ix: u32, when: When) -> Pose {
        let node = &self.nodes[ix];
        if node.is_boxless() {
            // Its place is one in space.
            return Pose::STILL;
        }
        let old = self.old(ix, when);
        let look = self.look(ix, when);
        let extra = node.own.as_ref().and_then(|_| self.extra(ix, when));
        let way = if node.is_rtl() { -1.0 } else { 1.0 };
        let mut pose = Pose {
            offset: Point {
                x: look.offset.x * way,
                y: look.offset.y,
            },
            scale: look.scale,
            rotate: look.rotate,
            opacity: look.opacity,
            stretch: (1.0, 1.0),
        };
        let mut shift = |by: Point| {
            pose.offset.x += by.x;
            pose.offset.y += by.y;
        };
        let by = extra.map_or(Point::default(), |extra| extra.offset_part);
        let part = Point {
            x: look.offset_part.x * way + by.x,
            y: look.offset_part.y + by.y,
        };
        if part != Point::default() {
            let rect = self.rect(ix, when);
            let of = |part: f32, size: f32| (part * size).clamp(-1e30, 1e30);
            shift(Point {
                x: of(part.x, rect.width),
                y: of(part.y, rect.height),
            });
        }
        if let Some(own) = &node.own {
            shift(old.map_or(own.stuck, |old| old.stuck));
            if let Some(extra) = extra {
                shift(extra.offset);
                pose.scale *= extra.scale;
                pose.rotate += extra.rotate;
                pose.stretch = extra.stretch;
                pose.opacity *= extra.opacity.clamp(0.0, 1.0);
            }
        }
        // An icon is turned first and mirrored then, so that one that points down when it is turned does so in both directions.
        if old.map_or_else(|| node.is_mirrored(), |old| old.mirrored) {
            pose.rotate = -pose.rotate;
        }
        if let Some(pin) = node.pin() {
            let before = old.map(|old| old.layer.0);
            let (at, fade) = crate::space::pose_of_pin(pin, when, before);
            pose.offset.x += at.x;
            pose.offset.y += at.y;
            pose.opacity *= fade;
        }
        if self.still != ix
            && node.is_lifted()
            && let Some(lift) = node.lift()
        {
            let (at, rect) = (old.map_or(lift.at, |old| old.layer.0), self.rect(ix, when));
            pose.offset.x += at.x - rect.x;
            pose.offset.y += at.y - rect.y;
            pose.scale *= lift.scale;
            pose.rotate += lift.rotate;
        } else if let Some(layer) = node.layer() {
            let at = old.map_or(layer.at, |old| old.layer.0);
            pose.offset.x += at.x;
            pose.offset.y += at.y;
        }
        if self.grid.is_cells() {
            // Cells are upright and have one size, so nothing in them is turned or scaled.
            if pose.scale == 0.0 {
                pose.opacity = 0.0;
            }
            (pose.scale, pose.rotate, pose.stretch) = (1.0, 0.0, (1.0, 1.0));
        }
        pose
    }

    /// Whether a node is there at all: not a layer that waits for the pointer, and placed by the `layout` it is in.
    pub fn is_shown(&self, ix: u32, when: When) -> bool {
        let node = &self.nodes[ix];
        if node.is_boxless() {
            return true;
        }
        match node.layer() {
            Some(layer) => self.old(ix, when).map_or(layer.open, |old| old.layer.1),
            None if when == When::Shown => node.was_placed(),
            None => !node.cache.is_hidden(),
        }
    }

    /// Whether a node and everything around it, up to its layer, is shown.
    pub fn is_there(&self, ix: u32, when: When) -> bool {
        let mut at = ix;
        loop {
            if !self.is_shown(at, when) {
                return false;
            }
            let node = &self.nodes[at];
            if self.is_apart(at) || node.parent == NIL {
                return true;
            }
            at = node.parent;
        }
    }

    /// The top left corner of a node and its box, from where its parent's children are placed.
    pub fn step(&self, from: Place, rect: Rect, offset: Point) -> (Place, IRect) {
        let s = self.scale;
        let (x, y) = ((rect.x + offset.x) * s, (rect.y + offset.y) * s);
        let (right, bottom) = (
            (rect.x + rect.width + offset.x) * s,
            (rect.y + rect.height + offset.y) * s,
        );
        (from.step(x, y), from.edges(x, y, right, bottom))
    }

    /// The turn of a node with these edges around its origin.
    pub fn turn(&self, look: &Look, rtl: bool, pose: &Pose, edges: IRect) -> Option<Affine> {
        if !pose.transforms() {
            return None;
        }
        let r = to_px(edges);
        let corner = PxPoint::new(r.left, r.top);
        Some(pose.turn(look, rtl, corner, (r.width(), r.height())))
    }

    /// Where the children of a node are placed from.
    pub fn inner(&self, ix: u32, place: Place, when: When) -> Place {
        match self.nodes[ix].scroll() {
            Some(scroll) => {
                let (x, y) = match self.old(ix, when) {
                    Some(old) => old.scrolled,
                    None => scroll.pixels(self.scale),
                };
                place.moved(-x, -y)
            }
            None => place,
        }
    }

    /// Finds a node on the screen. `None` when it isn't shown, or not in the tree.
    pub fn locate(&self, ix: u32, when: When, window: IRect) -> Option<Located> {
        let mut path = Path::default();
        let mut at = ix;
        loop {
            if !self.is_shown(at, when) {
                return None;
            }
            path.push(at);
            let node = &self.nodes[at];
            if self.is_apart(at) {
                break;
            }
            if node.parent == NIL {
                break;
            }
            at = node.parent;
        }
        let mut found = Located {
            place: Place::corner(self.grid),
            edges: window,
            inner: Place::corner(self.grid),
            clip: window,
            m: None,
            turn: None,
            spread: None,
        };
        while let Some(at) = path.pop() {
            self.enter(&mut found, at, when);
            if at != ix {
                self.cut(&mut found, at, when);
            }
        }
        Some(found)
    }

    /// Goes from a node to one of its children. `found` is about the parent and then about the child.
    pub fn enter(&self, found: &mut Located, child: u32, when: When) {
        if let Some(turn) = found.turn.take() {
            found.m = Some(match &found.m {
                Some(m) => m.then_inner(&turn),
                None => turn,
            });
        }
        let look = self.look(child, when);
        let pose = self.pose(child, when);
        let (place, edges) = self.step(found.inner, self.rect(child, when), pose.offset);
        found.place = place;
        found.edges = edges;
        found.inner = self.inner(child, place, when);
        found.turn = self.turn(look, self.nodes[child].is_rtl(), &pose, edges);
    }

    /// Limits `found.clip` to what can be seen inside the node it is about.
    pub fn cut(&self, found: &mut Located, ix: u32, when: When) {
        let node = &self.nodes[ix];
        let look = self.look(ix, when);
        let m = match (&found.m, &found.turn) {
            (Some(m), Some(turn)) => Some(m.then_inner(turn)),
            (Some(m), None) | (None, Some(m)) => Some(*m),
            (None, None) => None,
        };
        if look.blur > 0.0 {
            let scale = self.scale * m.map_or(1.0, |m| m.mean_scale());
            let by = blur_reach(look.blur * scale);
            // Of several, the outermost decides what is seen.
            let (before, clip) = found.spread.unwrap_or((0, found.clip));
            found.spread = Some((before.saturating_add(by), clip));
            found.clip = found.clip.grow(by);
        }
        let folded = self.extra(ix, when).is_some_and(|extra| extra.room < 1.0);
        let clip = self.old(ix, when).map_or(node.layout.clip, |old| old.clip);
        if clip || folded || node.kind == NodeKind::Scroll {
            let inside = self.inside(node, found.edges);
            let inside = match m {
                Some(m) => m.bounds(&to_px(inside)).outer(),
                None => inside,
            };
            found.clip = found.clip.intersect(&inside);
        }
    }

    /// Which children can be visible, if they are sorted.
    pub fn visible(&self, node: &Node, inner: Place, clip: &IRect) -> (u32, u32) {
        let list = node.children.as_slice();
        let (order, further) = node.children.order();
        let nodes = self.nodes;
        let s = self.scale;
        // One pixel or cell more, for rounding.
        let (origin, low, high, more) = match order {
            Order::Unknown => return (0, list.len() as u32),
            Order::Down => (
                inner.y as f32 + inner.rest_y,
                clip.top,
                clip.bottom,
                self.grid.y,
            ),
            Order::Right => (
                inner.x as f32 + inner.rest_x,
                clip.left,
                clip.right,
                self.grid.x,
            ),
        };
        let more = f32::from(more);
        let low = (low as f32 - more - origin) / s - further;
        let high = (high as f32 + more - origin) / s + further;
        let side = |ix: u32| {
            let r = nodes[ix].rect();
            match order {
                Order::Right => (r.x, r.right()),
                _ => (r.y, r.bottom()),
            }
        };
        let from = list.partition_point(|&ix| side(ix).1 < low);
        let to = list.partition_point(|&ix| side(ix).0 <= high);
        (from as u32, to.max(from) as u32)
    }

    /// Thickness of the borders in device pixels: top, right, bottom, left.
    pub fn borders(&self, node: &Node) -> [f32; 4] {
        let b = &node.layout.border;
        let (left, right) = if node.is_rtl() {
            (b.end, b.start)
        } else {
            (b.start, b.end)
        };
        [b.top, right, b.bottom, left].map(|v| thickness(v * self.scale))
    }

    /// The box without its borders.
    pub fn inside(&self, node: &Node, edges: IRect) -> IRect {
        let [top, right, bottom, left] = self.borders(node).map(|v| v as i32);
        IRect {
            left: edges.left.saturating_add(left).min(edges.right),
            top: edges.top.saturating_add(top).min(edges.bottom),
            right: edges.right.saturating_sub(right).max(edges.left),
            bottom: edges.bottom.saturating_sub(bottom).max(edges.top),
        }
    }

    /// The rings of spans that a text paints around their letters: a span has no box.
    pub fn ringed_spans(&self, node: &Node) -> impl Iterator<Item = u32> + '_ {
        let spans = match node.kind {
            NodeKind::Text => node.children.as_slice(),
            _ => &[],
        };
        let spans: Vec<u32> = (spans.iter().copied())
            .filter(|&ix| self.nodes[ix].kind == NodeKind::Span && self.nodes[ix].has_ring())
            .collect();
        spans.into_iter()
    }

    /// Whether a ring is painted around a node, or around letters in it.
    pub fn has_rings(&self, node: &Node) -> bool {
        node.has_ring() || self.ringed_spans(node).next().is_some()
    }

    /// Where the letters of a span are, one place for each line. `at` is where the content of the text begins.
    pub fn span_lines(&self, span: u32, at: Place, fonts: &mut FontDb) -> Vec<IRect> {
        let nodes = self.nodes;
        let Some(text) = nodes.parent(span).map(|ix| &nodes[ix]) else {
            return Vec::new();
        };
        let Content::Text(content) = &text.content else {
            return Vec::new();
        };
        let spans = text.children.for_layout().iter();
        let number = (spans.filter(|&&child| nodes[child].kind == NodeKind::Span))
            .position(|&child| child == span);
        let [_, right, _, left] = self.insets(text);
        content
            .block
            .settle(fonts, text.full_rect().width - left - right);
        let s = self.scale;
        let paragraph = content.block.paragraph.borrow();
        let lines = paragraph.lines().iter().enumerate();
        let parts = lines.filter_map(|(n, line)| {
            let runs = paragraph.runs(n).filter(|run| Some(run.span) == number);
            let bottom = (line.top() + line.height()) * s;
            let parts = runs.map(|run| {
                let (x, width) = run.ink;
                at.edges(x * s, line.top() * s, (x + width) * s, bottom)
            });
            parts.reduce(|all, part| all.union(&part))
        });
        parts.collect()
    }

    /// Space between the box and its content in px: top, right, bottom, left.
    pub fn insets(&self, node: &Node) -> [f32; 4] {
        let (b, p) = (&node.layout.border, &node.layout.pad);
        let start = b.start.max(0.0) + p.start.max(0.0);
        let end = b.end.max(0.0) + p.end.max(0.0);
        let (left, right) = match node.is_rtl() {
            true => (end, start),
            false => (start, end),
        };
        let top = b.top.max(0.0) + p.top.max(0.0);
        let bottom = b.bottom.max(0.0) + p.bottom.max(0.0);
        [top, right, bottom, left]
    }

    /// Where the content of a node starts, and its box without padding and border.
    pub fn content_box(&self, node: &Node, place: Place) -> (Place, IRect) {
        let s = self.scale;
        let [top, right, bottom, mut left] = self.insets(node);
        let rect = node.full_rect();
        // One that ends where it starts, because it is too thin for a number, has no pixels. Its content has none either.
        let size = |from: f32, size: f32| if from + size > from { size } else { 0.0 };
        let (width, height) = (
            (size(rect.x, rect.width) - left - right).max(0.0),
            (size(rect.y, rect.height) - top - bottom).max(0.0),
        );
        left += rect.x - node.rect().x;
        (
            place.step(left * s, top * s),
            place.edges(left * s, top * s, (left + width) * s, (top + height) * s),
        )
    }

    /// The box with its rounded corners.
    pub fn shape(&self, look: &Look, rtl: bool, edges: IRect) -> RRect {
        let [ts, te, be, bs] = look.radii.map(|r| r * self.scale);
        let radii = if rtl {
            [te, ts, bs, be]
        } else {
            [ts, te, be, bs]
        };
        RRect::new(to_px(edges), radii)
    }

    /// The turn of a node, relative to its top left corner, in px.
    pub fn own_turn(&self, ix: u32, when: When) -> Affine {
        let pose = self.pose(ix, when);
        if !pose.transforms() {
            return Affine::IDENTITY;
        }
        let rect = self.rect(ix, when);
        let size = (rect.width, rect.height);
        let rtl = self.nodes[ix].is_rtl();
        pose.turn(self.look(ix, when), rtl, PxPoint::default(), size)
    }

    /// From coordinates relative to a node's top left corner to those of the window, both in px.
    pub fn window_of(&self, ix: u32, when: When) -> Affine {
        let mut all = Affine::IDENTITY;
        let mut at = ix;
        loop {
            let pose = self.pose(at, when);
            let rect = self.rect(at, when);
            if pose.transforms() {
                all = self.own_turn(at, when).then_inner(&all);
            }
            let mut by = (rect.x + pose.offset.x, rect.y + pose.offset.y);
            let node = &self.nodes[at];
            let parent = node.parent;
            let last = self.is_apart(at) || parent == NIL;
            if !last && let Some(scroll) = self.nodes[parent].scroll() {
                let (x, y) = match self.old(parent, when) {
                    Some(old) => old.scrolled,
                    None => scroll.pixels(self.scale),
                };
                by.0 -= x as f32 / self.scale;
                by.1 -= y as f32 / self.scale;
            }
            all = Affine::translate(by.0, by.1).then_inner(&all);
            if last {
                return all;
            }
            at = parent;
        }
    }

    /// The box of a node in the window, in px. The smallest box around it if it is turned, and around what is seen of a thing in space.
    pub fn window_rect(&self, ix: u32, when: When) -> Rect {
        if self.nodes[ix].is_boxless() {
            return crate::space::box_of_thing(self, ix, when);
        }
        let rect = self.rect(ix, when);
        let m = self.window_of(ix, when);
        if m == Affine::translate(m.e, m.f) {
            return Rect::new(m.e, m.f, rect.width, rect.height);
        }
        // `Affine::bounds` forgets where empty boxes are.
        let corner = |x: f32, y: f32| m.apply(PxPoint::new(x, y));
        let (a, b) = (corner(0.0, 0.0), corner(rect.width, 0.0));
        let (c, d) = (corner(0.0, rect.height), corner(rect.width, rect.height));
        let least = |a: f32, b: f32, c: f32, d: f32| a.min(b).min(c.min(d));
        let most = |a: f32, b: f32, c: f32, d: f32| a.max(b).max(c.max(d));
        let (x, y) = (least(a.x, b.x, c.x, d.x), least(a.y, b.y, c.y, d.y));
        let (width, height) = (most(a.x, b.x, c.x, d.x) - x, most(a.y, b.y, c.y, d.y) - y);
        // Views that are scaled to the end of what numbers can hold are nowhere.
        match [x, y, width, height].iter().all(|v| v.is_finite()) {
            true => Rect::new(x, y, width, height),
            false => Rect::default(),
        }
    }
}

/// A list that only needs memory when it is long.
#[derive(Default)]
struct Path {
    first: [u32; 24],
    count: usize,
    more: Vec<u32>,
}

impl Path {
    fn push(&mut self, ix: u32) {
        match self.first.get_mut(self.count) {
            Some(slot) => {
                *slot = ix;
                self.count += 1;
            }
            None => self.more.push(ix),
        }
    }

    fn pop(&mut self) -> Option<u32> {
        if let Some(ix) = self.more.pop() {
            return Some(ix);
        }
        self.count = self.count.checked_sub(1)?;
        Some(self.first[self.count])
    }
}

/// How far a blur of a view reaches at most, in the units of its standard deviation.
pub(crate) fn blur_reach(sigma: f32) -> i32 {
    if sigma > 0.0 {
        (sigma * 4.0 + 8.0).min(1e6) as i32
    } else {
        0
    }
}

/// How far something reaches in px, for a side of [`crate::node::Node::over`].
pub(crate) fn reach(over: u16) -> f32 {
    if over == u16::MAX {
        1e9
    } else {
        f32::from(over)
    }
}

/// Edges grown by how far a node paints beyond them.
pub(crate) fn grown(edges: IRect, over: [u16; 4], scale: f32) -> IRect {
    let [top, right, bottom, left] = over.map(|v| (reach(v) * scale).ceil() as i32);
    IRect {
        left: edges.left.saturating_sub(left),
        top: edges.top.saturating_sub(top),
        right: edges.right.saturating_add(right),
        bottom: edges.bottom.saturating_add(bottom),
    }
}
