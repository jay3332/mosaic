//! Carrying: a view brings a value to a place. The rules are in chapter 13 of the specification.
//!
//! The view itself is lifted out of the tree: painted in front of everything, and out of layout, while the program still
//! has it where it was. The list where it would go gets a box of its size, the *room*, which only layout knows of.
//!
//! What is shown on the way never decides where something can go. That is found out in the resting layout: the view is in
//! its old place there, nothing makes room, and nothing moves. The places between items are the corners that they would
//! have without the view, so for these one more layout runs.

mod edges;
mod kept;

use std::rc::Rc;

use mosaic_abi::{Align, EventId, Extent, Interaction, NodeKind};
use mosaic_layout::{LayoutStyle, Limit, Rect};
use mosaic_paint::{Affine, IRect, Point as PxPoint};

use super::{distance, minus, plus};
use crate::geometry::{Geometry, Located, When};
use crate::look::origin_of;
use crate::node::{Flags, Lift, Order};
use crate::place::to_px;
use crate::{Carried, EventData, Host, Items, NodeId, Point, Scene, Takes, access, motion};

pub(super) use kept::Step;

#[derive(Default)]
pub(super) struct Carrying {
    /// The views that take something, by what [`Scene::set_drops`] was told last.
    takers: Vec<NodeId>,
    /// What is picked up as soon as the tree is up to date.
    wanted: Option<Wanted>,
    now: Option<Box<Carry>>,
    /// When something was last moved because the pointer is at its edge.
    edge: Option<f64>,
    /// What the picture in the old place covered when it was last painted.
    picture: IRect,
}

struct Wanted {
    from: NodeId,
    /// Where the pointer went down. Nothing is for the middle of the view.
    start: Option<Point>,
    /// Where the pointer has gone since then.
    pointer: Option<Point>,
    /// No button is held.
    is_kept: bool,
    /// A finger has rested on it.
    is_held: bool,
    /// Where it goes at once.
    step: Option<Step>,
}

/// A view that is carried, or on its way back.
struct Carry {
    /// The view with the value.
    from: NodeId,
    number: i32,
    /// What is lifted: the view, or the whole item of a list that it stands in.
    item: NodeId,
    home: Home,
    phase: Phase,
    /// It was let go. False if that was only the end of it.
    ends: Option<bool>,
    /// Where the pointer is.
    pointer: Point,
    /// How far the corner of the item is from there.
    grab: Point,
    /// No button is held: it stays picked up until the next press or key ends that.
    is_kept: bool,
    /// Where keys have moved it to. The pointer says it otherwise.
    chosen: Option<Over>,
    /// The chosen place is scrolled into sight.
    reveals: bool,
    /// What had the focus when it was picked up.
    focus: Option<NodeId>,
    /// Where it can go, as long as nothing changes.
    rest: Option<Rest>,
    /// Something was laid out or scrolled since `rest` was found.
    is_stale: bool,
    /// Where it would go now.
    over: Option<Over>,
    /// The styles for layout that views have without `carried` and `targeted`.
    styles: Vec<(NodeId, Rc<LayoutStyle>)>,
    /// One for each list in which it can go.
    rooms: Vec<(NodeId, u32)>,
}

/// What is in the old place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Home {
    /// Nothing. The other items of its list move together.
    Closed,
    /// Its room, empty.
    Empty,
    /// A picture of it, because it stays there: a song in a library.
    Picture,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    OnTheWay,
    /// The program runs its `drop`.
    Dropping,
    /// On its way to its box. False until the layout in which it has that is known.
    Landing(bool),
    /// The program has removed it, and nothing took its place.
    Fading,
}

/// The target, and the place in it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Over {
    target: NodeId,
    handler: usize,
    spot: Option<Spot>,
    /// It is there already.
    is_home: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Spot {
    list: NodeId,
    /// The child of the list that comes after it.
    next: Option<NodeId>,
    /// The view that carries the item after it.
    before: Option<NodeId>,
}

/// Where something can go, in the resting layout.
struct Rest {
    /// In the order they are painted in.
    targets: Vec<Target>,
    /// Those that are open, the one in front last. True for modal ones.
    layers: Vec<(NodeId, Area, bool)>,
}

struct Target {
    view: NodeId,
    /// The layer that it is in.
    layer: Option<NodeId>,
    area: Area,
    /// All of it, in the window.
    whole: Rect,
    fits: Vec<Fit>,
}

/// A handler for the type that is carried.
#[derive(Clone)]
struct Fit {
    handler: usize,
    is_asked: bool,
    places: Option<Places>,
}

/// The places in a list. The item that is carried isn't among the others.
#[derive(Clone)]
struct Places {
    items: Items,
    /// The start corners of the items without it, in the window, and that of one behind the last.
    corners: Vec<Point>,
    /// The place where it is.
    home: Option<usize>,
}

/// What can be seen of a view.
struct Area {
    found: Located,
    scale: f32,
}

impl Area {
    fn contains(&self, point: Point) -> bool {
        let at = PxPoint::new(point.x * self.scale, point.y * self.scale);
        let is_in = |r: IRect, p: PxPoint| {
            let r = to_px(r);
            r.left <= p.x && p.x < r.right && r.top <= p.y && p.y < r.bottom
        };
        let turns = [&self.found.m, &self.found.turn].into_iter().flatten();
        let mut inside = Some(at);
        for turn in turns {
            inside = inside.and_then(|at| Some(turn.invert()?.apply(at)));
        }
        is_in(self.found.clip, at) && inside.is_some_and(|at| is_in(self.found.edges, at))
    }
}

impl Scene {
    /// Says what a view carries: the number of the type of its value, or 0 for nothing.
    pub fn set_carry(&mut self, node: NodeId, number: i32) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        if self.nodes[ix].carried() != number {
            self.nodes[ix].own().carry.get_or_insert_default().number = number;
            access::changed(self, ix);
        }
    }

    /// Says what a view takes, in the order in which its handlers are asked. A view for which this wasn't called and that listens to
    /// `drop` takes files.
    pub fn set_drops(&mut self, node: NodeId, drops: Vec<Takes>) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        // Each view that takes something is there once.
        let takers = &mut self.input.carrying.takers;
        match (self.nodes[ix].takes().is_empty(), drops.is_empty()) {
            (true, false) => takers.push(node),
            (false, true) => takers.retain(|&other| other != node),
            _ => {}
        }
        self.nodes[ix].own().carry.get_or_insert_default().drops = drops.into();
        places_moved(self);
    }

    /// The number of the type of what a view carries, or 0.
    pub fn carries(&self, node: NodeId) -> i32 {
        let ix = self.nodes.find(node);
        ix.map_or(0, |ix| self.nodes[ix].carried())
    }

    /// The view that is carried now.
    pub fn carried(&self) -> Option<NodeId> {
        let carry = self.input.carrying.now.as_ref()?;
        (carry.phase == Phase::OnTheWay).then_some(carry.from)
    }

    // What presses and keys do.

    /// Picks up a view at the next moment when everything is known about the tree. `is_held` if a finger has rested on it for that.
    pub(super) fn want_carry(&mut self, from: NodeId, start: Point, is_held: bool) {
        self.input.carrying.wanted = Some(Wanted {
            from,
            start: Some(start),
            pointer: None,
            is_kept: false,
            is_held,
            step: None,
        });
    }

    pub(super) fn carry_to(&mut self, position: Point) {
        if let Some(carry) = &mut self.input.carrying.now {
            carry.pointer = position;
            carry.chosen = None;
        }
        if let Some(wanted) = &mut self.input.carrying.wanted {
            wanted.pointer = Some(position);
        }
    }

    /// Ends carrying: puts the view down where it is, or only back.
    pub(super) fn let_carried_go(&mut self, drops: bool) {
        self.input.carrying.wanted = None;
        if let Some(carry) = &mut self.input.carrying.now {
            carry.ends.get_or_insert(drops);
        }
    }

    pub(super) fn is_carrying(&self) -> bool {
        self.carried().is_some()
    }

    /// The view that a press on this one picks up, if it is one with `carry`, or a grip.
    pub(super) fn picked_by(&self, ix: u32, needs_grip: bool) -> Option<u32> {
        let carries = |at: &u32| self.nodes[*at].carried() != 0;
        let found = match self.is_grip(ix) {
            true => self.around(ix).find(carries),
            false => Some(ix).filter(|ix| !needs_grip && carries(ix)),
        };
        found.filter(|&found| !self.is_off(found))
    }

    /// Whether something in a view is a grip for it. One in a layer isn't always there.
    pub(super) fn has_grip(&self, ix: u32) -> bool {
        let mut work = self.nodes.children(ix).to_vec();
        while let Some(at) = work.pop() {
            let node = &self.nodes[at];
            if node.is_layer() || node.carried() != 0 {
                continue;
            }
            if self.is_grip(at) {
                return true;
            }
            work.extend_from_slice(self.nodes.children(at));
        }
        false
    }

    pub(super) fn is_grip(&self, ix: u32) -> bool {
        crate::look::yes(&self.value(ix, mosaic_abi::PropId::Grip))
    }

    // Steps.

    /// Does what is due about carrying. Called after input, and in a frame once everything is laid out.
    pub(super) fn update_carry(&mut self, host: &mut dyn Host) {
        if let Some(wanted) = self.input.carrying.wanted.take() {
            self.pick_up(&wanted, host);
        }
        if !self.is_carrying() {
            return;
        }
        if self.must_let_go() {
            return self.end_carry(false, host);
        }
        self.mark_again();
        self.follow();
        let ends = |scene: &Self| scene.input.carrying.now.as_ref().and_then(|c| c.ends);
        if ends(self) == Some(true) && !self.in_frame && !self.is_settled() {
            // The program may have changed something since the last frame.
            self.settle_early(None, host);
            if !self.is_carrying() {
                return;
            }
        }
        if ends(self) != Some(false) {
            let is_stale = (self.input.carrying.now.as_ref()).is_some_and(|carry| carry.is_stale);
            if is_stale && self.is_settled() {
                self.look_for_places(host);
            }
            let over = self.place_now(host);
            self.show_place(over);
            self.reveal_place();
        }
        // What is dropped waits until the frame that was made for it is over.
        let ended = ends(self).filter(|drops| !drops || !self.in_frame);
        if let Some(drops) = ended {
            self.end_carry(drops, host);
        }
    }

    /// Views that the program has put into another place in the tree have forgotten that they are carried or a target.
    pub(super) fn mark_again(&mut self) {
        let Some(carry) = &self.input.carrying.now else {
            return;
        };
        let target = carry.over.as_ref().map(|over| over.target);
        let marks = [
            (Some(carry.from), Interaction::Carried),
            (target, Interaction::Targeted),
        ];
        for (view, what) in marks {
            if let Some(ix) = view.and_then(|view| self.there(view)) {
                self.set_state(ix, what, true);
            }
        }
    }

    fn pick_up(&mut self, wanted: &Wanted, host: &mut dyn Host) {
        // One thing at a time: another finger, or a key while the mouse carries something, changes nothing.
        if self.is_carrying() {
            return;
        }
        if !self.in_frame && !self.is_settled() {
            self.settle_early(None, host);
        }
        self.end_landing();
        let Some(ix) = self.there(wanted.from) else {
            return;
        };
        let number = self.nodes[ix].carried();
        if number == 0 || self.is_off(ix) || self.nodes[ix].cache.is_hidden() {
            return;
        }
        let start = wanted.start.unwrap_or_else(|| self.middle_of(ix));
        self.input.carrying.now = Some(Box::new(Carry {
            from: wanted.from,
            number,
            item: wanted.from,
            home: Home::Picture,
            phase: Phase::OnTheWay,
            ends: None,
            pointer: wanted.pointer.unwrap_or(start),
            grab: Point::default(),
            is_kept: wanted.is_kept,
            chosen: None,
            reveals: false,
            focus: self.input.focus.first(),
            rest: None,
            is_stale: true,
            over: None,
            styles: Vec::new(),
            rooms: Vec::new(),
        }));
        self.find_item(host);
        self.look_for_places(host);
        self.lift(start);
        if wanted.is_kept {
            self.begin_kept(wanted.step, host);
        }
        if wanted.is_held {
            host.came_loose();
        }
        self.update_cursor();
    }

    /// Finds out what is lifted, and what is in its place then.
    fn find_item(&mut self, host: &mut dyn Host) {
        let Some(carry) = &self.input.carrying.now else {
            return;
        };
        let from = carry.from;
        let Some(ix) = self.there(from) else { return };
        let mut item = None;
        let mut is_in_target = false;
        for (target, fits) in self.targets_for(host) {
            is_in_target |= self.contains(target, ix);
            let items = fits.iter().filter_map(|fit| fit.places.as_ref());
            for (found, _) in items.flat_map(|places| &places.items.items) {
                let Some(found) = self.there(*found).filter(|at| self.contains(*at, ix)) else {
                    continue;
                };
                if item.is_none_or(|known| self.contains(known, found)) {
                    item = Some(found);
                }
            }
        }
        let item_id = item.map_or(from, |item| self.nodes.id(item));
        if let Some(carry) = &mut self.input.carrying.now {
            carry.item = item_id;
            carry.home = match (item, is_in_target) {
                (Some(_), _) => Home::Closed,
                (None, true) => Home::Empty,
                (None, false) => Home::Picture,
            };
        }
    }

    /// The views that take the type of what is carried, with their items. `corners` aren't known yet.
    fn targets_for(&mut self, host: &mut dyn Host) -> Vec<(u32, Vec<Fit>)> {
        let Some(carry) = &self.input.carrying.now else {
            return Vec::new();
        };
        let (number, item) = (carry.number, carry.item);
        let nodes = &self.nodes;
        (self.input.carrying.takers).retain(|&id| nodes.find_any(id).is_some());
        let mut found = Vec::new();
        for view in self.input.carrying.takers.clone() {
            let Some(ix) = self.there(view) else { continue };
            let lifted = self.nodes.find(item);
            if lifted.is_some_and(|item| self.contains(item, ix)) {
                continue;
            }
            let takes = self.nodes[ix].takes().to_vec();
            let mut fits = Vec::new();
            for (handler, takes) in takes.into_iter().enumerate() {
                if takes.what != number {
                    continue;
                }
                let mut places = None;
                if takes.before != 0 {
                    // Without a list there is no place in it.
                    let Some(items) = host.drop_items(self, view, handler) else {
                        continue;
                    };
                    places = Some(Places {
                        items,
                        corners: Vec::new(),
                        home: None,
                    });
                }
                fits.push(Fit {
                    handler,
                    is_asked: takes.is_asked,
                    places,
                });
            }
            if !fits.is_empty() {
                found.push((ix, fits));
            }
        }
        found
    }

    /// Finds out where it can go, in the resting layout.
    fn look_for_places(&mut self, host: &mut dyn Host) {
        let targets = self.targets_for(host);
        let Some(carry) = &self.input.carrying.now else {
            return;
        };
        let Some(item) = self.there(carry.item) else {
            return;
        };
        let lists = targets.iter().flat_map(|(_, fits)| fits);
        let lists = lists.filter_map(|fit| fit.places.as_ref());
        let lists: Vec<Items> = lists.map(|places| places.items.clone()).collect();
        for items in &lists {
            self.make_room(items.list, item);
        }
        let rest = self.at_rest_with(host, |scene, host| {
            scene.places_at_rest(targets, &lists, item, host)
        });
        if let Some(carry) = &mut self.input.carrying.now {
            carry.rest = Some(rest);
            carry.is_stale = false;
        }
    }

    /// Everything about the places, while the resting layout is there.
    fn places_at_rest(
        &mut self,
        targets: Vec<(u32, Vec<Fit>)>,
        lists: &[Items],
        item: u32,
        host: &mut dyn Host,
    ) -> Rest {
        let mut others: Vec<(u32, Vec<u32>)> = Vec::new();
        for items in lists {
            let Some(list) = self.nodes.find(items.list) else {
                continue;
            };
            let Some(room) = room_of(self, items.list) else {
                continue;
            };
            if others.iter().any(|(known, _)| *known == list) {
                continue;
            }
            let stays = |ix: &u32| *ix != item && !self.nodes[*ix].has(Flags::LEAVING);
            let children = self.nodes.children(list).iter().copied();
            let mut children: Vec<u32> = children.filter(stays).collect();
            let next = items.next.and_then(|id| self.nodes.find(id));
            let at = next.and_then(|next| children.iter().position(|&ix| ix == next));
            children.insert(at.unwrap_or(children.len()), room);
            others.push((list, children));
        }
        let geometry = self.geometry();
        let around: Vec<(u32, Affine)> = (others.iter())
            .map(|(list, _)| (*list, geometry.window_of(*list, When::Now)))
            .collect();
        let area = |ix: u32| {
            let found = geometry.locate(ix, When::Now, self.window.pixels())?;
            let scale = self.window.scale;
            Some(Area { found, scale })
        };
        let layers = self.layers_in_order().filter(|&ix| {
            let is_open = self.nodes[ix].layer().is_some_and(|layer| layer.open);
            is_open
                && !self.nodes[ix].has(Flags::LEAVING)
                && !self.is_out_of_reach(ix)
                && !self.contains(item, ix)
        });
        let layers = layers.filter_map(|ix| {
            let is_modal = self.nodes[ix].layer().is_some_and(|layer| layer.modal);
            Some((self.nodes.id(ix), area(ix)?, is_modal))
        });
        let layers = layers.collect();
        let mut found: Vec<(Vec<(i32, usize)>, Target)> = Vec::new();
        for (ix, fits) in targets {
            if let Some(area) = area(ix) {
                let target = Target {
                    view: self.nodes.id(ix),
                    layer: self.layer_of(ix).map(|layer| self.nodes.id(layer)),
                    area,
                    whole: geometry.window_rect(ix, When::Now),
                    fits,
                };
                found.push((self.order_of(ix), target));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut targets: Vec<Target> = found.into_iter().map(|(_, target)| target).collect();
        self.lay_out_with(others, host, |scene| {
            for target in &mut targets {
                let places = target.fits.iter_mut().filter_map(|fit| fit.places.as_mut());
                places.for_each(|places| scene.find_corners(places, item, &around));
            }
        });
        Rest { targets, layers }
    }

    /// Where a node is painted among the others of its layer: later ones are in front.
    fn order_of(&self, ix: u32) -> Vec<(i32, usize)> {
        let mut order = Vec::new();
        for at in self.chain(ix) {
            let Some(parent) = self.nodes.parent(at) else {
                break;
            };
            let place = self.nodes.children(parent).iter().position(|&ix| ix == at);
            order.push((self.nodes[at].look.z, place.unwrap_or(0)));
        }
        order.reverse();
        order
    }

    /// Notes the corners of the items in a layout in which the room stands behind the last of them.
    fn find_corners(&self, places: &mut Places, item: u32, around: &[(u32, Affine)]) {
        let items = &mut places.items;
        let is_item = |id: NodeId| self.nodes.find(id) == Some(item);
        places.home = items.items.iter().position(|(ix, _)| is_item(*ix));
        items.items.retain(|(ix, _)| !is_item(*ix));
        let Some(list) = self.nodes.find(items.list) else {
            return;
        };
        let around = around.iter().find(|(ix, _)| *ix == list);
        let around = around.map_or(Affine::IDENTITY, |(_, around)| *around);
        let rtl = self.nodes[list].is_rtl();
        let nodes = items.items.iter().map(|(id, _)| self.nodes.find(*id));
        let nodes: Vec<Option<u32>> = nodes.collect();
        // Items that don't exist take room too.
        let starts = self.starts_in_lazy(list, &nodes, item);
        let at = |n: usize, ix: u32| {
            let mut at = start_corner(&self.nodes[ix].rect(), rtl);
            if let Some(starts) = &starts {
                at.y = (*starts.get(n)?)?;
            }
            let at = around.apply(PxPoint::new(at.x, at.y));
            Some(Point::new(at.x, at.y))
        };
        // One that is gone is nowhere near.
        let nowhere = Point::new(f32::INFINITY, f32::INFINITY);
        let nodes = nodes.iter().copied().chain([room_of(self, items.list)]);
        let corners = nodes.enumerate();
        places.corners = corners
            .map(|(n, ix)| ix.and_then(|ix| at(n, ix)).unwrap_or(nowhere))
            .collect();
    }

    /// Makes the box that stands for an item in a list, unless there is one.
    fn make_room(&mut self, list: NodeId, item: u32) {
        let Some(ix) = self.nodes.find(list) else {
            return;
        };
        let kind = self.nodes[ix].kind;
        let has_room = matches!(
            kind,
            NodeKind::Column | NodeKind::Row | NodeKind::Flow | NodeKind::Grid
        );
        if !has_room || room_of(self, list).is_some() {
            return;
        }
        let style = self.style_of_room(ix, item);
        let room = self.nodes.add(NodeKind::Box, 0);
        self.nodes[room].parent = ix;
        self.nodes[room].layout = Rc::new(style);
        let Some(carry) = &mut self.input.carrying.now else {
            return;
        };
        carry.rooms.push((list, room));
        if carry.is_kept {
            // Its first and last item have to exist.
            self.ask_again(ix);
        }
    }

    /// As large as the item, and stretched if the list stretches.
    fn style_of_room(&self, list: u32, item: u32) -> LayoutStyle {
        let (around, node) = (&self.nodes[list], &self.nodes[item]);
        let own = node.base_layout();
        let size = node.rect().size();
        let align = own.align_self.or(around.layout.align);
        let stretches = align.is_none_or(|align| align == Align::Stretch);
        let (wide, high) = match around.kind {
            NodeKind::Column => (!stretches, true),
            NodeKind::Row => (own.fill.is_nan() || own.fill <= 0.0, !stretches),
            // Its columns are as wide as they are.
            NodeKind::Grid => (false, true),
            _ => (true, true),
        };
        let least =
            |is_set: bool, own: Limit, size: f32| if is_set { Limit::px(size) } else { own };
        LayoutStyle {
            width: own.width,
            height: match around.kind {
                NodeKind::Row => own.height,
                _ => Extent::Auto,
            },
            min_width: least(wide, own.min_width, size.width),
            max_width: own.max_width,
            min_height: least(high, own.min_height, size.height),
            fill: own.fill,
            column_span: own.column_span,
            row_span: own.row_span,
            align_self: own.align_self,
            ..LayoutStyle::default()
        }
    }

    // On the way.

    /// Takes the item out of the tree. It stays where it is on the screen.
    fn lift(&mut self, start: Point) {
        let Some(carry) = &self.input.carrying.now else {
            return;
        };
        let (from, item) = (carry.from, carry.item);
        let (Some(ix), Some(view)) = (self.there(item), self.there(from)) else {
            return;
        };
        let moved = self.geometry().pose(ix, When::Now).offset;
        let mut lift = self.lift_from(ix);
        // One that is on its way to its place is there from now on.
        motion::stop_shift(self, ix);
        let rest = self.geometry().pose(ix, When::Now).offset;
        lift.at = plus(lift.at, minus(moved, rest));
        let grab = minus(lift.at, start);
        let mut styles = vec![(item, self.nodes[ix].base_layout().clone())];
        if view != ix {
            styles.push((from, self.nodes[view].base_layout().clone()));
        }
        if let Some(carry) = &mut self.input.carrying.now {
            carry.grab = grab;
            carry.styles = styles;
        }
        self.damage_now(ix);
        self.nodes[ix].set_lift(Some(lift));
        self.lifted_changed(ix);
        self.set_state(view, Interaction::Carried, true);
        if let Some(parent) = self.nodes.parent(ix) {
            self.list_changed(parent);
        }
    }

    /// Where a node is on the screen, for lifting it there.
    fn lift_from(&self, ix: u32) -> Lift {
        let geometry = Geometry {
            still: ix,
            ..self.geometry()
        };
        let node = &self.nodes[ix];
        let rect = node.rect();
        let turn = geometry.own_turn(ix, When::Now);
        let own = geometry.window_of(ix, When::Now);
        let around = own.then_inner(&turn.invert().unwrap_or(Affine::IDENTITY));
        // The point around which it turns is the only one that its own turn doesn't move.
        let (x, y) = origin_of(node.look.origin, node.is_rtl());
        let middle = PxPoint::new(rect.width * x, rect.height * y);
        let at = around.apply(middle);
        let mut offset = geometry.pose(ix, When::Now).offset;
        if let Some(layer) = node.layer() {
            offset = minus(offset, layer.at);
        }
        Lift {
            at: super::finite(Point::new(
                at.x - middle.x - offset.x,
                at.y - middle.y - offset.y,
            )),
            scale: around.mean_scale(),
            rotate: around.b.atan2(around.a).to_degrees(),
            look: node.look.clone(),
        }
    }

    /// Something about the lifted node is painted in another way now.
    fn lifted_changed(&mut self, ix: u32) {
        self.mark_paint(ix, Flags::MOVED);
        // Something in it may have a layer attached.
        self.layers_stale |= !self.layers.is_empty();
        access::changed(self, ix);
    }

    fn move_lifted(&mut self, ix: u32, at: Point) {
        let Some(lift) = self.nodes[ix].lift().filter(|lift| lift.at != at) else {
            return;
        };
        let lift = Lift { at, ..lift.clone() };
        self.remember(ix);
        self.nodes[ix].set_lift(Some(lift));
        self.lifted_changed(ix);
    }

    /// Moves it to the pointer, or to the place that keys have chosen.
    fn follow(&mut self) {
        let Some(carry) = &self.input.carrying.now else {
            return;
        };
        let at = match carry.chosen {
            None => Some(plus(carry.pointer, carry.grab)),
            // Where that is isn't known before the next layout.
            Some(_) => self.place_shown().filter(|_| self.is_settled()),
        };
        if let Some((ix, at)) = self.nodes.find(carry.item).zip(at) {
            self.move_lifted(ix, at);
        }
    }

    /// Whether it can't be carried any longer.
    fn must_let_go(&self) -> bool {
        let Some(carry) = &self.input.carrying.now else {
            return false;
        };
        let (Some(ix), Some(_)) = (self.there(carry.from), self.there(carry.item)) else {
            return true;
        };
        let focus = self.input.focus.first();
        self.nodes[ix].carried() != carry.number
            || !self.is_reachable(ix, self.front_modal())
            || focus.is_some() && focus != carry.focus
    }

    /// The place where it would go now.
    fn place_now(&mut self, host: &mut dyn Host) -> Option<Over> {
        let carry = self.input.carrying.now.as_mut()?;
        let (from, pointer) = (carry.from, carry.pointer);
        // Nothing here changes it, but the program is asked on the way.
        let rest = carry.rest.take()?;
        let over = match carry.chosen.clone() {
            Some(chosen) => self.chosen_in(&rest, &chosen, host),
            None => self.place_in(&rest, from, pointer, host),
        };
        if let Some(carry) = &mut self.input.carrying.now {
            carry.rest.get_or_insert(rest);
        }
        over
    }

    fn place_in(
        &mut self,
        rest: &Rest,
        from: NodeId,
        pointer: Point,
        host: &mut dyn Host,
    ) -> Option<Over> {
        let mut layers = rest.layers.iter().rev();
        let front = layers.find(|(_, area, is_modal)| *is_modal || area.contains(pointer));
        let front = front.map(|(layer, ..)| *layer);
        let mut inner = None;
        for target in rest.targets.iter().rev() {
            let Some(ix) = self.there(target.view) else {
                continue;
            };
            let is_hit = match inner {
                // Around the first one that is hit.
                Some(inner) => self.contains(ix, inner),
                None => target.layer == front && target.area.contains(pointer),
            };
            if !is_hit || target.layer != front {
                continue;
            }
            inner = inner.or(Some(ix));
            if self.is_off(ix) {
                continue;
            }
            if let Some(fit) = self.fit_of(target, from, host) {
                let fit = &target.fits[fit];
                let near = |places: &Places| self.nearest_to_item(places);
                let place = fit.places.as_ref().map_or(0, near);
                return Some(self.over(target.view, fit, place));
            }
        }
        None
    }

    /// The first handler of a target that would take it now.
    fn fit_of(&mut self, target: &Target, from: NodeId, host: &mut dyn Host) -> Option<usize> {
        let mut fits = target.fits.iter();
        fits.position(|fit| {
            !fit.is_asked || host.may_drop(self, target.view, fit.handler, Some(from))
        })
    }

    /// The place whose corner is nearest to that of the lifted item.
    fn nearest_to_item(&self, places: &Places) -> usize {
        let rtl = (self.nodes.find(places.items.list)).is_some_and(|ix| self.nodes[ix].is_rtl());
        nearest(&places.corners, self.corner_of_item(rtl))
    }

    /// The start corner of the lifted item in the window.
    fn corner_of_item(&self, rtl: bool) -> Point {
        let carry = self.input.carrying.now.as_ref();
        let item = carry.and_then(|carry| self.nodes.find(carry.item));
        item.map_or(Point::default(), |ix| {
            let offset = self.geometry().pose(ix, When::Now).offset;
            plus(start_corner(&self.nodes[ix].rect(), rtl), offset)
        })
    }

    /// One of the places of a target, if it has any.
    fn over(&self, target: NodeId, fit: &Fit, place: usize) -> Over {
        let Some(places) = &fit.places else {
            let carry = self.input.carrying.now.as_ref();
            let item = carry.and_then(|carry| self.nodes.find(carry.item));
            let ix = self.nodes.find(target);
            let is_in = |(ix, item)| self.contains(ix, item);
            return Over {
                target,
                handler: fit.handler,
                spot: None,
                is_home: ix.zip(item).is_some_and(is_in),
            };
        };
        let next = places.items.items.get(place);
        Over {
            target,
            handler: fit.handler,
            spot: Some(Spot {
                list: places.items.list,
                next: next.map(|(item, _)| *item).or(places.items.next),
                before: next.map(|(_, view)| *view),
            }),
            is_home: places.home == Some(place),
        }
    }

    /// Makes room at a place, and none where it was before.
    fn show_place(&mut self, over: Option<Over>) {
        let Some(carry) = &mut self.input.carrying.now else {
            return;
        };
        if carry.over == over {
            return;
        }
        let (item, from) = (carry.item, carry.from);
        let old = std::mem::replace(&mut carry.over, over.clone());
        let target = |over: &Option<Over>| over.as_ref().map(|over| over.target);
        let (was, is) = (target(&old), target(&over));
        if was != is {
            if let Some(ix) = was.and_then(|id| self.nodes.find(id)) {
                self.set_state(ix, Interaction::Targeted, false);
            }
            if let Some(id) = is
                && let Some(ix) = self.nodes.find(id)
            {
                let style = self.nodes[ix].base_layout().clone();
                if let Some(carry) = &mut self.input.carrying.now {
                    let is_known = |id: NodeId| id == item || id == from;
                    carry.styles.retain(|(other, _)| is_known(*other));
                    if !is_known(id) {
                        carry.styles.push((id, style));
                    }
                }
                self.set_state(ix, Interaction::Targeted, true);
            }
        }
        let spot = |over: Option<Over>| over.and_then(|over| over.spot);
        let (was, is) = (spot(old), spot(over));
        if was == is {
            return;
        }
        let lists = [was, is].map(|spot| self.nodes.find(spot?.list));
        if let Some(ix) = lists[0] {
            self.list_changed(ix);
        }
        if let Some(ix) = lists[1].filter(|_| lists[0] != lists[1]) {
            self.list_changed(ix);
        }
        if let Some(ix) = lists[1].filter(|_| self.is_kept()) {
            // The next key needs the items beside the place.
            self.ask_again(ix);
        }
    }

    /// Lets the others in a list go to their new places.
    fn list_changed(&mut self, ix: u32) {
        let id = self.nodes.id(ix);
        self.note_reorder(ix, 0.0);
        self.motion.settling.push(id);
        self.nodes[ix].set(Flags::LIST_CHANGED);
        // At once: a room that is given back must not be in any list.
        self.update_staying(ix);
        self.nodes[ix].children.set_order(Order::Unknown, 0.0);
        self.fit_pads(ix);
        self.mark_layout(ix, false);
        self.mark_paint(ix, Flags::RECOUNT);
    }

    // The end.

    /// Puts it down where it is, or lets it go back.
    fn end_carry(&mut self, drops: bool, host: &mut dyn Host) {
        let Some(carry) = &mut self.input.carrying.now else {
            return;
        };
        carry.phase = Phase::Dropping;
        let (from, item) = (carry.from, carry.item);
        let over = carry.over.clone().filter(|over| drops && !over.is_home);
        let at = plus(carry.pointer, carry.grab);
        let lift = self.nodes.find(item).and_then(|ix| self.nodes[ix].lift());
        let at = lift.map_or(at, |lift| lift.at);
        let focus = self.focus_inside(item);
        let mut new = None;
        if let Some(over) = over.filter(|_| self.there(from).is_some()) {
            let list = over.spot.as_ref().map(|spot| spot.list);
            let data = EventData::Carried(Carried {
                from,
                before: over.spot.and_then(|spot| spot.before),
                handler: over.handler,
            });
            host.event(self, over.target, EventId::Drop, &data);
            self.deliver(host);
            new = host.dropped(self, over.target, over.handler);
            let is_lazy = |ix: u32| self.nodes[ix].lazy().is_some();
            let list = list.and_then(|list| self.nodes.find(list));
            if new.is_none() && list.is_some_and(is_lazy) && !self.in_frame {
                // Its item exists once the program was asked for those that can be seen.
                self.settle_early(None, host);
                new = host.dropped(self, over.target, over.handler);
            }
        }
        if let Some(carry) = &mut self.input.carrying.now {
            carry.phase = Phase::Landing(false);
        }
        self.show_place(None);
        if let Some(ix) = self.nodes.find_any(from) {
            self.set_state(ix, Interaction::Carried, false);
        }
        self.give_rooms_back();
        let new = new.filter(|new| *new != item && self.there(*new).is_some());
        match new {
            Some(new) => self.take_over(new, at, focus.as_ref()),
            None => self.go_home(item),
        }
    }

    /// The item goes to its place, or fades if the program has removed it.
    fn go_home(&mut self, item: NodeId) {
        if let Some(ix) = self.there(item) {
            if let Some(carry) = &mut self.input.carrying.now {
                carry.styles.clear();
            }
            if let Some(parent) = self.nodes.parent(ix) {
                self.list_changed(parent);
            }
            return;
        }
        let is_seen = self.nodes.find(item).is_none() && self.nodes.find_any(item).is_some();
        match &mut self.input.carrying.now {
            Some(carry) if is_seen => carry.phase = Phase::Fading,
            _ => self.end_landing(),
        }
        // Nothing moves to its place, after which the pointer would be looked for.
        self.update_hover(self.now);
    }

    /// Another view shows now what was carried. It goes on from where that was.
    fn take_over(&mut self, new: NodeId, at: Point, focus: Option<&(Vec<usize>, bool)>) {
        self.end_landing();
        let Some(ix) = self.there(new) else { return };
        let lift = Lift {
            at,
            scale: 1.0,
            rotate: 0.0,
            look: self.nodes[ix].look.clone(),
        };
        self.damage_now(ix);
        self.nodes[ix].set_lift(Some(lift));
        self.lifted_changed(ix);
        self.input.carrying.now = Some(Box::new(Carry {
            from: new,
            number: 0,
            item: new,
            home: Home::Empty,
            phase: Phase::Landing(false),
            ends: None,
            pointer: Point::default(),
            grab: Point::default(),
            is_kept: false,
            chosen: None,
            reveals: false,
            focus: None,
            rest: None,
            is_stale: false,
            over: None,
            styles: Vec::new(),
            rooms: Vec::new(),
        }));
        let Some((way, visible)) = focus else { return };
        let mut inner = ix;
        for &at in way {
            match self.nodes.children(inner).get(at) {
                Some(&child) => inner = child,
                None => return,
            }
        }
        if self.can_focus(inner) {
            self.give_focus(Some(inner), *visible);
        }
    }

    /// Which child of which child has the focus, if something in a view has it, and whether that is shown.
    fn focus_inside(&self, view: NodeId) -> Option<(Vec<usize>, bool)> {
        let top = self.there(view)?;
        let mut at = self.focused_ix().filter(|&ix| self.contains(top, ix))?;
        let mut way = Vec::new();
        while at != top {
            let parent = self.nodes.parent(at)?;
            way.push(
                self.nodes
                    .children(parent)
                    .iter()
                    .position(|&ix| ix == at)?,
            );
            at = parent;
        }
        way.reverse();
        Some((way, self.input.focus.visible))
    }

    /// Puts what is still on its way to its place there.
    fn end_landing(&mut self) {
        self.give_rooms_back();
        let Some(carry) = self.input.carrying.now.take() else {
            return;
        };
        let Some(ix) = self.nodes.find_any(carry.item) else {
            return;
        };
        if self.nodes[ix].has(Flags::LEAVING) {
            return self.remove_now(ix);
        }
        let is_missing = carry.home == Home::Closed && carry.phase != Phase::Landing(true);
        self.damage_now(ix);
        self.nodes[ix].set_lift(None);
        motion::stop_shift(self, ix);
        self.lifted_changed(ix);
        if let Some(parent) = self.nodes.parent(ix).filter(|_| is_missing) {
            self.list_changed(parent);
        }
    }

    /// Forgets the boxes that stood for it. No list may have one of them.
    fn give_rooms_back(&mut self) {
        let Some(carry) = &mut self.input.carrying.now else {
            return;
        };
        let is_kept = carry.is_kept;
        for (list, room) in std::mem::take(&mut carry.rooms) {
            self.nodes.free(room);
            if let Some(ix) = self.nodes.find(list).filter(|_| is_kept) {
                self.ask_again(ix);
            }
        }
    }

    /// The bits of `state` that carrying is responsible for. For tests.
    #[cfg(test)]
    pub(super) fn state_by_carrying(&self, id: NodeId) -> u16 {
        use crate::node::{LIFTED, bit};
        let Some(carry) = &self.input.carrying.now else {
            return 0;
        };
        let on = |holds: bool, bit: u16| if holds { bit } else { 0 };
        let is_target = (carry.over.as_ref()).is_some_and(|over| over.target == id);
        on(self.carried() == Some(id), bit(Interaction::Carried))
            | on(is_target, bit(Interaction::Targeted))
            | on(carry.item == id, LIFTED)
    }
}

/// The corner of a box at which lines start.
fn start_corner(rect: &Rect, rtl: bool) -> Point {
    Point::new(rect.x + if rtl { rect.width } else { 0.0 }, rect.y)
}

/// The corner that is nearest to a point, the first of those if there are several.
fn nearest(corners: &[Point], to: Point) -> usize {
    let mut best = (0, f32::INFINITY);
    for (at, corner) in corners.iter().enumerate() {
        let away = distance(*corner, to);
        if away < best.1 {
            best = (at, away);
        }
    }
    best.0
}

/// The box that stands in a list for what is carried.
fn room_of(scene: &Scene, list: NodeId) -> Option<u32> {
    let carry = scene.input.carrying.now.as_ref()?;
    let mut rooms = carry.rooms.iter();
    rooms.find(|(at, _)| *at == list).map(|(_, room)| *room)
}

// For the rest of the scene.

/// The node that is lifted out of the tree.
pub(crate) fn lifted(scene: &Scene) -> Option<u32> {
    let carry = scene.input.carrying.now.as_ref()?;
    let ix = scene.nodes.find_any(carry.item)?;
    let node = &scene.nodes[ix];
    (node.is_lifted() && node.has(Flags::ATTACHED)).then_some(ix)
}

/// The same, if a picture of it is in its old place.
pub(crate) fn pictured(scene: &Scene) -> Option<u32> {
    let carry = scene.input.carrying.now.as_ref()?;
    let is_there = carry.home == Home::Picture && carry.phase != Phase::Fading;
    // A layer isn't in what is around it, and leaves nothing there.
    lifted(scene).filter(|&ix| is_there && !scene.nodes[ix].is_layer())
}

/// Notes what that picture covers now, and gives what it covered before.
pub(crate) fn picture_covers(scene: &mut Scene, area: IRect) -> IRect {
    std::mem::replace(&mut scene.input.carrying.picture, area)
}

/// The child that its container is laid out without.
pub(crate) fn out_of_layout(scene: &Scene) -> Option<u32> {
    let carry = scene.input.carrying.now.as_ref()?;
    let is_up = matches!(carry.phase, Phase::OnTheWay | Phase::Dropping);
    lifted(scene).filter(|_| is_up && carry.home == Home::Closed)
}

/// The views because of which items of lazy containers have to exist: what is carried, and the item after its new place.
pub(super) fn held(scene: &Scene) -> impl Iterator<Item = NodeId> + use<> {
    let carry = scene.input.carrying.now.as_ref();
    let held = carry.map(|carry| {
        let spot = carry.over.as_ref().and_then(|over| over.spot.as_ref());
        [Some(carry.item), spot.and_then(|spot| spot.next)]
    });
    held.into_iter().flatten().flatten()
}

/// Whether keys go through the places in a container, so that its first and last item have to exist.
pub(crate) fn goes_by_keys(scene: &Scene, ix: u32) -> bool {
    let id = scene.nodes.id(ix);
    let carry = scene.input.carrying.now.as_ref();
    carry.is_some_and(|carry| carry.is_kept && carry.rooms.iter().any(|(list, _)| *list == id))
}

/// The box that stands in a node for what is carried, and the child that it comes before.
pub(crate) fn room_in(scene: &Scene, ix: u32) -> Option<(u32, Option<u32>)> {
    let carry = scene.input.carrying.now.as_ref()?;
    let spot = carry.over.as_ref()?.spot.as_ref()?;
    if scene.nodes.find(spot.list) != Some(ix) {
        return None;
    }
    let next = spot.next.and_then(|id| scene.nodes.find(id));
    Some((room_of(scene, spot.list)?, next))
}

/// The nodes in which something is missing or has room because of what is carried.
pub(crate) fn changed_lists(scene: &Scene) -> Vec<u32> {
    let Some(carry) = &scene.input.carrying.now else {
        return Vec::new();
    };
    let old = lifted(scene).and_then(|ix| scene.nodes.parent(ix));
    let spot = carry.over.as_ref().and_then(|over| over.spot.as_ref());
    let new = spot.and_then(|spot| scene.nodes.find(spot.list));
    let mut lists: Vec<u32> = old.into_iter().chain(new).collect();
    lists.dedup();
    lists
}

/// The styles for layout of views that are `carried` or `targeted`, without that.
pub(crate) fn styles_without(scene: &Scene) -> Vec<(u32, Rc<LayoutStyle>)> {
    let Some(carry) = &scene.input.carrying.now else {
        return Vec::new();
    };
    let styles = carry.styles.iter();
    let there = styles.filter_map(|(id, style)| Some((scene.nodes.find(*id)?, style.clone())));
    there.collect()
}

/// Something was laid out or scrolled.
pub(crate) fn places_moved(scene: &mut Scene) {
    if let Some(carry) = &mut scene.input.carrying.now {
        carry.is_stale = true;
    }
}

/// Whether the program removes what was just let go. It stays on the screen until it is known what takes its place.
pub(crate) fn is_being_dropped(scene: &Scene, ix: u32) -> bool {
    let carry = scene.input.carrying.now.as_ref();
    carry.is_some_and(|carry| {
        carry.phase == Phase::Dropping && scene.nodes.find(carry.item) == Some(ix)
    })
}

/// It has arrived, so it can be hit again. The pointer may have waited there.
fn landed(scene: &mut Scene) {
    scene.end_landing();
    scene.update_hover(scene.now);
}

/// Called in every frame when all boxes are known: moves what was let go on to its place.
pub(crate) fn land(scene: &mut Scene) {
    let Some(carry) = &scene.input.carrying.now else {
        return;
    };
    let item = carry.item;
    let began = match carry.phase {
        Phase::Landing(began) => began,
        Phase::Fading if scene.nodes.find_any(item).is_none() => {
            scene.input.carrying.now = None;
            return;
        }
        _ => return,
    };
    let place = scene.nodes.find(item).filter(|&ix| {
        let node = &scene.nodes[ix];
        node.is_lifted() && node.has(Flags::ATTACHED) && !node.cache.is_hidden()
    });
    let Some(ix) = place else {
        return landed(scene);
    };
    let home = scene.lift_from(ix);
    let mut is_moving = motion::is_on_its_way(scene, ix);
    if !began {
        let at = scene.nodes[ix].lift().map_or(home.at, |lift| lift.at);
        is_moving = motion::bring_back(scene, ix, minus(at, home.at));
        if let Some(carry) = &mut scene.input.carrying.now {
            carry.phase = Phase::Landing(true);
        }
    }
    if !is_moving {
        return landed(scene);
    }
    let was = scene.nodes[ix].lift().map(|lift| (lift.scale, lift.rotate));
    if was != Some((home.scale, home.rotate)) {
        scene.remember(ix);
        scene.nodes[ix].set_lift(Some(home));
        scene.lifted_changed(ix);
    } else {
        scene.move_lifted(ix, home.at);
    }
}
