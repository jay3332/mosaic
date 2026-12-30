//! The keyboard focus: who has it, how it moves, and how layers take it and give it back.

use mosaic_abi::{EventId, Interaction, PropId};

use super::Part;
use super::order::Place;
use crate::geometry::When;
use crate::look::yes;
use crate::node::{Flags, dirty};
use crate::{EventData, NodeId, Scene, edit};

/// How many views are remembered for [`Scene::focus_back`].
const MOST_PAST: usize = 32;

#[derive(Default)]
pub(super) struct Focus {
    /// The view with the focus and those around it in its chain, from the inside out.
    pub chain: Vec<NodeId>,
    /// Those that were around a view that has lost the focus because it went away. They hear of it when the focus goes somewhere else.
    around: Vec<NodeId>,
    /// It is `focus_visible`: no press was the last thing that somebody did when it moved.
    pub visible: bool,
    /// Somebody has brought it there, with a key or by assistive technology, and neither the program nor a layer that came or went.
    pub by_person: bool,
    /// The program has moved the focus since somebody set this to false.
    pub asked: bool,
    /// New views with `autofocus`. They or something in them get the focus.
    pub wanted: Vec<NodeId>,
    /// Where Tab goes on when nothing has the focus.
    pub place: Option<Place>,
    /// Layers that the focus has gone into.
    entered: Vec<Entered>,
    /// The layers that were shown when it was last looked, except those with `hover_only`.
    known: Vec<NodeId>,
    /// Which item of a focus group had the focus last.
    pub last: Vec<(NodeId, NodeId)>,
    /// What had it lately, the last one at the end.
    past: Vec<Past>,
    /// Has to be scrolled into view.
    pub reveal: Option<NodeId>,
    /// The window doesn't have the keyboard.
    pub(super) away: bool,
    /// What the program knows of [`Scene::is_typing`].
    told_typing: bool,
    /// Tab goes out at the end, to what is around the scene.
    pub(super) leaves: bool,
}

/// A layer that the focus has gone into.
#[derive(Clone, PartialEq)]
struct Entered {
    layer: NodeId,
    /// What had it before.
    before: Option<NodeId>,
    /// Where that was, or where Tab would have gone on if nothing had it.
    place: Option<Place>,
}

/// What had the focus at some time.
#[derive(Clone, PartialEq)]
enum Past {
    View(NodeId),
    /// It was taken away, as by a press beside everything. Tab would have gone on here.
    Nothing(Option<Place>),
}

/// Where the focus has been, which decides where Tab goes. [`Scene::focus_past`] gives it.
#[derive(Clone, PartialEq)]
pub struct FocusPast {
    place: Option<Place>,
    entered: Vec<Entered>,
    last: Vec<(NodeId, NodeId)>,
    past: Vec<Past>,
}

impl Focus {
    pub fn first(&self) -> Option<NodeId> {
        self.chain.first().copied()
    }
}

impl Scene {
    /// Gives a view the keyboard focus, or the first view inside it that can have it. If there is none, nothing happens.
    /// `None` takes the focus away from the view that has it.
    ///
    /// `visible` shows it even if the last thing that somebody did was a press. Call this at the end of a turn, when the
    /// tree is up to date: it counts more than `autofocus` of the views that are there by then.
    pub fn focus(&mut self, node: Option<NodeId>, visible: bool) {
        let to = match node {
            Some(id) => {
                let found = self.there(id).and_then(|ix| self.first_that_can_focus(ix));
                let Some(ix) = found else { return };
                Some(ix)
            }
            None => None,
        };
        self.input.focus.asked = true;
        self.input.focus.wanted.clear();
        if to.is_none() {
            // Tab goes on from there.
            self.note_place();
        }
        for at in 0..self.restyle.len() {
            let ix = self.restyle[at];
            self.nodes[ix].set(Flags::MET);
        }
        self.give_focus(to, visible || !self.input.by_press);
        self.input.focus.reveal = self.input.focus.first();
    }

    /// What is known of where the focus has been, for [`Scene::set_focus_past`].
    pub fn focus_past(&self) -> FocusPast {
        let focus = &self.input.focus;
        FocusPast {
            place: focus.place.clone(),
            entered: focus.entered.clone(),
            last: focus.last.clone(),
            past: focus.past.clone(),
        }
    }

    /// Forgets where the focus has been since then, so that Tab goes the same way again. What has the focus stays.
    pub fn set_focus_past(&mut self, before: FocusPast) {
        let focus = &mut self.input.focus;
        focus.place = before.place;
        focus.entered = before.entered;
        focus.last = before.last;
        focus.past = before.past;
    }

    /// Gives the focus back to what had it last outside of a view, if that view or something in it has it now, or nothing has. The view can be gone.
    /// If it was taken away before it came into the view, nothing has it after this either, and Tab goes on where it would have then.
    pub fn focus_back(&mut self, from: Option<NodeId>) {
        let around = from.and_then(|id| self.there(id));
        let is_inside =
            |ix: u32| around.is_some_and(|around| ix == around || self.contains(around, ix));
        if !self.focused_ix().is_none_or(is_inside) {
            return;
        }
        let from_nothing = around.and_then(|around| self.came_from_nothing(around));
        let before = from_nothing.map(Err).or_else(|| {
            let mut past = self.input.focus.past.iter().rev();
            past.find_map(|past| match past {
                Past::View(id) => {
                    let ix = self.there(*id)?;
                    (!is_inside(ix) && self.can_focus(ix)).then_some(Ok(*id))
                }
                Past::Nothing(place) => Some(Err(place.clone())),
            })
        });
        let Some(before) = before else { return };
        self.focus(before.as_ref().ok().copied(), false);
        if let Err(place) = before {
            self.input.focus.place = place;
            // Layers that close don't give it back to what is around them.
            let mut entered = std::mem::take(&mut self.input.focus.entered);
            entered.retain(|entered| {
                let layer = self.nodes.find(entered.layer);
                !around
                    .zip(layer)
                    .is_some_and(|(around, layer)| self.contains(around, layer))
            });
            self.input.focus.entered = entered;
        }
    }

    /// Whether Tab goes out behind the last stop, and before the first one, instead of beginning again at the other end. Then nothing has the
    /// focus, and the key wasn't used. That is for a scene that is a part of a window of another program. A modal layer keeps the focus.
    pub fn set_tab_leaves(&mut self, leaves: bool) {
        self.input.focus.leaves = leaves;
    }

    /// The node that has the keyboard focus.
    pub fn focused(&self) -> Option<NodeId> {
        self.focused_ix().map(|ix| self.nodes.id(ix))
    }

    /// Whether a `TextInput` has the focus, also while the window doesn't have the keyboard.
    pub fn is_typing(&self) -> bool {
        self.text_input().is_some()
    }

    /// The same, if the program doesn't know it yet.
    pub(crate) fn news_of_typing(&self) -> Option<bool> {
        let now = self.is_typing();
        (now != self.input.focus.told_typing).then_some(now)
    }

    /// The program is about to hear of it.
    pub(crate) fn tell_typing(&mut self) -> Option<bool> {
        let news = self.news_of_typing()?;
        self.input.focus.told_typing = news;
        Some(news)
    }

    pub(super) fn focused_ix(&self) -> Option<u32> {
        self.input.focus.first().and_then(|id| self.there(id))
    }

    /// The `TextInput` that has the focus.
    pub(crate) fn text_input(&self) -> Option<u32> {
        self.focused_ix().filter(|&ix| self.is_text_input(ix))
    }

    /// Moves the focus to a view that can have it, or takes it away. Raises `blur` and `focus`.
    pub(super) fn give_focus(&mut self, to: Option<u32>, visible: bool) {
        if to.is_none() && self.input.focus.chain.is_empty() {
            return;
        }
        self.note_leaving_bar(to);
        let new: Vec<NodeId> = to
            .into_iter()
            .flat_map(|ix| self.chain(ix))
            .map(|ix| self.nodes.id(ix))
            .collect();
        let mut old = std::mem::take(&mut self.input.focus.chain);
        let (was, is) = (old.first().copied(), new.first().copied());
        old.append(&mut self.input.focus.around);
        if let Some(ix) = to {
            self.note_entering(ix, was);
            let place = self.input.focus.place.take();
            if was.is_none()
                && let Some(Past::Nothing(before)) = self.input.focus.past.last_mut()
            {
                *before = place;
            }
        }
        if was != is
            && let Some(ix) = was.and_then(|id| self.nodes.find(id))
        {
            self.set_state(ix, Interaction::FocusVisible, false);
        }
        if let Some(ix) = to {
            self.set_state(ix, Interaction::FocusVisible, visible);
        }
        for id in old.iter().filter(|id| !new.contains(id)) {
            let Some(ix) = self.nodes.find(*id) else {
                continue;
            };
            self.set_state(ix, Interaction::Focused, false);
            if self.there(*id).is_some() {
                self.raise(ix, EventId::Blur, EventData::None);
            }
        }
        for &id in &new {
            let Some(ix) = self.nodes.find(id) else {
                continue;
            };
            self.set_state(ix, Interaction::Focused, true);
            if !old.contains(&id) {
                self.raise(ix, EventId::Focus, EventData::None);
            }
        }
        self.input.focus.chain = new;
        self.input.focus.visible = visible && to.is_some();
        self.input.focus.by_person &= visible && was == is;
        // Layers at the caret go to another one, or to their view.
        self.layers_stale |= self.has_layer_at_caret();
        if was == is {
            if let Some(ix) = self.text_input()
                && !self.input.focus.away
            {
                // Typing ended when it was moved to another place.
                edit::focused(self, ix, true);
            }
            return;
        }
        if let Some(ix) = was.and_then(|id| self.nodes.find(id))
            && self.is_text_input(ix)
        {
            edit::focused(self, ix, false);
        }
        let past = &mut self.input.focus.past;
        past.push(is.map_or(Past::Nothing(None), Past::View));
        if past.len() > MOST_PAST {
            past.remove(0);
        }
        if let Some(ix) = to {
            self.remember_item(ix);
            if self.is_text_input(ix) {
                edit::focused(self, ix, !self.input.focus.away);
            }
        }
    }

    /// The view with the focus is gone or can't have it any longer. The place stays, so what was around it gets no `blur` yet.
    fn lose_focus(&mut self) {
        let old = std::mem::take(&mut self.input.focus.chain);
        self.input.focus.visible = false;
        self.layers_stale |= self.has_layer_at_caret();
        for (at, &id) in old.iter().enumerate() {
            let Some(ix) = self.nodes.find(id) else {
                continue;
            };
            self.set_state(ix, Interaction::Focused, false);
            if at > 0 {
                continue;
            }
            self.set_state(ix, Interaction::FocusVisible, false);
            if self.there(id).is_some() {
                self.raise(ix, EventId::Blur, EventData::None);
            }
            if self.is_text_input(ix) {
                edit::focused(self, ix, false);
            }
        }
        self.input.focus.around = old.into_iter().skip(1).collect();
    }

    /// Whether something in this view had the focus and is gone, and the focus wasn't given to anything since.
    #[cfg(test)]
    pub(crate) fn waits_for_blur(&self, node: NodeId) -> bool {
        self.input.focus.around.contains(&node)
    }

    /// Notes what had the focus before it went into layers.
    fn note_entering(&mut self, to: u32, was: Option<NodeId>) {
        if self.layers.is_empty() {
            return;
        }
        let layers: Vec<u32> = self
            .around(to)
            .filter(|&ix| self.nodes[ix].is_layer())
            .collect();
        let before = was.and_then(|id| self.nodes.find(id));
        let place = match before {
            _ if layers.is_empty() => return,
            Some(before) => Some(self.place_of(before)),
            None => self.input.focus.place.clone(),
        };
        for ix in layers {
            let layer = self.nodes.id(ix);
            let inside = before.is_some_and(|was| was == ix || self.contains(ix, was));
            let entered = &mut self.input.focus.entered;
            if !inside && !entered.iter().any(|entered| entered.layer == layer) {
                entered.push(Entered {
                    layer,
                    before: was,
                    place: place.clone(),
                });
            }
        }
    }

    /// If only modal layers keep a view from having the focus, it gets it when they are gone.
    fn note_modals_over(&mut self, ix: u32) {
        let Some(modal) = self.front_modal().filter(|_| self.is_reachable(ix, None)) else {
            return;
        };
        let id = self.nodes.id(ix);
        for at in 0..=modal {
            let layer = self.layers[at];
            if self.is_modal(layer) && !self.contains(layer, ix) {
                self.note_entering(layer, Some(id));
            }
        }
    }

    pub(super) fn window_focus(&mut self, on: bool) {
        if std::mem::replace(&mut self.input.focus.away, !on) == !on {
            return;
        }
        if let Some(ix) = self.text_input() {
            edit::focused(self, ix, on);
        }
        if !on {
            // Another window hears of what happens to them now.
            self.let_go_all();
            self.let_carried_go(false);
        }
    }

    // Who can have it.

    /// Whether a view can have the focus: it wants keys, isn't disabled, can be seen, and isn't behind a modal layer.
    pub(super) fn can_focus(&self, ix: u32) -> bool {
        self.wants_keys(ix) && self.is_reachable(ix, self.front_modal())
    }

    /// Whether it is a control or has `focusable`, or keys can pick it up.
    pub(crate) fn wants_keys(&self, ix: u32) -> bool {
        self.wants_keys_with(ix, &self.part(ix))
    }

    pub(super) fn wants_keys_with(&self, ix: u32, part: &Part) -> bool {
        part.focusable
            || part.link
            || self.is_text_input(ix)
            || self.nodes[ix].listens(EventId::Click)
            || self.moves_by_keys(ix, part.grip)
    }

    fn moves_by_keys(&self, ix: u32, is_grip: bool) -> bool {
        is_grip && self.picked_by(ix, true).is_some()
            || self.nodes[ix].carried() != 0 && !self.has_grip(ix)
    }

    /// Whether a view can have the focus because keys pick up something there: it is carried, or is the grip for that.
    pub fn is_moved_by_keys(&self, id: NodeId) -> bool {
        let found = self.nodes.find(id);
        found.is_some_and(|ix| self.moves_by_keys(ix, self.is_grip(ix)))
    }

    /// Whether keys can get to a view, by where it is.
    pub(super) fn is_reachable(&self, ix: u32, modal: Option<usize>) -> bool {
        !self.is_off(ix) && self.is_in_front(ix, modal)
    }

    /// The same, whether it is disabled or not.
    pub(super) fn is_in_front(&self, ix: u32, modal: Option<usize>) -> bool {
        if !self.around(ix).all(|at| self.lets_focus_in(at)) {
            return false;
        }
        match modal {
            Some(modal) => self
                .layer_of(ix)
                .and_then(|layer| self.layers.iter().position(|&other| other == layer))
                .is_some_and(|at| at >= modal),
            None => true,
        }
    }

    /// Whether a view is shown and isn't a hint or `inert`, whatever is around it.
    pub(super) fn lets_focus_in(&self, ix: u32) -> bool {
        !self.is_inert(ix) && self.is_there_for_focus(ix)
    }

    /// The same, whether it is `inert` or not.
    fn is_there_for_focus(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        if node.has(Flags::LEAVING) {
            return false;
        }
        // Where new views are isn't known before the next layout.
        let new = node.has(Flags::FRESH);
        match node.layer() {
            Some(layer) => !layer.hover_only && (layer.open || new),
            None if node.is_layer() => !yes(&self.value(ix, PropId::HoverOnly)),
            None => new || self.geometry().is_shown(ix, When::Now),
        }
    }

    /// Where in `Scene::layers` the modal layer is that is in front of the others.
    pub(super) fn front_modal(&self) -> Option<usize> {
        self.layers.iter().rposition(|&ix| {
            // Also if it is `inert` itself: then nothing can have the focus.
            self.nodes[ix].has(Flags::ATTACHED)
                && self.is_modal(ix)
                && self.is_there_for_focus(ix)
                && (self.around(ix).skip(1)).all(|at| self.lets_focus_in(at))
        })
    }

    fn is_modal(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        match node.layer() {
            Some(layer) if node.dirty & (dirty::CONTENT | dirty::RULES) == 0 => layer.modal,
            _ => yes(&self.value(ix, PropId::Modal)) && !yes(&self.value(ix, PropId::HoverOnly)),
        }
    }

    /// The layers that are shown and can be hit, the one in front last. A modal one is among them if it is `inert` itself,
    /// because it still keeps everybody from what is behind it.
    pub(super) fn shown_layers(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.layers_in_order()
            .filter(|&ix| self.is_shown_layer(ix))
            .map(|ix| self.nodes.id(ix))
    }

    pub(super) fn is_shown_layer(&self, ix: u32) -> bool {
        self.nodes[ix].layer().is_some_and(|layer| layer.open)
            && !self.is_out_of_reach(ix)
            && !self.nodes[ix].has(Flags::LEAVING)
    }

    // What changes it without anyone asking.

    /// Whether the next frame may move the focus: a view with `autofocus` or a layer has come, or a layer has gone.
    pub(super) fn moves_focus(&self) -> bool {
        let focus = &self.input.focus;
        let is_new = |ix: &u32| {
            let node = &self.nodes[*ix];
            node.has(Flags::ATTACHED)
                && !node.has(Flags::MET)
                && (node.is_layer() || yes(&self.value(*ix, PropId::Autofocus)))
        };
        let is_gone = |id: &NodeId| match self.there(*id) {
            Some(ix) => self.nodes[ix].has(Flags::LEAVING),
            None => true,
        };
        !focus.wanted.is_empty()
            || self.restyle.iter().any(is_new)
            || focus.known.iter().any(is_gone)
    }

    /// If what has the focus was removed or can't have it any longer, nothing has it.
    pub(super) fn check_focus(&mut self) {
        let Some(id) = self.input.focus.first() else {
            return;
        };
        let modal = self.front_modal();
        let found = self.there(id).filter(|&ix| {
            // Layers can have it when nothing in them can.
            let wants = self.nodes[ix].is_layer() || self.wants_keys(ix);
            wants && self.is_reachable(ix, modal)
        });
        let Some(ix) = found else {
            if let Some(ix) = self.there(id) {
                self.note_modals_over(ix);
            }
            self.note_place();
            return self.lose_focus();
        };
        self.input.focus.place = None;
        let mut old = self.input.focus.chain.iter();
        let mut same = true;
        for at in self.chain(ix) {
            same &=
                old.next() == Some(&self.nodes.id(at)) && self.nodes[at].is(Interaction::Focused);
        }
        if !same || old.next().is_some() {
            // It was moved to another place.
            self.give_focus(Some(ix), self.input.focus.visible);
        }
    }

    /// After layout: layers that are new take the focus, those that are gone give it back, and new views with
    /// `autofocus` get it.
    pub(super) fn settle_focus(&mut self) {
        self.check_focus();
        let wanted = std::mem::take(&mut self.input.focus.wanted);
        if !(self.layers.is_empty() && self.input.focus.known.is_empty()) {
            self.settle_layers(&wanted);
        } else if !wanted.is_empty() {
            self.focus_wanted(self.root, &wanted, &[]);
        }
        if let Some(id) = self.input.focus.reveal.take()
            && let Some(ix) = self.there(id)
        {
            self.reveal(ix);
        }
    }

    fn settle_layers(&mut self, wanted: &[NodeId]) {
        let shown: Vec<NodeId> = self.shown_layers().collect();
        // One that isn't `inert` any longer gets the focus like a new one.
        let usable = shown.iter().copied();
        let usable = usable.filter(|&layer| self.there(layer).is_some_and(|ix| !self.is_inert(ix)));
        let usable: Vec<NodeId> = usable.collect();
        let known = std::mem::replace(&mut self.input.focus.known, usable.clone());
        let entered = std::mem::take(&mut self.input.focus.entered);
        let (here, gone): (Vec<_>, Vec<_>) = entered
            .into_iter()
            .partition(|entered| shown.contains(&entered.layer));
        self.input.focus.entered = here;
        // The last one first, because the one before it may get the focus back.
        for gone in gone.iter().rev() {
            self.leave_layer(gone);
        }
        let new: Vec<u32> = usable
            .iter()
            .filter(|layer| !known.contains(layer))
            .filter_map(|&layer| self.there(layer))
            .collect();
        if !wanted.is_empty() {
            self.focus_wanted(self.root, wanted, &new);
        }
        for ix in new {
            let has_focus = |scene: &Self| {
                let focused = scene.focused_ix();
                focused.is_some_and(|focused| focused == ix || scene.contains(ix, focused))
            };
            if has_focus(self) || self.focus_wanted(ix, wanted, &[]) {
                continue;
            }
            if self.nodes[ix].layer().is_some_and(|layer| layer.modal)
                && self.is_reachable(ix, self.front_modal())
            {
                let first = self.first_stop_in(ix).unwrap_or(ix);
                self.give_focus(Some(first), !self.input.by_press);
                self.reveal_later(first);
            }
        }
    }

    /// Gives the focus to the first of some views that is in another one, unless it is in one of the layers in `except`.
    /// As with [`focus`](Self::focus), it goes to the first view inside that can have it.
    fn focus_wanted(&mut self, around: u32, wanted: &[NodeId], except: &[u32]) -> bool {
        let candidates: Vec<u32> = wanted
            .iter()
            .filter_map(|&id| self.there(id))
            .filter_map(|ix| self.first_that_can_focus(ix))
            .filter(|&ix| ix == around || self.contains(around, ix))
            .filter(|&ix| !except.iter().any(|&layer| self.contains(layer, ix)))
            .collect();
        let first = match candidates[..] {
            [] => return false,
            [only] => Some(only),
            _ => self.in_tree_order(around, &candidates).first().copied(),
        };
        let Some(ix) = first else { return false };
        self.give_focus(Some(ix), !self.input.by_press);
        self.reveal_later(ix);
        true
    }

    /// A layer isn't shown anymore.
    fn leave_layer(&mut self, gone: &Entered) {
        let inside = match (self.focused_ix(), self.nodes.find(gone.layer)) {
            (Some(ix), Some(layer)) => self.contains(layer, ix),
            (None, _) => true,
            _ => false,
        };
        if !inside {
            return;
        }
        let before = gone.before.and_then(|id| self.there(id));
        if let Some(ix) = before.filter(|&ix| self.can_focus(ix)) {
            self.give_focus(Some(ix), !self.input.by_press);
            self.reveal_later(ix);
            return;
        }
        if let Some(ix) = before {
            self.note_modals_over(ix);
        }
        // It may be gone, as an entry is that a menu deletes. A press beside the layer came later.
        let place = &mut self.input.focus.place;
        if !place.as_ref().is_some_and(|place| place.is_of_press) {
            place.clone_from(&gone.place);
        }
    }
}
