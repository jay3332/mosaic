//! Finds out which pixels a frame has to paint again.
//!
//! Every node knows the box it was last painted in, and `Scene::old` how it looked if that changed since. What has to be
//! painted is what changed nodes covered then and what they cover now. Everything else on the screen is still right.
//!
//! What a node covers is its box and how far it and everything inside it paint beyond that, `Node::over`. That number may
//! be too large, never too small.

use mosaic_abi::NodeKind;
use mosaic_layout::Rect;
use mosaic_paint::{IRect, Point as PxPoint, Rect as PxRect};

use crate::geometry::{Geometry, Located, Pose, When, blur_reach, grown, reach};
use crate::look::Look;
use crate::node::{Content, Flags, NIL, Order};
use crate::place::union;
use crate::{Move, Scene};

/// How thick the ring around what has the keyboard focus is, and how far it is from the edge, in px.
pub(crate) const RING: (f32, f32) = (2.0, 2.0);

/// Containers with more children than this know how they are sorted.
const MANY: usize = 32;

/// Finding out what changed may visit this many nodes before painting everything is the better choice.
const MOST_STEPS: usize = 400_000;

/// Remembers the way to the last node, because the next one is often next to it.
struct Finder {
    when: When,
    window: IRect,
    parent: u32,
    inside: Option<Located>,
}

impl Finder {
    fn new(when: When, window: IRect) -> Self {
        Self {
            when,
            window,
            parent: NIL,
            inside: None,
        }
    }

    fn find(&mut self, scene: &Scene, ix: u32) -> Option<Located> {
        let geometry = scene.geometry();
        let parent = scene.nodes[ix].parent;
        if parent == NIL || scene.nodes[ix].is_apart() {
            return geometry.locate(ix, self.when, self.window);
        }
        if parent != self.parent {
            self.parent = parent;
            self.inside = geometry.locate(parent, self.when, self.window);
            if let Some(found) = &mut self.inside {
                geometry.cut(found, parent, self.when);
            }
        }
        if !geometry.is_shown(ix, self.when) {
            return None;
        }
        let mut found = self.inside?;
        geometry.enter(&mut found, ix, self.when);
        Some(found)
    }
}

impl Scene {
    /// Decides what this frame paints. Everything is laid out.
    pub(crate) fn present(&mut self) -> (Vec<Move>, Vec<IRect>) {
        let window = self.window.pixels();
        if self.repaint.is_empty() && self.damage.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let mut list = std::mem::take(&mut self.repaint);
        list.retain(|&ix| self.nodes[ix].has(Flags::PAINT_QUEUED.and(Flags::ATTACHED)));
        let lifted = crate::input::lifted(self);
        let moves = if self.damage.is_all() || lifted.is_some() {
            Vec::new()
        } else {
            self.move_scrolls(&list, window)
        };
        self.add_areas(&list, When::Shown, window);
        self.update_extents(&list);
        self.add_areas(&list, When::Now, window);
        self.add_picture(window);
        for &ix in &list {
            let node = &mut self.nodes[ix];
            node.is_painted();
            node.clear(
                Flags::PAINT_QUEUED
                    .and(Flags::REPAINT)
                    .and(Flags::MOVED)
                    .and(Flags::FRESH)
                    .and(Flags::OLD)
                    .and(Flags::RECOUNT)
                    .and(Flags::SCROLLED),
            );
        }
        self.old.clear();
        list.clear();
        self.repaint = list;
        self.include_backdrops(window);
        if self.damage.is_all() {
            return (Vec::new(), self.damage.take(window));
        }
        (moves, self.damage.take(window))
    }

    /// Adds what the changed nodes cover, before or after.
    fn add_areas(&mut self, list: &[u32], when: When, window: IRect) {
        let mut finder = Finder::new(when, window);
        let mut steps = 0;
        for &ix in list {
            if self.damage.is_all() || self.damage.rects().contains(&window) {
                return;
            }
            if !self.has_area(ix, when) || self.moves_with_parent(ix, &mut steps) {
                continue;
            }
            if steps > MOST_STEPS {
                return self.damage.all();
            }
            let node = &self.nodes[ix];
            if node.is_layer() && self.scrim_changed(ix, when) {
                return self.damage.all();
            }
            let Some(found) = finder.find(self, ix) else {
                continue;
            };
            let only_inside = found.turn.is_none()
                && node.has(Flags::SCROLLED)
                && !node.any(Flags::MOVED.and(Flags::REPAINT).and(Flags::FRESH))
                && node.shown == node.rect();
            let area = if only_inside {
                let inside = self.geometry().inside(node, found.edges);
                inside.grow(blur_reach(node.look.blur * self.window.scale))
            } else {
                grown(found.edges, node.over, self.window.scale)
            };
            self.damage.add(found.in_window(area));
        }
    }

    /// Adds the old place of a view that is carried, if a picture of it is there. What changes in the view changes there too.
    fn add_picture(&mut self, window: IRect) {
        let area = self.area_of_picture(window);
        // It may stand out of what has moved with it.
        let before = crate::input::picture_covers(self, area);
        self.damage.add(before);
        self.damage.add(area);
    }

    /// A caret or bar of a node looks different. In a picture of it that can be seen, also while the node itself is outside.
    pub(crate) fn damage_picture_of(&mut self, ix: u32) {
        if crate::input::pictured(self).is_some_and(|of| self.contains(of, ix)) {
            let area = self.area_of_picture(self.window.pixels());
            self.damage.add(area);
        }
    }

    /// Answers questions about what is painted in the tree, in which a picture stands for what is carried.
    fn in_tree(&self) -> Geometry<'_> {
        Geometry {
            still: crate::input::pictured(self).unwrap_or(NIL),
            ..self.geometry()
        }
    }

    fn area_of_picture(&self, window: IRect) -> IRect {
        let geometry = self.in_tree();
        let ix = geometry.still;
        if ix == NIL {
            return IRect::EMPTY;
        }
        let found = geometry.locate(ix, When::Now, window);
        found.map_or(IRect::EMPTY, |found| {
            let area = grown(found.edges, self.nodes[ix].over, self.window.scale);
            found.in_window(area)
        })
    }

    /// Whether what a node covers matters.
    fn has_area(&self, ix: u32, when: When) -> bool {
        let node = &self.nodes[ix];
        if node.has(Flags::FRESH) {
            return when == When::Now;
        }
        if node.any(Flags::MOVED.and(Flags::REPAINT).and(Flags::SCROLLED)) {
            return true;
        }
        let (before, after) = (node.shown, node.rect());
        if (before.x, before.y) != (after.x, after.y) {
            return true;
        }
        if node.was_placed() == node.cache.is_hidden() {
            return true;
        }
        before != after && (node.clips() || node.follows_size() || self.paints_itself(ix))
    }

    /// Whether a node is repainted because of something around it. Counts the nodes it looks at.
    fn moves_with_parent(&self, ix: u32, steps: &mut usize) -> bool {
        let mut at = ix;
        while !self.nodes[at].is_apart() {
            at = self.nodes[at].parent;
            if at == NIL {
                return false;
            }
            *steps += 1;
            let node = &self.nodes[at];
            if !node.has(Flags::PAINT_QUEUED) {
                continue;
            }
            let (before, after) = (node.shown, node.rect());
            if node.any(Flags::MOVED.and(Flags::FRESH))
                || node.was_placed() == node.cache.is_hidden()
                || (before.x, before.y) != (after.x, after.y)
                || (before != after && (node.clips() || node.follows_size()))
            {
                return true;
            }
        }
        false
    }

    /// Whether what a layer puts between itself and the window behind it changed.
    fn scrim_changed(&self, ix: u32, when: When) -> bool {
        let node = &self.nodes[ix];
        let geometry = self.geometry();
        if geometry.look(ix, when).scrim.is_clear() {
            return false;
        }
        if node.has(Flags::FRESH) {
            return geometry.is_shown(ix, when);
        }
        let opacity = |when| geometry.pose(ix, when).opacity;
        let look = |when| &geometry.look(ix, when).scrim;
        look(When::Now) != look(When::Shown)
            || opacity(When::Now) != opacity(When::Shown)
            || geometry.is_shown(ix, When::Now) != geometry.is_shown(ix, When::Shown)
    }

    /// Whether anything would be seen of a node if there were nothing inside it.
    fn paints_itself(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        let look = &node.look;
        !look.background.is_clear()
            || look.shadow.is_some()
            || look.backdrop_blur > 0.0
            || look.blur > 0.0
            || self.has_border(ix)
            || self.geometry().has_rings(node)
            || node.extra().is_some()
            || look.transforms()
            || !matches!(
                node.content,
                Content::None | Content::Scroll(_) | Content::Layer(_) | Content::Lazy(_)
            )
    }

    fn has_border(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        let b = &node.layout.border;
        node.look.has_border([b.top, b.end, b.bottom, b.start])
            || node.look.has_border(self.cells.lines(ix))
    }

    /// Finds out again how far nodes paint beyond their boxes.
    fn update_extents(&mut self, list: &[u32]) {
        let mut parents = std::mem::take(&mut self.work);
        let pictured = self.in_tree().still;
        for &ix in list {
            let node = &self.nodes[ix];
            let parent = node.parent;
            let moved = node.has(Flags::FRESH) || node.shown != node.rect();
            if moved && parent != NIL && (!node.is_apart() || ix == pictured) {
                let around = &mut self.nodes[parent];
                // Those in the list are counted anyway.
                if !around.any(Flags::RECOUNT.and(Flags::PAINT_QUEUED)) {
                    around.set(Flags::RECOUNT);
                    parents.push(parent);
                }
            }
        }
        // New nodes are listed before what is inside them, so in this order most are counted after their children.
        for &ix in list.iter().chain(&parents).rev() {
            self.count_extent(ix);
        }
        // For the others, make sure that it is enough.
        for &ix in list.iter().chain(&parents).rev() {
            self.grow_parents(ix);
        }
        for ix in parents.drain(..) {
            self.nodes[ix].clear(Flags::RECOUNT);
        }
        self.work = parents;
    }

    fn count_extent(&mut self, ix: u32) {
        let node = &self.nodes[ix];
        let rect = node.rect();
        let before = node.lift().map_or(0.0, |lift| widest_blur(&lift.look));
        let blur = widest_blur(&node.look).max(before);
        self.widest_blur = self.widest_blur.max(blur);
        let tree = self.in_tree();
        let node = &self.nodes[ix];
        let mut all = self.own_extent(ix, &node.look, &rect);
        if tree.still == ix {
            let picture = self.own_extent(ix, tree.look(ix, When::Now), &rect);
            all = union(&all, &picture);
        }
        let children = node.children.as_slice();
        let mut order = Sorting::default();
        let many = children.len() > MANY;
        if !matches!(node.kind, NodeKind::Text) && (many || !node.clips()) {
            for &child in children {
                if self.nodes[child].is_lifted() {
                    // Its box is the one that it had.
                    order.unknown();
                }
                if tree.is_apart(child) {
                    continue;
                }
                if !tree.is_shown(child, When::Now) {
                    order.unknown();
                    continue;
                }
                let area = self.extent_in_parent(child);
                if many {
                    order.next(&self.nodes[child].rect(), &area);
                }
                if !node.clips() {
                    all = union(&all, &area);
                }
            }
        }
        let over = self.reaches(ix, &rect, all);
        let order = if many && !node.has(Flags::HAS_Z) {
            order.done()
        } else {
            (Order::Unknown, 0.0)
        };
        let node = &mut self.nodes[ix];
        node.over = over;
        node.children.set_order(order.0, order.1);
    }

    /// How far a node paints beyond its box if it and what is in it cover this. A picture of it counts as much as itself.
    fn reaches(&self, ix: u32, rect: &Rect, all: PxRect) -> [u16; 4] {
        let rtl = self.nodes[ix].is_rtl();
        let of = |geometry: Geometry<'_>| {
            let look = geometry.look(ix, When::Now);
            let pose = geometry.pose(ix, When::Now);
            beyond(rect, &self.after_effects(look, rtl, &pose, rect, all))
        };
        let over = of(self.geometry());
        let tree = self.in_tree();
        if tree.still != ix {
            return over;
        }
        let picture = of(tree);
        [0, 1, 2, 3].map(|side| over[side].max(picture[side]))
    }

    /// How far smooth edges reach beyond shapes, in px: a pixel, which can be larger than a px.
    fn edge(&self) -> f32 {
        (1.0 / self.window.scale).max(1.0)
    }

    /// What a node paints itself, relative to its own corner, in px.
    fn own_extent(&self, ix: u32, look: &Look, rect: &Rect) -> PxRect {
        let node = &self.nodes[ix];
        let own = PxRect::new(0.0, 0.0, rect.width, rect.height);
        let edge = self.edge();
        let mut all = own;
        if let Some(layers) = &look.shadow {
            for s in layers.iter().filter(|s| !s.inset && s.color & 0xff != 0) {
                // Infinity would be no number after a turn.
                let by = (s.spread + s.blur.max(0.0) * 1.5 + 3.0 * edge).min(1e9);
                let area = own
                    .inset(-by, -by, -by, -by)
                    .translate(PxPoint::new(s.x, s.y));
                if !area.is_empty() {
                    all = union(&all, &area);
                }
            }
        }
        if self.geometry().has_rings(node) {
            let by = RING.0.max(edge) + RING.1 + edge;
            all = union(&all, &own.inset(-by, -by, -by, -by));
            // Letters can be beyond the box of their text. A place is up to a pixel from where it would be without rounding.
            let by = by + edge;
            for span in self.geometry().ringed_spans(node) {
                if let Some(letters) = self.own_rect(span) {
                    all = union(&all, &letters.inset(-by, -by, -by, -by));
                }
            }
        }
        if crate::space::ring(node, crate::place::Place::corner(self.grid), 1.0).is_some() {
            let by = RING.0.max(edge) + RING.1 + edge;
            all = union(&all, &own.inset(-by, -by, -by, -by));
        }
        // What is in half of a cell can be in one next to those of the box.
        let half = |cell: u8| match self.in_cells() {
            true => f32::from(cell) / 2.0 + 1.0,
            false => 0.0,
        };
        let (x, y) = (half(self.grid.x), half(self.grid.y));
        if self.in_cells() && self.nodes.is_bar(ix) {
            all = union(&all, &own.inset(-x, -y, -x, -y));
        }
        match &node.content {
            // What it paints is cut.
            Content::Text(_) | Content::Canvas(_) if node.clips() => {}
            Content::Canvas(drawing) => {
                let [top, _, _, left] = self.geometry().insets(node);
                let area = drawing.bounds.translate(PxPoint::new(left, top));
                let (x, y) = (x.max(edge), y.max(edge));
                all = union(&all, &area.inset(-x, -y, -x, -y));
            }
            Content::Text(text) => {
                let [top, right, _, left] = self.geometry().insets(node);
                let width = node.full_rect().width - left - right;
                text.block.settle(&mut self.fonts.borrow_mut(), width);
                if text.overflow != mosaic_abi::Overflow::Clip {
                    let [l, t, r, b] = text.block.extent();
                    let area = PxRect {
                        left: left + l,
                        top: top + t,
                        right: left + r,
                        bottom: top + b,
                    };
                    all = union(&all, &area);
                }
            }
            Content::Icon(icon) => {
                let by = icon.lines.max(0.0) + edge;
                all = union(&all, &own.inset(-by, -by, -by, -by));
            }
            _ => {}
        }
        all
    }

    /// What a node and everything in it paint after its blur, turn and size, relative to its own corner.
    fn after_effects(
        &self,
        look: &Look,
        rtl: bool,
        pose: &Pose,
        rect: &Rect,
        all: PxRect,
    ) -> PxRect {
        let mut all = all;
        if look.blur > 0.0 {
            // Some of it is the same in pixels whatever the scale is.
            let by = blur_reach(look.blur * self.window.scale) as f32 / self.window.scale;
            all = all.inset(-by, -by, -by, -by);
        }
        if pose.transforms() {
            let size = (rect.width, rect.height);
            let turn = pose.turn(look, rtl, PxPoint::default(), size);
            let edge = self.edge();
            // Boxes are a little larger or somewhere else on whole pixels, which gets larger too.
            let by = edge * 1.05;
            let all_pixels = all.inset(-by, -by, -by, -by);
            all = turn.bounds(&all_pixels).inset(-edge, -edge, -edge, -edge);
            let (wide, high) = pose.stretch;
            if wide != high {
                // A blur is as wide one way as the other, whatever it is stretched by.
                let more = (wide * high).abs().sqrt() - wide.abs().min(high.abs());
                let by = more * self.widest_blur;
                all = all.inset(-by, -by, -by, -by);
            }
        }
        all
    }

    /// What a node and everything in it paint, relative to the corner of its parent.
    fn extent_in_parent(&self, ix: u32) -> PxRect {
        let node = &self.nodes[ix];
        let rect = node.rect();
        let offset = self.in_tree().pose(ix, When::Now).offset;
        let [top, right, bottom, left] = node.over.map(reach);
        // However thin it is, it covers a whole pixel or cell.
        let covers = |v: f32, least: u8| match v > 0.0 {
            true => v.max(f32::from(least) / self.window.scale),
            false => v,
        };
        PxRect {
            left: rect.x + offset.x - left,
            top: rect.y + offset.y - top,
            right: rect.x + covers(rect.width, self.grid.x) + offset.x + right,
            bottom: rect.y + covers(rect.height, self.grid.y) + offset.y + bottom,
        }
    }

    /// Makes sure that nodes around a node know how far it reaches.
    fn grow_parents(&mut self, ix: u32) {
        let mut at = ix;
        loop {
            let node = &self.nodes[at];
            let parent = node.parent;
            let tree = self.in_tree();
            if parent == NIL || tree.is_apart(at) || !tree.is_shown(at, When::Now) {
                return;
            }
            let area = self.extent_in_parent(at);
            let around = &self.nodes[parent];
            let rect = around.rect();
            let (order, known) = around.children.order();
            if order != Order::Unknown {
                let further = beyond_sorted(order, &node.rect(), &area);
                if further > known {
                    self.nodes[parent].children.set_order(order, further);
                }
            }
            let around = &self.nodes[parent];
            if around.clips() {
                return;
            }
            let needs = self.reaches(parent, &rect, area);
            let mut over = around.over;
            for (has, needs) in over.iter_mut().zip(needs) {
                *has = needs.max(*has);
            }
            if over == around.over {
                return;
            }
            self.nodes[parent].over = over;
            at = parent;
        }
    }

    /// Blurs and effects look at all pixels under them, so they are painted as a whole or not at all.
    fn include_backdrops(&mut self, window: IRect) {
        if self.backdrops.is_empty() || self.damage.is_all() || self.damage.is_empty() {
            return;
        }
        let mut areas: Vec<IRect> = self
            .backdrops
            .iter()
            .filter(|&&ix| self.nodes[ix].has(Flags::ATTACHED.and(Flags::BACKDROP)))
            .filter_map(|&ix| {
                let node = &self.nodes[ix];
                let found = self.geometry().locate(ix, When::Now, window)?;
                if node.is_effect() {
                    // It isn't on whole pixels as a box is.
                    let area = grown(found.edges, node.over, self.window.scale);
                    return Some(found.in_window(area));
                }
                Some(found.box_in_window())
            })
            .collect();
        loop {
            let before = areas.len();
            areas.retain(|area| {
                let touched = self
                    .damage
                    .rects()
                    .iter()
                    .any(|r| crate::place::overlap(r, area));
                if touched {
                    self.damage.add(*area);
                }
                !touched
            });
            if areas.len() == before {
                return;
            }
        }
    }

    /// Handles scrolls that can move pixels instead of painting them again.
    fn move_scrolls(&mut self, list: &[u32], window: IRect) -> Vec<Move> {
        let mut moves: Vec<Move> = Vec::new();
        for &ix in list {
            if !self.nodes[ix].has(Flags::SCROLLED) {
                continue;
            }
            let mut again = Vec::new();
            let Some(m) = self.move_pixels(ix, window, &mut again) else {
                continue;
            };
            if moves
                .iter()
                .any(|other| crate::place::overlap(&other.area, &m.area))
            {
                continue;
            }
            // From here on, positions of what was painted are those after moving.
            let scale = self.window.scale;
            let scrolled = self.nodes[ix].scroll().map(|s| s.pixels(scale));
            if let (Some(old), Some(scrolled)) = (self.old.get_mut(&ix), scrolled) {
                old.scrolled = scrolled;
            }
            self.nodes[ix].clear(Flags::SCROLLED);
            // What was to be painted again moved too, and is still wrong there.
            for r in self.damage.rects() {
                again.push(shift_within(r, &m));
            }
            for area in again {
                self.damage.add(area);
            }
            moves.push(m);
        }
        moves
    }

    /// Whether everything in a scroll looks the same after moving, except for a few places that go to `again`.
    fn move_pixels(&self, ix: u32, window: IRect, again: &mut Vec<IRect>) -> Option<Move> {
        /// More than this many places are not worth it.
        const MOST: usize = 12;
        let changed = Flags::MOVED.and(Flags::REPAINT).and(Flags::FRESH);
        let node = &self.nodes[ix];
        if node.any(changed) || node.shown != node.rect() || self.moves_with_parent(ix, &mut 0) {
            return None;
        }
        let geometry = self.geometry();
        let found = geometry.locate(ix, When::Now, window)?;
        if found.m.is_some() || found.turn.is_some() || found.spread.is_some() {
            return None;
        }
        let inside = geometry.inside(node, found.edges);
        let area = inside.intersect(&found.clip);
        let (x, y) = self.nodes[ix].scroll()?.pixels(self.window.scale);
        let before = self.old.get(&ix)?.scrolled;
        let m = Move {
            area,
            x: before.0 - x,
            y: before.1 - y,
        };
        // Painting everything is as good when hardly anything stays.
        if m.x.unsigned_abs() as usize * 10 > area.width() * 9
            || m.y.unsigned_abs() as usize * 10 > area.height() * 9
        {
            return None;
        }
        let mut over = Vec::new();
        self.look_around(ix, &area, window, &mut over)?;
        crate::input::over_scroll(self, ix, &mut over);
        crate::edit::over_scrolls(self, &mut over);
        for place in &over {
            let place = place.intersect(&area);
            if !place.is_empty() {
                again.push(place);
                again.push(shift_within(&place, &m));
            }
        }
        if again.len() > 2 * MOST {
            return None;
        }
        // What came in at the edges.
        let IRect {
            left,
            top,
            right,
            bottom,
        } = area;
        if m.y != 0 {
            let edge = if m.y > 0 { top + m.y } else { bottom + m.y };
            again.push(if m.y > 0 {
                IRect {
                    bottom: edge,
                    ..area
                }
            } else {
                IRect { top: edge, ..area }
            });
        }
        if m.x != 0 {
            again.push(if m.x > 0 {
                IRect {
                    right: left + m.x,
                    ..area
                }
            } else {
                IRect {
                    left: right + m.x,
                    ..area
                }
            });
        }
        Some(m)
    }

    /// Checks that there is one color behind a scroll, and finds what is painted over it.
    fn look_around(
        &self,
        scroll: u32,
        area: &IRect,
        window: IRect,
        over: &mut Vec<IRect>,
    ) -> Option<()> {
        let geometry = self.geometry();
        for &ix in &self.backdrops {
            // What it sees depends on where the scroll cuts it.
            if self.nodes[ix].has(Flags::ATTACHED.and(Flags::BACKDROP)) && self.contains(scroll, ix)
            {
                return None;
            }
        }
        // Whether what is further behind can't be seen.
        let mut covered = false;
        let mut at = scroll;
        loop {
            let node = &self.nodes[at];
            let look = &node.look;
            let found = geometry.locate(at, When::Now, window)?;
            let pose = geometry.pose(at, When::Now);
            let rounded = look.radii.iter().any(|&r| r > 0.0);
            if pose.opacity != 1.0
                || look.blur > 0.0
                || look.blend != mosaic_abi::Blend::Normal
                || node.has(Flags::REPAINT)
            {
                return None;
            }
            if rounded && (node.clips() || !look.background.is_clear()) {
                over.extend(self.corners(at, found.edges));
            }
            // In a terminal, what shows the focus is painted over what is in the view, as a color for all of it too.
            if self.in_cells() && node.has_ring() {
                over.push(found.edges);
            }
            if !covered {
                let plain = match &look.background {
                    crate::Fill::Color(_) => true,
                    crate::Fill::Paint(_) => false,
                };
                let inset = look
                    .shadow
                    .iter()
                    .any(|layers| layers.iter().any(|s| s.inset));
                let paints = !look.background.is_clear() || inset || self.has_border(at);
                let inside = geometry.inside(node, found.edges);
                if !plain || inset || look.backdrop_blur > 0.0 || (paints && !inside.contains(area))
                {
                    return None;
                }
                covered = look.background.solid().is_some();
            }
            if node.is_layer() {
                if !covered {
                    return None;
                }
                break;
            }
            let parent = node.parent;
            if parent == NIL {
                break;
            }
            self.look_at_siblings(at, parent, area, window, covered, over)?;
            at = parent;
        }
        // Layers in front of the one it is in.
        let own = if self.nodes[at].is_layer() { at } else { NIL };
        let mut in_front = own == NIL;
        for ix in self.layers_in_order() {
            if ix == own {
                in_front = true;
                continue;
            }
            for when in [When::Now, When::Shown] {
                if !in_front || (self.nodes[ix].has(Flags::FRESH) && when == When::Shown) {
                    continue;
                }
                if let Some(found) = geometry.locate(ix, when, window) {
                    if !geometry.look(ix, when).scrim.is_clear() {
                        return None;
                    }
                    let node = &self.nodes[ix];
                    over.push(found.in_window(grown(found.edges, node.over, self.window.scale)));
                }
            }
        }
        Some(())
    }

    /// Finds siblings that are painted over a scroll, or fails if there are some behind it that can be seen.
    fn look_at_siblings(
        &self,
        ix: u32,
        parent: u32,
        area: &IRect,
        window: IRect,
        covered: bool,
        over: &mut Vec<IRect>,
    ) -> Option<()> {
        let siblings = self.nodes.children(parent);
        if siblings.len() == 1 {
            return Some(());
        }
        let geometry = self.geometry();
        let sorted = self.nodes[parent].has(Flags::HAS_Z);
        let mut after = false;
        let mut finders = [When::Now, When::Shown].map(|when| Finder::new(when, window));
        for &other in siblings {
            if other == ix {
                after = true;
                continue;
            }
            let node = &self.nodes[other];
            if node.is_layer() {
                continue;
            }
            for finder in &mut finders {
                if node.has(Flags::FRESH) && finder.when == When::Shown {
                    continue;
                }
                let Some(found) = finder.find(self, other) else {
                    continue;
                };
                // Extents of new nodes aren't known yet. They are painted anyway.
                let ink = found.in_window(grown(found.edges, node.over, geometry.scale));
                if !crate::place::overlap(&ink, area) {
                    continue;
                }
                if sorted || (!after && !covered) {
                    return None;
                }
                // The ring of one behind it is painted after it too.
                if after || geometry.has_rings(node) {
                    over.push(ink);
                }
            }
        }
        Some(())
    }

    /// The corners of a node that its radius cuts off.
    fn corners(&self, ix: u32, edges: IRect) -> [IRect; 4] {
        let shape = self
            .geometry()
            .shape(&self.nodes[ix].look, self.nodes[ix].is_rtl(), edges);
        let size = |n: usize| {
            let r = shape.radii[n];
            (r.x.ceil() as i32 + 1, r.y.ceil() as i32 + 1)
        };
        let ((l, t), (r, b)) = ((edges.left, edges.top), (edges.right, edges.bottom));
        [(l, t, 1, 1), (r, t, -1, 1), (r, b, -1, -1), (l, b, 1, -1)].map({
            let mut n = 0;
            move |(x, y, right, down)| {
                let (width, height) = size(n);
                n += 1;
                let (to_x, to_y) = (
                    x.saturating_add(width * right),
                    y.saturating_add(height * down),
                );
                IRect {
                    left: x.min(to_x),
                    top: y.min(to_y),
                    right: x.max(to_x),
                    bottom: y.max(to_y),
                }
            }
        })
    }
}

/// The part of a rectangle that a move takes along, where it goes.
fn shift_within(r: &IRect, m: &Move) -> IRect {
    crate::place::shifted(&r.intersect(&m.area), m.x, m.y).intersect(&m.area)
}

/// The widest blur that a look has, and a little more.
fn widest_blur(look: &Look) -> f32 {
    let shadows = look.shadow.iter().flat_map(|layers| layers.iter());
    shadows.fold(look.blur * 2.0, |most, s| most.max(s.blur)) * 2.0
}

/// How far an area relative to a box's corner goes beyond the box, in whole px.
fn beyond(rect: &Rect, area: &PxRect) -> [u16; 4] {
    [
        -area.top,
        area.right - rect.width,
        area.bottom - rect.height,
        -area.left,
    ]
    // Sums of positions are off by a little in different ways. Most nodes don't paint beyond their box.
    .map(|v| match v > 0.01 {
        true => (v - 0.01).ceil() as u16,
        false => 0,
    })
}

/// How far the area of a child goes beyond its box along the axis its parent is sorted by.
fn beyond_sorted(order: Order, rect: &Rect, area: &PxRect) -> f32 {
    let (before, after) = match order {
        Order::Right => (rect.x - area.left, area.right - rect.right()),
        _ => (rect.y - area.top, area.bottom - rect.bottom()),
    };
    before.max(after).max(0.0) + 1.0
}

/// Finds out whether boxes are sorted.
#[derive(Default)]
struct Sorting {
    last: Option<Rect>,
    down: Option<f32>,
    right: Option<f32>,
}

impl Sorting {
    fn next(&mut self, rect: &Rect, area: &PxRect) {
        let grow = |reach: Option<f32>, in_order: bool, order| {
            reach
                .filter(|_| in_order)
                .map(|r| r.max(beyond_sorted(order, rect, area)))
        };
        match self.last {
            None => {
                self.down = Some(beyond_sorted(Order::Down, rect, area));
                self.right = Some(beyond_sorted(Order::Right, rect, area));
            }
            Some(last) => {
                let down = last.y <= rect.y && last.bottom() <= rect.bottom();
                let right = last.x <= rect.x && last.right() <= rect.right();
                self.down = grow(self.down, down, Order::Down);
                self.right = grow(self.right, right, Order::Right);
            }
        }
        self.last = Some(*rect);
    }

    /// Something isn't where it would have to be.
    fn unknown(&mut self) {
        self.last = Some(Rect::default());
        self.down = None;
        self.right = None;
    }

    fn done(self) -> (Order, f32) {
        match (self.down, self.right) {
            (Some(reach), _) => (Order::Down, reach),
            (_, Some(reach)) => (Order::Right, reach),
            _ => (Order::Unknown, 0.0),
        }
    }
}
