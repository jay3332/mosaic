//! Where Tab and the arrow keys go.

use mosaic_abi::{Interaction, NodeKind, PropId, Role};

use mosaic_layout::Rect;

use crate::geometry::When;
use crate::node::Flags;
use crate::sort::sort_by;
use crate::{NamedKey, NodeId, Scene, Value};

/// Whether two stretches have at least half of the shorter one in common.
fn overlap((a, a_length): (f32, f32), (b, b_length): (f32, f32)) -> bool {
    let common = (a + a_length).min(b + b_length) - a.max(b);
    common * 2.0 >= a_length.min(b_length)
}

fn same_line(a: &Rect, b: &Rect) -> bool {
    overlap((a.y, a.height), (b.y, b.height))
}

fn same_column(a: &Rect, b: &Rect) -> bool {
    overlap((a.x, a.width), (b.x, b.width))
}

/// A view that Tab or an arrow key can go to.
#[derive(Clone, Copy, Debug)]
struct Stop {
    ix: u32,
    /// Those above 0 come first.
    tab_index: i32,
    /// How many views come before it in the tree.
    rank: usize,
}

/// A focus group.
struct Group {
    ix: u32,
    /// The number of the one around it, which comes before it.
    outer: Option<usize>,
    /// The number of the one that is one stop together with it, if it is in a cell of that. Or else its own.
    home: usize,
    /// It can have the focus itself, such as a row with buttons in it.
    is_stop: bool,
    items: Vec<Stop>,
    /// The numbers of those in its cells.
    inner: Vec<usize>,
}

impl Stop {
    /// Stops in the order of this come one after the other, and those with the same one in the order of the tree.
    fn key(&self) -> i32 {
        match self.tab_index {
            0 => i32::MAX,
            above => above,
        }
    }
}

/// A place in the tree, from the inside out: next to which view it was in the one around it. The innermost view that is
/// still there counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Place {
    steps: Vec<Step>,
    /// Something was pressed there.
    pub is_of_press: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    around: NodeId,
    /// The first one after the place.
    next: Option<NodeId>,
    /// How many were before it.
    before: usize,
}

/// All stops, and where the place is that Tab starts from.
struct Stops {
    /// Those in no focus group.
    alone: Vec<Stop>,
    groups: Vec<Group>,
    /// The first rank after it.
    place: Option<usize>,
}

/// Where to walk to next.
enum Walk {
    /// A view, the number of the focus group around it, whether it is in a cell of that, and whether keys can get to where it is.
    Enter(u32, Option<usize>, bool, bool),
    /// The place is here.
    Place,
}

impl Scene {
    // Finding stops.

    /// Everything that Tab or arrow keys can go to in a part of the tree.
    fn stops_in(&self, from: u32) -> Stops {
        let modal = self.front_modal();
        let focused = self.focused_ix();
        let place = (self.input.focus.place.as_ref())
            .filter(|_| focused.is_none())
            .and_then(|p| self.find(p));
        let mut stops = Stops {
            alone: Vec::new(),
            groups: Vec::new(),
            place: None,
        };
        let mut rank = 0;
        let mut work = vec![Walk::Enter(from, None, false, modal.is_none())];
        while let Some(step) = work.pop() {
            let Walk::Enter(ix, mut group, mut in_cell, mut allowed) = step else {
                stops.place = Some(rank);
                continue;
            };
            if !self.lets_focus_in(ix) || self.is_disabled(ix) {
                // The place can be in there.
                if place.is_some_and(|(around, _)| around == ix || self.contains(ix, around)) {
                    stops.place = Some(rank);
                }
                continue;
            }
            let node = &self.nodes[ix];
            if node.kind == NodeKind::Layer {
                let at = self.layers.iter().position(|&layer| layer == ix);
                allowed = modal.is_none_or(|modal| at.is_some_and(|at| at >= modal));
                (group, in_cell) = (None, false);
            }
            rank += 1;
            // One that Tab leaves out can have the focus, and Tab goes on from there.
            if focused == Some(ix) {
                stops.place = Some(rank);
            }
            let part = self.part(ix);
            let is_stop = allowed && part.tab_index >= 0 && self.wants_keys_with(ix, &part);
            if is_stop {
                let stop = Stop {
                    ix,
                    tab_index: part.tab_index,
                    rank,
                };
                match group {
                    Some(group) => stops.groups[group].items.push(stop),
                    None => stops.alone.push(stop),
                }
            }
            in_cell |= part.cell;
            if part.group.is_some() {
                let number = stops.groups.len();
                let belongs_to = group.filter(|_| in_cell && !is_stop);
                if let Some(outer) = belongs_to {
                    stops.groups[outer].inner.push(number);
                }
                stops.groups.push(Group {
                    ix,
                    outer: group,
                    home: belongs_to.map_or(number, |outer| stops.groups[outer].home),
                    is_stop,
                    items: Vec::new(),
                    inner: Vec::new(),
                });
                (group, in_cell) = (Some(number), false);
            }
            let children = node.children.as_slice();
            let at = place.filter(|(around, _)| *around == ix).map(|(_, at)| at);
            for (n, &child) in children.iter().enumerate().rev() {
                if at == Some(n + 1) {
                    work.push(Walk::Place);
                }
                work.push(Walk::Enter(child, group, in_cell, allowed));
            }
            if at == Some(0) {
                work.push(Walk::Place);
            }
        }
        stops
    }

    /// The first view in another one, or that one itself, that can have the focus. If it is in a focus group in there, the item of the
    /// group that Tab goes to.
    pub(super) fn first_that_can_focus(&self, from: u32) -> Option<u32> {
        let first = self.first_with_focus(from)?;
        let entry = self
            .group_of(first)
            .filter(|&(group, _)| group == from || self.contains(from, group))
            .and_then(|(group, _)| {
                let stops = self.stops_in(self.layer_of(group).unwrap_or(self.root));
                let number = stops.groups.iter().position(|one| one.ix == group)?;
                self.entry_of(&stops, number, self.focused_ix())
            });
        Some(entry.map_or(first, |stop| stop.ix))
    }

    fn first_with_focus(&self, from: u32) -> Option<u32> {
        let mut work = vec![from];
        while let Some(ix) = work.pop() {
            if self.can_focus(ix) {
                return Some(ix);
            }
            // What a layer in it shows is in front of it, and not in it.
            let children = self.nodes.children(ix).iter().rev();
            work.extend(children.filter(|&&child| self.nodes[child].layer().is_none()));
        }
        None
    }

    /// Where Tab goes first in a layer.
    pub(super) fn first_stop_in(&self, layer: u32) -> Option<u32> {
        let stops = self.stops_in(layer);
        let first = self.tab_order(&stops, None).first().copied()?;
        Some(first.ix)
    }

    /// Those of some views that are there, in the order of the tree.
    pub(crate) fn in_tree_order(&self, from: u32, views: &[u32]) -> Vec<u32> {
        let mut found = Vec::with_capacity(views.len());
        let mut work = vec![from];
        while let Some(ix) = work.pop() {
            if views.contains(&ix) {
                found.push(ix);
                if found.len() == views.len() {
                    break;
                }
            }
            work.extend(self.nodes.children(ix).iter().rev());
        }
        found
    }

    /// The stops for Tab: of each focus group only one item, the focused one if it is in there. What is in an item of a group, such as the
    /// buttons of a row, only counts for the item that Tab goes to.
    fn tab_order(&self, stops: &Stops, focused: Option<u32>) -> Vec<Stop> {
        let mut order = stops.alone.clone();
        // Of each group, whether Tab gets into it, and to what.
        let mut entries: Vec<(bool, Option<u32>)> = Vec::with_capacity(stops.groups.len());
        for (at, group) in stops.groups.iter().enumerate() {
            let is_open = group.outer.is_none_or(|outer| {
                let (is_open, entry) = entries[stops.groups[outer].home];
                is_open && (!group.is_stop || entry == Some(group.ix))
            });
            let entry = match is_open && group.home == at {
                true => self.entry_of(stops, at, focused),
                false => None,
            };
            order.extend(entry);
            entries.push((is_open, entry.map(|stop| stop.ix)));
        }
        sort_by(&mut order, |stop| stop.rank as i32);
        sort_by(&mut order, Stop::key);
        order
    }

    /// What the arrow keys go through in a group: its own items, and of each group in one of its cells the item that Tab would go to.
    fn items_of(&self, stops: &Stops, group: usize, focused: Option<u32>) -> Vec<Stop> {
        let group = &stops.groups[group];
        let mut items = group.items.clone();
        if !group.inner.is_empty() {
            let inner = group.inner.iter();
            items.extend(inner.filter_map(|&inner| self.entry_of(stops, inner, focused)));
            sort_by(&mut items, |stop| stop.rank as i32);
        }
        items
    }

    /// The item of a focus group that Tab goes to: the one with the focus or around it, or what is chosen, or what had the focus last, or the
    /// first. The runtime of pages has the same rule in `focus.js`.
    fn entry_of(&self, stops: &Stops, group: usize, focused: Option<u32>) -> Option<Stop> {
        let items = self.items_of(stops, group, focused);
        let group = &stops.groups[group];
        let is_around = |ix: u32, inside: u32| ix == inside || self.contains(ix, inside);
        let around = |ix: u32| items.iter().rfind(|stop| is_around(stop.ix, ix));
        let is_chosen = |stop: &&Stop| {
            let node = &self.nodes[stop.ix];
            node.is(Interaction::Selected)
                || node.is(Interaction::Checked) && !self.is_switched(stop.ix)
        };
        let last = || {
            let id = self.nodes.id(group.ix);
            let mut last = self.input.focus.last.iter();
            let ix = self.there(last.find(|(group, _)| *group == id)?.1)?;
            items.iter().find(|stop| stop.ix == ix)
        };
        focused
            .and_then(around)
            .or_else(|| group.items.iter().find(is_chosen))
            .or_else(last)
            .or(items.first())
            .copied()
    }

    /// Whether `checked` says that it is on by itself, and not that it is the one of several.
    fn is_switched(&self, ix: u32) -> bool {
        const SWITCHES: [u8; 3] = [Role::Switch as u8, Role::Checkbox as u8, Role::Button as u8];
        match self.value(ix, PropId::Role) {
            Value::Enum(role) if role != Role::None as u8 => SWITCHES.contains(&role),
            // It is a button if it doesn't say what else it is.
            _ => self.can_click(ix),
        }
    }

    /// Every view that Tab goes to now, in its order. Of a focus group it is one item, because arrow keys go to the others.
    pub fn tab_stops(&self) -> Vec<NodeId> {
        let stops = self.stops_in(self.root);
        let order = self.tab_order(&stops, self.focused_ix());
        order.iter().map(|stop| self.nodes.id(stop.ix)).collect()
    }

    /// Whether `focusable: false` or a `tab_index` below 0 says that Tab goes past a view.
    pub fn is_no_stop(&self, node: NodeId) -> bool {
        self.nodes
            .find(node)
            .is_some_and(|ix| self.part(ix).tab_index < 0)
    }

    // Moving.

    /// Moves the focus to the next or the previous stop. False if there is none, or if it goes out of the scene.
    pub(super) fn focus_by_tab(&mut self, back: bool) -> bool {
        let focused = self.focused_ix();
        let stops = self.stops_in(self.root);
        let order = self.tab_order(&stops, focused);
        let at = focused.and_then(|ix| order.iter().position(|stop| stop.ix == ix));
        let count = order.len();
        let leaves = self.input.focus.leaves && self.front_modal().is_none();
        if count == 0 {
            if leaves {
                self.leave_focus();
            }
            return false;
        }
        // One more than the number of the stop, so that 0 is before the first one.
        let to = match (at, stops.place) {
            (Some(at), _) if back => at,
            (Some(at), _) => at + 2,
            (None, Some(rank)) => {
                // From a place in the tree, only those go on that are in the order of the tree.
                let first = order.partition_point(|stop| stop.tab_index > 0);
                let after = order[first..].partition_point(|stop| stop.rank <= rank) + first;
                if back { after } else { after + 1 }
            }
            (None, None) if back => count,
            (None, None) => 1,
        };
        if leaves && !(1..=count).contains(&to) {
            self.leave_focus();
            return false;
        }
        self.bring_focus(order[(to + count - 1) % count].ix);
        true
    }

    /// Nothing has the focus, and Tab begins at an end when it comes back.
    pub(super) fn leave_focus(&mut self) {
        self.give_focus(None, false);
        self.input.focus.place = None;
    }

    /// Moves the focus inside a focus group with an arrow key, Home or End. False if that isn't what the key does here. At the end of a group in
    /// a cell, or if that one doesn't use the key, it goes on in the group around the cell.
    pub(super) fn focus_in_group(&mut self, named: NamedKey, shift: bool) -> bool {
        let mut group = self.focused_ix().and_then(|ix| self.group_of(ix));
        while let Some((ix, _)) = group {
            if self.focus_in(ix, named, shift) {
                return true;
            }
            group = self.group_around_cell(ix);
        }
        false
    }

    /// If the focus is in a group in a cell, that one gets its keys before handlers around it do.
    pub(super) fn group_in_cell(&self) -> Option<u32> {
        let (group, _) = self.group_of(self.focused_ix()?)?;
        self.group_around_cell(group).map(|_| group)
    }

    /// The group that a group belongs to because it is in a cell of that.
    fn group_around_cell(&self, group: u32) -> Option<(u32, u8)> {
        let outer = self.group_of(group)?;
        let mut within = self.chain(group).take_while(|&at| at != outer.0);
        (!self.is_stop(group) && within.any(|at| self.part(at).cell)).then_some(outer)
    }

    fn is_stop(&self, ix: u32) -> bool {
        let part = self.part(ix);
        part.tab_index >= 0 && self.wants_keys_with(ix, &part)
    }

    /// The same in one group, around the view with the focus.
    pub(super) fn focus_in(&mut self, group: u32, named: NamedKey, shift: bool) -> bool {
        let Some(focused) = self.focused_ix() else {
            return false;
        };
        let Some(kind) = self.part(group).group else {
            return false;
        };
        let (vertical, horizontal) = (kind != 1, kind != 0);
        let rtl = self.nodes[group].is_rtl();
        let forward = match named {
            NamedKey::Down if vertical => true,
            NamedKey::Up if vertical => false,
            NamedKey::Right if horizontal => !rtl,
            NamedKey::Left if horizontal => rtl,
            NamedKey::Home => true,
            NamedKey::End => false,
            _ => return false,
        };
        let ends = matches!(named, NamedKey::Home | NamedKey::End);
        if self.is_text_input(focused) {
            let one_line = !crate::look::yes(&self.value(focused, PropId::Multiline));
            let up_or_down = matches!(named, NamedKey::Up | NamedKey::Down);
            if !(one_line && up_or_down) || shift {
                return false;
            }
        }
        let stops = self.stops_in(self.layer_of(group).unwrap_or(self.root));
        let Some(number) = stops.groups.iter().position(|one| one.ix == group) else {
            return false;
        };
        let items = self.items_of(&stops, number, Some(focused));
        let count = items.len();
        if count == 0 {
            return false;
        }
        if kind == 2
            && !ends
            && let Some(to) = self.next_by_place(&items, focused, named)
        {
            self.bring_focus(to);
            return true;
        }
        let at = items.iter().position(|stop| stop.ix == focused);
        let is_last = at == Some(if forward { count - 1 } else { 0 });
        if is_last && !ends && stops.groups[number].home != number {
            return false;
        }
        let to = match (at, forward) {
            (Some(at), true) if !ends => (at + 1) % count,
            (Some(at), false) if !ends => (at + count - 1) % count,
            (_, true) => 0,
            (_, false) => count - 1,
        };
        self.bring_focus(items[to].ix);
        true
    }

    /// Whether a view in a focus group is a cell, or a row that has the focus itself.
    fn is_cell_or_row(&self, ix: u32) -> bool {
        let part = self.part(ix);
        (part.cell || part.group.is_some() && self.is_stop(ix)) && self.group_of(ix).is_some()
    }

    /// F2, and Enter where that presses nothing: from a cell or a row to the first thing in it, and with F2 on to the next one from there.
    pub(super) fn go_in(&mut self, named: NamedKey) -> bool {
        let Some(focused) = self.focused_ix() else {
            return false;
        };
        if named != NamedKey::F2 && !(named == NamedKey::Enter && self.is_cell_or_row(focused)) {
            return false;
        }
        let Some(around) = self.chain(focused).find(|&ix| self.is_cell_or_row(ix)) else {
            return false;
        };
        let group = match self.part(around).group {
            Some(_) => Some(around),
            None => self.group_of(around).map(|(group, _)| group),
        };
        let stops = self.stops_in(self.layer_of(around).unwrap_or(self.root));
        let Some(number) = stops.groups.iter().position(|one| Some(one.ix) == group) else {
            return false;
        };
        let mut items = self.items_of(&stops, number, Some(focused));
        items.retain(|stop| stop.ix != around && self.contains(around, stop.ix));
        let at = items.iter().position(|stop| stop.ix == focused);
        let next = at.map_or(0, |at| (at + 1) % items.len());
        let Some(to) = items.get(next).filter(|to| to.ix != focused) else {
            return false;
        };
        self.bring_focus(to.ix);
        true
    }

    /// Escape inside of a cell or a row that can have the focus itself: back to that.
    pub(super) fn go_out(&mut self) -> bool {
        let around = self.focused_ix().and_then(|focused| {
            let mut around = self.chain(focused).skip(1);
            around.find(|&ix| self.is_cell_or_row(ix) && self.is_stop(ix))
        });
        if let Some(ix) = around {
            self.bring_focus(ix);
        }
        around.is_some()
    }

    /// What an arrow key leads to in a group with rows and columns, by where the items are in the window. Nothing if none is there: then
    /// their order counts. The runtime of pages has the same rule in `focus.js`.
    fn next_by_place(&self, items: &[Stop], from: u32, named: NamedKey) -> Option<u32> {
        let place = |ix| self.geometry().window_rect(ix, When::Now);
        let from = place(from);
        let all: Vec<(u32, Rect)> = items.iter().map(|stop| (stop.ix, place(stop.ix))).collect();
        let back = matches!(named, NamedKey::Up | NamedKey::Left);
        let is_ahead = |by: f32| if back { by < 0.0 } else { by > 0.0 };
        let beside = |r: &Rect| (r.x + r.width / 2.0) - (from.x + from.width / 2.0);
        let aside = |r: &Rect| beside(r).abs().round() as i64;
        if matches!(named, NamedKey::Left | NamedKey::Right) {
            let line = all.iter().filter(|(_, r)| same_line(r, &from));
            let ahead = line.filter(|(_, r)| is_ahead(beside(r)));
            return ahead.min_by_key(|(_, r)| aside(r)).map(|one| one.0);
        }
        // How far down a line is, or how far up.
        let far = |r: &Rect| (if back { -(r.y + r.height) } else { r.y }).round() as i64;
        let below = |r: &Rect| (r.y + r.height / 2.0) - (from.y + from.height / 2.0);
        let others = all.iter().filter(|(_, r)| !same_line(r, &from));
        let others: Vec<&(u32, Rect)> = others.collect();
        let mut ahead = others.clone();
        ahead.retain(|(_, r)| is_ahead(below(r)));
        if ahead.is_empty() {
            // After the last line comes the first.
            ahead = others;
        }
        let column = ahead.iter().filter(|(_, r)| same_column(r, &from));
        if let Some(next) = column.min_by_key(|(_, r)| (far(r), aside(r))) {
            return Some(next.0);
        }
        // The next line is shorter.
        let nearest = ahead.iter().min_by_key(|(_, r)| (far(r), aside(r)))?.1;
        let line = ahead.iter().filter(|(_, r)| same_line(r, &nearest));
        line.min_by_key(|(_, r)| aside(r)).map(|one| one.0)
    }

    /// Moves the focus to a view for somebody who wants to have it there.
    pub(super) fn bring_focus(&mut self, ix: u32) {
        let is_new = self.focused_ix() != Some(ix);
        self.give_focus(Some(ix), true);
        self.input.focus.by_person |= is_new;
        self.reveal_later(ix);
    }

    /// The focus group that a view belongs to, and which keys that uses.
    fn group_of(&self, ix: u32) -> Option<(u32, u8)> {
        self.chain(ix)
            .skip(1)
            .find_map(|at| Some((at, self.part(at).group?)))
    }

    /// Notes that an item of a focus group has the focus. For the group around a row or a cell, that is the row, or what is in the cell.
    pub(super) fn remember_item(&mut self, mut ix: u32) {
        let mut around = self.group_of(ix);
        let mut last = std::mem::take(&mut self.input.focus.last);
        while let Some((group, _)) = around {
            let (id, item) = (self.nodes.id(group), self.nodes.id(ix));
            last.retain(|&(other, _)| other != id && self.nodes.find(other).is_some());
            last.push((id, item));
            around = if self.is_stop(group) {
                ix = group;
                self.group_of(group)
            } else {
                self.group_around_cell(group)
            };
        }
        self.input.focus.last = last;
    }

    // Places.

    /// Where in a view that is still there a place is: before which child.
    fn find(&self, place: &Place) -> Option<(u32, usize)> {
        place.steps.iter().find_map(|step| {
            let around = self.there(step.around)?;
            let children = self.nodes.children(around);
            let next = step.next.and_then(|id| {
                let next = self.nodes.find(id)?;
                children.iter().position(|&child| child == next)
            });
            Some((around, next.unwrap_or(step.before.min(children.len()))))
        })
    }

    /// The place of a view, which may just be on its way out of the tree.
    pub(super) fn place_of(&self, ix: u32) -> Place {
        let mut steps = Vec::new();
        let mut at = ix;
        while let Some(parent) = self.nodes.parent(at) {
            let children = self.nodes.children(parent);
            let before = children.iter().position(|&child| child == at);
            let before = before.unwrap_or(children.len());
            let next = children.get(before + 1).map(|&next| self.nodes.id(next));
            steps.push(Step {
                around: self.nodes.id(parent),
                next,
                before,
            });
            at = parent;
        }
        Place {
            steps,
            is_of_press: false,
        }
    }

    /// Called for a view with some state that is taken out of the tree. What is around it comes before what is inside.
    pub(super) fn focus_detached(&mut self, ix: u32) {
        let id = self.nodes.id(ix);
        let outermost = self
            .nodes
            .parent(ix)
            .is_none_or(|parent| self.nodes[parent].has(Flags::ATTACHED));
        if outermost && self.input.focus.chain.contains(&id) {
            self.input.focus.place = Some(self.place_of(ix));
        }
    }

    /// Keeps the place of the view that is about to lose the focus.
    pub(super) fn note_place(&mut self) {
        // If the view with the focus was taken out, its place was noted then.
        let chain = &self.input.focus.chain;
        let first = chain.iter().position(|&id| self.there(id).is_some());
        let Some((at, around)) = first.and_then(|at| Some((at, self.there(chain[at])?))) else {
            return;
        };
        let found = match at.checked_sub(1) {
            None => Some(around),
            // One that is on its way out is still among the children of what is around it.
            Some(inside) => {
                let mut children = self.nodes.children(around).iter().copied();
                children.find(|&ix| self.nodes.id(ix) == chain[inside])
            }
        };
        if let Some(ix) = found {
            self.input.focus.place = Some(self.place_of(ix));
        }
    }

    /// Something was pressed that can't have the focus. Tab goes on from there.
    pub(super) fn tab_goes_on_at(&mut self, ix: u32) {
        let mut place = self.place_of(ix);
        place.is_of_press = true;
        // What is inside of it comes next.
        place.steps.insert(
            0,
            Step {
                around: self.nodes.id(ix),
                next: self.nodes.children(ix).first().map(|&c| self.nodes.id(c)),
                before: 0,
            },
        );
        self.input.focus.place = Some(place);
    }
}
