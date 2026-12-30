//! Presses: from the moment a button, finger or pen goes down until it is up again.
//!
//! What was hit at the start gets all events of a press, wherever the pointer is. Several things can want the same one:
//! a scroll, a drag, a gesture, selecting text, a click. One of them claims it, once, and everyone else hears that the
//! press is over for them. A press that nobody has claimed until the end can be a click.

use mosaic_abi::{EventId, Interaction};

use super::hit::Path;
use super::track::Track;
use super::{Moment, distance, minus, plus};
use crate::space::Taken;
use crate::{
    Button, Drag, DragPhase, EventData, Host, NodeId, Point, Pointer, PointerKind, Scene, edit,
};

/// How far a pointer may move for a click that follows another, and for a long press, in px.
pub(super) const NEAR: f32 = 10.0;

/// How long after a press another one still counts as following it, in ms.
const SOON: f64 = 500.0;

/// How long a long press takes, in ms.
const LONG: f64 = 500.0;

/// What has claimed a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Claim {
    /// The system, or a part of the scene that isn't a view. Nobody hears of this press again.
    Taken,
    /// A view that is dragged.
    Drag(NodeId),
    /// A gesture of a view. The program knows which one.
    Gesture(NodeId),
    /// A `Scroll` that moves with the finger.
    Scroll(NodeId),
    /// A view whose text is being selected.
    Text(NodeId),
    /// A view that is carried. It hears nothing of that.
    Carry,
}

impl Claim {
    pub fn view(self) -> Option<NodeId> {
        match self {
            Self::Taken | Self::Carry => None,
            Self::Drag(id) | Self::Gesture(id) | Self::Scroll(id) | Self::Text(id) => Some(id),
        }
    }
}

/// A view that hears of a press as a drag.
#[derive(Clone, Copy, Debug)]
struct Dragged {
    view: NodeId,
    /// Where it began, as the view sees it.
    start: Point,
    /// Where the pointer was at the last report, in the window.
    last: Point,
    /// For a thing in space.
    thing: Option<Taken>,
}

/// A press that isn't over.
#[derive(Debug)]
pub(super) struct Press {
    pub kind: PointerKind,
    pub id: i32,
    /// The one that went down first. Others of the same mouse don't start another press.
    pub button: Button,
    /// Those that are down, one bit each.
    buttons: u8,
    /// What was hit at the start.
    pub path: Path,
    /// How many views of the chain have heard of the press.
    reached: usize,
    pub start: Point,
    since: f64,
    pub now: Moment,
    pub track: Track,
    pub clicks: i32,
    /// It was too far from the start once for a long press.
    far: bool,
    /// Something would happen after a while without moving.
    waits: bool,
    /// That has happened, so there is no click.
    pub long: bool,
    /// It stopped something that moved, which is enough for a tap.
    pub stopped: bool,
    pub claim: Option<Claim>,
    drag: Option<Dragged>,
    /// A finger on the window while something is kept: as a tap it puts that down.
    puts_down: bool,
    /// Moving selects in this view.
    text: Option<NodeId>,
    /// The program has moved the focus itself.
    pub focused: bool,
    /// The layers that were there, the one in front first. The press can close them.
    pub layers: Vec<NodeId>,
    /// How far a finger has pulled a scroll beyond its end.
    pub beyond: Point,
}

/// The last press that began.
#[derive(Clone, Copy, Debug)]
pub(super) struct Last {
    kind: PointerKind,
    button: Button,
    time: f64,
    position: Point,
    clicks: i32,
    /// What was hit, for keys that scroll when nothing has the focus.
    pub view: Option<NodeId>,
}

impl Press {
    /// One that nobody knows of yet.
    pub fn new(kind: PointerKind, id: i32, button: Button, now: Moment, path: Path) -> Self {
        let mut track = Track::default();
        track.add(now.time, now.position);
        Self {
            kind,
            id,
            button,
            buttons: 1 << button as u8,
            path,
            reached: 0,
            start: now.position,
            since: now.time,
            now,
            track,
            clicks: 1,
            far: false,
            waits: false,
            long: false,
            stopped: false,
            claim: None,
            drag: None,
            puts_down: false,
            text: None,
            focused: false,
            layers: Vec::new(),
            beyond: Point::default(),
        }
    }

    pub fn is_claimed(&self) -> bool {
        self.claim.is_some()
    }

    /// The view that was hit.
    pub fn hit(&self) -> Option<NodeId> {
        self.path.all.first().copied()
    }

    /// Whether what was hit still hears of the press. A `Scroll` that has claimed it goes on without.
    pub fn needs_view(&self) -> bool {
        !matches!(self.claim, Some(Claim::Taken | Claim::Scroll(_)))
    }

    pub fn is_primary(&self) -> bool {
        self.button == Button::Primary
    }

    fn is_touch(&self) -> bool {
        self.kind == PointerKind::Touch
    }
}

impl Scene {
    fn press_of(&self, kind: PointerKind, id: i32) -> Option<usize> {
        let mut all = self.input.presses.iter();
        all.position(|press| press.kind == kind && press.id == id)
    }

    /// A press as a view sees it.
    fn seen_by(&self, press: &Press, ix: u32) -> Pointer {
        let pointer = (press.kind, press.id);
        self.pointer_for(ix, pointer, press.button, &press.now, press.clicks)
    }

    // What pointers do.

    pub(super) fn pointer_down(
        &mut self,
        kind: PointerKind,
        id: i32,
        button: Button,
        now: Moment,
        host: &mut dyn Host,
    ) {
        if let Some(at) = self.press_of(kind, id) {
            let press = &mut self.input.presses[at];
            if kind != PointerKind::Touch && press.buttons & 1 << button as u8 == 0 {
                press.buttons |= 1 << button as u8;
                return;
            }
            // Nobody has told that the last one is over.
            self.take_press(at, host);
        }
        self.input.by_press = true;
        if self.is_kept() {
            return self.press_for_kept(kind, id, button, now);
        }
        self.close_hints();
        if kind == PointerKind::Mouse {
            self.input.hover.at = Some(now.position);
        } else if kind == PointerKind::Pen {
            self.input.hover.at = None;
        }
        self.update_hover(now.time);
        self.deliver(host);

        let mut press = Press::new(kind, id, button, now, Path::default());
        press.clicks = self.count_clicks(&press);
        if button == Button::Primary && self.press_on_top(&mut press) {
            press.claim.get_or_insert(Claim::Taken);
            self.input.presses.push(press);
            return;
        }
        press.path = self.path_at(now.position);
        press.layers = self.shown_layers().collect();
        press.layers.reverse();
        if kind == PointerKind::Touch {
            press.stopped = self.hold_scrolls(&press.path);
        }
        press.waits = self.can_be_long(&press);
        self.input.last = Some(Last {
            kind,
            button,
            time: now.time,
            position: now.position,
            clicks: press.clicks,
            view: press.hit(),
        });
        self.input.presses.push(press);
        let at = self.input.presses.len() - 1;
        self.update_pressed();

        self.input.focus.asked = false;
        self.offer(at, EventId::PointerDown, host);
        if self.input.presses[at].is_primary() && !self.input.presses[at].is_claimed() {
            self.start_drag(at, host);
        }
        self.input.presses[at].focused = std::mem::take(&mut self.input.focus.asked);
        if kind != PointerKind::Touch {
            // With a finger, that waits until it is known that this isn't scrolling: the keyboard of a phone would come
            // and go.
            self.focus_pressed(at);
            self.press_text(at, None);
            self.deliver(host);
        }
        if button == Button::Secondary && !self.input.presses[at].is_claimed() {
            // First, so that a menu that opens now stays.
            self.close_layers_held(at);
            self.raise_first(at, EventId::ContextMenu);
            self.deliver(host);
        }
    }

    pub(super) fn pointer_moved(
        &mut self,
        kind: PointerKind,
        id: i32,
        now: Moment,
        host: &mut dyn Host,
    ) {
        if let Some(at) = self.press_of(kind, id) {
            return self.move_press(at, now, host);
        }
        if kind == PointerKind::Touch {
            return;
        }
        let before = self.input.hover.at.replace(now.position);
        if self.is_kept() {
            if before != Some(now.position) {
                self.carry_to(now.position);
            }
            return;
        }
        self.update_hover(now.time);
        self.deliver(host);
        // Nothing changes the list while the program runs.
        for n in 0..self.input.hover.chain.len() {
            let view = self.input.hover.chain[n];
            let Some(ix) = self.there(view) else { continue };
            if self.nodes[ix].listens(EventId::PointerMove)
                && !self.is_chain_off(&self.input.hover.chain)
            {
                let seen = self.pointer_for(ix, (kind, id), Button::Primary, &now, 1);
                host.event(self, view, EventId::PointerMove, &EventData::Pointer(seen));
            }
        }
    }

    pub(super) fn pointer_up(
        &mut self,
        kind: PointerKind,
        id: i32,
        button: Button,
        now: Moment,
        host: &mut dyn Host,
    ) {
        let Some(at) = self.press_of(kind, id) else {
            return;
        };
        let press = &mut self.input.presses[at];
        press.buttons &= !(1 << button as u8);
        if now.position != press.now.position {
            self.move_press(at, now, host);
        }
        let press = &mut self.input.presses[at];
        if press.buttons != 0 {
            return;
        }
        press.track.add(now.time, now.position);
        press.now = now;
        if press.claim == Some(Claim::Carry) {
            // One that a finger has only held goes back.
            let is_held = press.kind == PointerKind::Touch && !press.far;
            self.carry_to(now.position);
            self.let_carried_go(!is_held);
            if is_held && !self.raise_first(at, EventId::LongPress) {
                self.raise_first(at, EventId::ContextMenu);
            }
        }
        self.offer(at, EventId::PointerUp, host);

        // From here on nobody can claim it anymore.
        let press = self.input.presses.remove(at);
        self.update_pressed();
        self.end_drag(&press, DragPhase::Ended, host);
        self.deliver(host);
        self.let_go(&press, press.track.velocity(now.time), false);
        if !press.is_claimed() && !press.long && press.is_primary() {
            if !press.puts_down {
                self.tap(&press, host);
            } else if !press.stopped && self.is_kept() {
                self.carry_to(now.position);
                self.let_carried_go(true);
            }
        }
        if kind != PointerKind::Touch {
            self.input.hover.at = Some(now.position);
        }
        self.update_hover(now.time);
    }

    /// A press while something is kept puts it down, and is for nothing else. A finger may scroll first.
    fn press_for_kept(&mut self, kind: PointerKind, id: i32, button: Button, now: Moment) {
        let mut press = Press::new(kind, id, button, now, self.path_at(now.position));
        if kind == PointerKind::Touch {
            press.puts_down = true;
            press.stopped = self.hold_scrolls(&press.path);
        } else {
            press.claim = Some(Claim::Taken);
            self.carry_to(now.position);
            self.let_carried_go(true);
        }
        self.input.presses.push(press);
    }

    /// The system wants the pointer for itself, for example to switch to another window.
    pub(super) fn pointer_taken(&mut self, kind: PointerKind, id: i32, host: &mut dyn Host) {
        if let Some(at) = self.press_of(kind, id) {
            self.take_press(at, host);
        }
    }

    fn take_press(&mut self, at: usize, host: &mut dyn Host) {
        if self.input.presses[at].claim == Some(Claim::Carry) {
            self.let_carried_go(false);
        }
        self.claim_press(at, Claim::Taken);
        // Also from the one that had claimed it before.
        let press = self.input.presses.remove(at);
        if let Some(view) = press.claim.and_then(Claim::view)
            && press.path.chain()[..press.reached].contains(&view)
        {
            self.raise_cancel(&press, view);
        }
        self.deliver(host);
        self.end_drag(&press, DragPhase::Cancelled, host);
        self.update_pressed();
        self.let_go(&press, Point::default(), true);
        self.update_hover(press.now.time);
    }

    /// Ends the presses of which nobody may hear any longer, because a view in them is disabled or `inert` now. Who has heard
    /// the beginning is told, with the next events that are delivered.
    pub(super) fn end_lost_presses(&mut self) {
        let mut at = 0;
        while let Some(press) = self.input.presses.get(at) {
            // Where that was so at the beginning, nobody has heard anything. A finger that scrolls goes on.
            let is_shared = matches!(press.claim, None | Some(Claim::Drag(_) | Claim::Gesture(_)));
            if press.reached == 0 || !is_shared || !self.is_path_off(&press.path) {
                at += 1;
                continue;
            }
            let press = self.input.presses.remove(at);
            for &id in &press.path.chain()[..press.reached] {
                if press.claim.is_none_or(|claim| claim.view() == Some(id)) {
                    self.raise_cancel(&press, id);
                }
            }
            if let Some((ix, data)) = self.drag_data(&press, DragPhase::Cancelled) {
                self.raise(ix, EventId::Drag, data);
            }
            self.update_pressed();
            self.let_go(&press, Point::default(), true);
            self.update_hover(press.now.time);
        }
    }

    /// What isn't about events when a press is over.
    fn let_go(&mut self, press: &Press, velocity: Point, is_cancelled: bool) {
        if let Some(ix) = press.text.and_then(|id| self.nodes.find(id)) {
            edit::release(self, ix);
        }
        self.input.bars.let_go(press.kind, press.id);
        if !press.is_touch() {
            return;
        }
        for &id in &press.path.all {
            let claim = Some(Claim::Scroll(id));
            let moved = press.claim == claim;
            let Some(ix) = self.nodes.find(id) else {
                continue;
            };
            // Another finger may go on. What was only stopped goes back if it was pulled beyond its end.
            if (moved || press.stopped)
                && (self.nodes[ix].scroll().is_some() || self.is_text_input(ix))
                && !self.input.presses.iter().any(|other| other.claim == claim)
            {
                let velocity = if moved { velocity } else { Point::default() };
                let velocity = self.turned_back(ix, velocity);
                self.let_scroll_go(ix, minus(Point::default(), velocity), is_cancelled);
            }
        }
    }

    // Steps of a press.

    fn count_clicks(&self, press: &Press) -> i32 {
        let is_alone = self.input.presses.is_empty();
        match &self.input.last {
            Some(last)
                if is_alone
                    && (last.kind, last.button) == (press.kind, press.button)
                    && press.since - last.time <= SOON
                    && distance(last.position, press.start) <= NEAR =>
            {
                last.clicks.saturating_add(1)
            }
            _ => 1,
        }
    }

    /// What lies over all views gets a press first: handles of selected text, and scroll bars. True if one has it.
    fn press_on_top(&mut self, press: &mut Press) -> bool {
        if press.kind == PointerKind::Mouse {
            return self.press_bar(press);
        }
        if let Some(ix) = edit::grab(self, press.start) {
            let id = self.nodes.id(ix);
            press.text = Some(id);
            press.claim = Some(Claim::Text(id));
        }
        press.is_claimed()
    }

    /// Whether views of a path hear nothing because one of them is disabled or, since the press began, `inert`.
    pub(super) fn is_path_off(&self, path: &Path) -> bool {
        path.all.iter().any(|&id| {
            let ix = self.nodes.find(id);
            ix.is_some_and(|ix| self.is_disabled(ix) || self.is_inert(ix))
        })
    }

    /// The same for a chain, by where its views are now.
    pub(super) fn is_chain_off(&self, chain: &[NodeId]) -> bool {
        let innermost = chain.iter().find_map(|&id| self.there(id));
        innermost.is_some_and(|ix| self.is_off(ix))
    }

    /// Offers an event of a press to all views that may still hear of it, from the inside out.
    fn offer(&mut self, at: usize, event: EventId, host: &mut dyn Host) {
        for n in 0..self.input.presses[at].path.chain {
            if event == EventId::PointerDown {
                if self.is_path_off(&self.input.presses[at].path) {
                    // Whoever hasn't heard of the start hears nothing later either.
                    return;
                }
                self.input.presses[at].reached = n + 1;
            }
            let press = &self.input.presses[at];
            if n >= press.reached {
                return;
            }
            let id = press.path.all[n];
            let before = press.claim;
            if before.is_some_and(|claim| claim.view() != Some(id)) {
                continue;
            }
            let Some(ix) = self.there(id) else { continue };
            let mut event = event;
            if self.is_path_off(&press.path) {
                // One further in has just disabled it. For the others this is the end of the press all the same.
                if event != EventId::PointerUp {
                    continue;
                }
                event = EventId::PointerCancel;
            }
            if !self.nodes[ix].listens(event) {
                continue;
            }
            let data = EventData::Pointer(self.seen_by(press, ix));
            host.event(self, id, event, &data);
            if self.input.presses[at].claim != before {
                // Those further out don't hear of it.
                self.deliver(host);
                return;
            }
        }
    }

    /// The innermost view of a press that listens to an event, if the press can still be one for that.
    fn first(&self, press: &Press, event: EventId) -> Option<(usize, u32)> {
        if self.is_path_off(&press.path) {
            return None;
        }
        let chain = press.path.chain().iter().enumerate();
        chain
            .filter_map(|(n, &id)| Some((n, self.there(id)?)))
            .find(|&(_, ix)| self.nodes[ix].listens(event))
    }

    /// Raises an event for the innermost view that listens to it.
    fn raise_first(&mut self, at: usize, event: EventId) -> bool {
        let press = &self.input.presses[at];
        let Some((_, ix)) = self.first(press, event) else {
            return false;
        };
        let data = self.heard(ix, self.seen_by(press, ix), press.path.met);
        self.raise(ix, event, data);
        true
    }

    /// The press moves, and what has claimed it moves along.
    fn move_press(&mut self, at: usize, now: Moment, host: &mut dyn Host) {
        let press = &mut self.input.presses[at];
        let mut by = minus(now.position, press.now.position);
        press.now = now;
        press.track.add(now.time, now.position);
        press.far |= distance(press.start, now.position) > NEAR;
        if press.kind == PointerKind::Mouse {
            self.input.hover.at = Some(now.position);
            self.update_hover(now.time);
            self.deliver(host);
        }
        if self.drag_bar(at) {
            return;
        }
        self.offer(at, EventId::PointerMove, host);
        if !self.input.presses[at].is_claimed() {
            by = self.claim_by_moving(at);
            self.deliver(host);
        }
        match self.input.presses[at].claim {
            Some(Claim::Scroll(id)) => self.pan(at, id, by),
            Some(Claim::Text(id)) => {
                if let Some(ix) = self.there(id) {
                    edit::drag(self, ix, self.point_in(ix, now.position));
                }
            }
            Some(Claim::Carry) => self.carry_to(now.position),
            _ => self.tell_drag(at, DragPhase::Moved, host),
        }
    }

    /// Once the pointer is far enough from the start, the innermost view that can do something with it claims the press.
    /// The result is how far the pointer is beyond that distance.
    fn claim_by_moving(&mut self, at: usize) -> Point {
        let press = &self.input.presses[at];
        let least = match press.kind {
            PointerKind::Mouse => 3.0,
            _ => NEAR,
        };
        let by = minus(press.now.position, press.start);
        let far = by.x.hypot(by.y);
        if far <= least {
            return Point::default();
        }
        // The content goes the other way than the view on it.
        let along = match by.x.abs() > by.y.abs() {
            true => Point::new(-by.x, 0.0),
            false => Point::new(0.0, -by.y),
        };
        let start = press.start;
        let may_carry = press.is_primary()
            && !press.puts_down
            && !self.is_carrying()
            && !self.is_path_off(&press.path);
        let mut carried = None;
        let claim = press.path.chain().iter().find_map(|&id| {
            let ix = self.there(id)?;
            carried = self.picked_by(ix, press.is_touch()).filter(|_| may_carry);
            if carried.is_some() {
                return Some(Claim::Carry);
            }
            if press.drag.is_some_and(|drag| drag.view == id) {
                return Some(Claim::Drag(id));
            }
            if press.text == Some(id) {
                return Some(Claim::Text(id));
            }
            let scrolls = self.can_scroll(ix, along)
                || self.can_pull(ix, along)
                || edit::can_scroll(self, ix, along);
            (press.is_touch() && scrolls).then_some(Claim::Scroll(id))
        });
        if let Some(claim) = claim {
            if let Claim::Scroll(id) = claim
                && let Some(ix) = self.nodes.find(id)
            {
                self.input.presses[at].beyond = self.pulled_beyond(ix);
                self.look_elsewhere();
            }
            self.claim_press(at, claim);
            if let Some(ix) = carried {
                let now = self.input.presses[at].now.position;
                self.want_carry(self.nodes.id(ix), start, false);
                self.carry_to(now);
            }
        }
        let rest = 1.0 - least / far;
        Point::new(by.x * rest, by.y * rest)
    }

    // Claims.

    /// Gives a press to someone, unless it is claimed already. Everyone else that has heard of it is told with the next
    /// events that are delivered.
    fn claim_press(&mut self, at: usize, claim: Claim) {
        if self.input.presses[at].is_claimed() {
            return;
        }
        let mut press = self.input.presses.remove(at);
        press.claim = Some(claim);
        // A gesture isn't all of its view. The program leaves out the one that has claimed the press.
        let keeps = match claim {
            Claim::Gesture(_) => None,
            _ => claim.view(),
        };
        for &id in &press.path.chain()[..press.reached] {
            if keeps != Some(id) {
                self.raise_cancel(&press, id);
            }
        }
        if let Some(drag) = &press.drag
            && keeps != Some(drag.view)
        {
            if let Some((ix, data)) = self.drag_data(&press, DragPhase::Cancelled) {
                self.raise(ix, EventId::Drag, data);
            }
            press.drag = None;
        }
        self.input.presses.insert(at, press);
        self.update_pressed();
    }

    fn raise_cancel(&mut self, press: &Press, id: NodeId) {
        if let Some(ix) = self.there(id) {
            let data = EventData::Pointer(self.seen_by(press, ix));
            self.raise(ix, EventId::PointerCancel, data);
        }
    }

    /// `claim()` of a gesture: every press that began in this view, isn't over and isn't claimed now belongs to the
    /// gesture. The result says which ones these are.
    ///
    /// From then on only this view gets events of these presses, and the program passes them on to that gesture alone.
    /// Every view that has heard of the press gets [`EventId::PointerCancel`] after this turn, this one too: that is for
    /// its other gestures and its own handlers, and not for the gesture that has claimed the press.
    pub fn claim(&mut self, node: NodeId) -> Vec<(PointerKind, i32)> {
        let mut claimed = Vec::new();
        for at in 0..self.input.presses.len() {
            let press = &self.input.presses[at];
            if !press.is_claimed() && press.path.chain().contains(&node) {
                claimed.push((press.kind, press.id));
                self.claim_press(at, Claim::Gesture(node));
            }
        }
        claimed
    }

    /// How many presses are claimed.
    pub(super) fn claimed_presses(&self) -> usize {
        let presses = self.input.presses.iter();
        presses.filter(|press| press.is_claimed()).count()
    }

    // Drags.

    /// The innermost view that listens to `drag` takes part in this one, unless it is dragged already.
    fn start_drag(&mut self, at: usize, host: &mut dyn Host) {
        let press = &self.input.presses[at];
        let Some((_, ix)) = self.first(press, EventId::Drag) else {
            return;
        };
        let view = self.nodes.id(ix);
        let mut others = self.input.presses.iter().filter_map(|press| press.drag);
        if others.any(|drag| drag.view == view) {
            return;
        }
        let drag = Dragged {
            view,
            start: self.position_in(ix, press.start),
            last: press.now.position,
            thing: self.take_thing(ix, press.path.met),
        };
        self.input.presses[at].drag = Some(drag);
        self.tell_drag(at, DragPhase::Started, host);
        self.deliver(host);
    }

    /// What the dragged view hears, if it is still there and may.
    fn drag_data(&self, press: &Press, phase: DragPhase) -> Option<(u32, EventData)> {
        let drag = press.drag.as_ref()?;
        let ix = self.there(drag.view)?;
        if phase != DragPhase::Cancelled && self.is_path_off(&press.path) {
            return None;
        }
        let at = press.now.position;
        let speed = match phase {
            DragPhase::Started => Point::default(),
            _ => press.track.velocity(press.now.time),
        };
        let data = Drag {
            phase,
            start: drag.start,
            position: self.position_in(ix, at),
            offset: self.movement_around(ix, press.start, at),
            delta: self.movement_around(ix, drag.last, at),
            velocity: self.movement_around(ix, Point::default(), speed),
            size: self.size_of(ix),
            claimed: press.claim == Some(Claim::Drag(drag.view)),
        };
        if let Some(taken) = &drag.thing {
            let moved = minus(at, press.start);
            let seen = self.seen_by(press, ix);
            let data = self.dragged_thing(ix, taken, data, (at, moved), seen)?;
            return Some((ix, data));
        }
        Some((ix, EventData::Drag(data)))
    }

    fn tell_drag(&mut self, at: usize, phase: DragPhase, host: &mut dyn Host) {
        let press = &self.input.presses[at];
        let Some((ix, data)) = self.drag_data(press, phase) else {
            return;
        };
        let id = self.nodes.id(ix);
        let press = &mut self.input.presses[at];
        if let Some(drag) = &mut press.drag {
            drag.last = press.now.position;
        }
        host.event(self, id, EventId::Drag, &data);
    }

    fn end_drag(&mut self, press: &Press, mut phase: DragPhase, host: &mut dyn Host) {
        if self.is_path_off(&press.path) {
            phase = DragPhase::Cancelled;
        }
        if let Some((ix, data)) = self.drag_data(press, phase) {
            let id = self.nodes.id(ix);
            host.event(self, id, EventId::Drag, &data);
        }
    }

    /// Whether a press that isn't over began in a view.
    pub(crate) fn is_held(&self, ix: u32) -> bool {
        let id = self.nodes.id(ix);
        let mut presses = self.input.presses.iter();
        presses.any(|press| press.path.is_in(id))
    }

    // `pressed`.

    /// Sets `pressed` for those views that are, after presses have begun, ended or been claimed, and after views moved.
    pub(super) fn update_pressed(&mut self) {
        if self.input.presses.is_empty() && self.input.pressed.is_empty() {
            return;
        }
        let mut now: Vec<NodeId> = Vec::new();
        for press in &self.input.presses {
            if !press.is_primary() || press.puts_down || self.is_path_off(&press.path) {
                continue;
            }
            for &id in press.path.chain() {
                let has = press.claim.is_none_or(|claim| claim.view() == Some(id));
                if has && !now.contains(&id) {
                    now.push(id);
                }
            }
        }
        for id in std::mem::take(&mut self.input.pressed) {
            if !now.contains(&id)
                && let Some(ix) = self.nodes.find(id)
            {
                self.set_state(ix, Interaction::Pressed, false);
            }
        }
        for &id in &now {
            if let Some(ix) = self.there(id) {
                self.set_state(ix, Interaction::Pressed, true);
            }
        }
        self.input.pressed = now;
        if self.input.presses.is_empty() {
            self.in_space(crate::space::Step::LetGo);
        }
    }

    // Long presses.

    /// Whether something would happen if nothing moved for a while.
    fn can_be_long(&self, press: &Press) -> bool {
        press.is_primary()
            && press.path.chain().iter().any(|&id| {
                self.there(id).is_some_and(|ix| {
                    let node = &self.nodes[ix];
                    node.listens(EventId::LongPress)
                        || press.is_touch()
                            && (node.carried() != 0
                                || node.listens(EventId::ContextMenu)
                                || edit::is_text(self, ix))
                })
            })
    }

    /// Does what long presses do for all that are long enough by now. Raises events, which have to be delivered.
    pub(super) fn hold_presses(&mut self, now: f64) {
        for at in 0..self.input.presses.len() {
            let press = &self.input.presses[at];
            if !press.waits || press.far || press.is_claimed() || now < press.since + LONG {
                continue;
            }
            self.input.presses[at].waits = false;
            if self.hold_carried(at) {
                continue;
            }
            let press = &self.input.presses[at];
            let handler = self.first(press, EventId::LongPress).or_else(|| {
                let menu = press.is_touch().then_some(EventId::ContextMenu)?;
                self.first(press, menu)
            });
            if press.is_touch() {
                self.focus_pressed(at);
                // Selects a word, unless something further inside is held.
                self.press_text(at, Some(handler.map_or(usize::MAX, |(n, _)| n)));
            }
            if handler.is_some() {
                self.close_layers_held(at);
            }
            let handled = self.raise_first(at, EventId::LongPress)
                || self.input.presses[at].is_touch() && self.raise_first(at, EventId::ContextMenu);
            self.input.presses[at].long |= handled;
        }
    }

    /// A finger that rests on a view with `carry` picks it up.
    fn hold_carried(&mut self, at: usize) -> bool {
        let press = &self.input.presses[at];
        if !press.is_touch() || self.is_carrying() || self.is_path_off(&press.path) {
            return false;
        }
        let mut chain = press.path.chain().iter().filter_map(|&id| self.there(id));
        let Some(ix) = chain.find_map(|ix| self.picked_by(ix, false)) else {
            return false;
        };
        let start = press.start;
        self.claim_press(at, Claim::Carry);
        self.want_carry(self.nodes.id(ix), start, true);
        true
    }

    /// Closes layers for a press that hasn't ended.
    fn close_layers_held(&mut self, at: usize) {
        let press = &self.input.presses[at];
        for layer in self.layers_to_close(press, &press.path) {
            if let Some(ix) = self.there(layer) {
                self.raise(ix, EventId::Dismiss, EventData::None);
            }
        }
    }

    /// When the next press is long enough.
    pub(super) fn next_hold(&self) -> Option<f64> {
        let presses = self.input.presses.iter();
        presses
            .filter(|press| press.waits && !press.far && !press.is_claimed())
            .map(|press| press.since + LONG)
            .reduce(f64::min)
    }

    // Text.

    /// Puts the caret where a text was pressed, or selects there. `held` is for a finger that was held there: how far out
    /// the text may be at most.
    pub(super) fn press_text(&mut self, at: usize, held: Option<usize>) {
        let press = &self.input.presses[at];
        if press.is_claimed() {
            return;
        }
        let text = self.text_of(press);
        let Some((n, ix)) = text else {
            if held.is_none() {
                edit::deselect(self);
            }
            return;
        };
        if held.is_some_and(|most| n > most) {
            return;
        }
        let mut pointer = self.seen_by(press, ix);
        if held.is_some() {
            pointer.clicks = 2;
        }
        let position = self.point_in(ix, press.now.position);
        let selects = edit::press(self, ix, position, &pointer);
        let press = &mut self.input.presses[at];
        press.long |= held.is_some();
        if selects {
            press.text = Some(self.nodes.id(ix));
        }
    }

    /// The innermost view of a press in which text can be selected.
    pub(super) fn text_of(&self, press: &Press) -> Option<(usize, u32)> {
        if self.is_path_off(&press.path) {
            return None;
        }
        let chain = press.path.chain().iter().enumerate();
        chain
            .filter_map(|(n, &id)| Some((n, self.there(id)?)))
            .find(|&(_, ix)| edit::is_text(self, ix))
    }

    /// What a finger does at a text when it is lifted.
    pub(super) fn tap_text(&mut self, press: &Press) {
        match self.text_of(press) {
            Some((_, ix)) => {
                let pointer = self.seen_by(press, ix);
                let position = self.point_in(ix, press.now.position);
                edit::press(self, ix, position, &pointer);
                edit::release(self, ix);
            }
            None => edit::deselect(self),
        }
    }

    // Scrolling with fingers.

    /// Moves a scroll with the finger that came first of those that have claimed it.
    fn pan(&mut self, at: usize, id: NodeId, by: Point) {
        let claim = self.input.presses[at].claim;
        let first = self.input.presses.iter().position(|p| p.claim == claim);
        let Some(ix) = self.there(id).filter(|_| first == Some(at)) else {
            return;
        };
        let by = self.turned_back(ix, by);
        if self.is_text_input(ix) {
            edit::scroll_by(self, ix, minus(Point::default(), by));
            return;
        }
        let beyond = self.input.presses[at].beyond;
        let by = plus(minus(Point::default(), by), beyond);
        self.input.presses[at].beyond = self.scroll_with_finger(ix, by);
    }
}
