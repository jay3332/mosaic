//! Containers whose children exist only near the visible part.
//!
//! The program makes a range of items. Space above and below stands for the others, by their height when they were last
//! there, or by an estimate. When an estimate turns out wrong, the scroll moves by the difference, so that what is
//! visible stays where it is.
//!
//! An item that is pressed or has the focus stays, however far away it is. It then stands alone, at the place where it
//! belongs in that space.
//!
//! An item that is carried stays too, and takes no room, and where it would go there is room for it: see [`Away`].

use std::ops::Range;

use mosaic_abi::{NodeKind, PropId};

use crate::geometry::When;
use crate::look::yes;
use crate::node::{Content, Flags, Node};
use crate::sheet::Group;
use crate::{Host, NodeId, Point, Scene, input, motion};

/// Height of an item before any was laid out, in px.
const GUESS: f32 = 40.0;

/// Items this far beyond the visible part exist too, in px, or as far as half of the visible part if that is more.
const MARGIN: f32 = 200.0;

/// In place of the number of an item that was taken out, until the program removes its child.
const GONE: u32 = u32::MAX;

/// Items per entry of [`Heights::blocks`].
const BLOCK: usize = 64;

/// What a container with `lazy` has.
#[derive(Debug, Default)]
pub(crate) struct LazyNode {
    /// Space in place of the items before and after those that exist.
    pub pads: (f32, f32),
    heights: Heights,
    /// The items near the visible part.
    range: Range<u32>,
    /// The items that exist, in order, one for each child: those in `range`, and the few that are held far from it.
    numbers: Vec<u32>,
    /// The program has to be asked even if everything visible is there.
    stale: bool,
    /// What was at the top of the visible part before items came or went.
    anchor: Option<Anchor>,
    /// What could be seen when the program put others in the place of the anchor: how far each was from the start of the
    /// first item, and how high it is. If most of them went the same way, the anchor is one of them.
    seen: Vec<(NodeId, f32, f32)>,
    /// All of it is above what is seen, so the scroll holds on to something else.
    is_passed: bool,
    /// `away` has to be found out again, because items have other numbers.
    is_renumbered: bool,
    /// Space between items.
    gap: f32,
    /// Items that are leaving and still take up room, how much of it, and whether they are above what is visible.
    folding: Vec<(u32, f32, bool)>,
    /// Items that the program added since it was asked last. Others that come were there all the time, for whoever
    /// looks.
    added: Vec<Range<u32>>,
    away: Away,
}

/// What is different while something is carried.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Away {
    /// The item that is on its way.
    item: Option<u32>,
    /// The item in front of which there is room, and how high that is.
    room: Option<(u32, f32)>,
}

/// An item that stays where it is on the screen while other items come and go.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    item: u32,
    /// How far it was from the start of the first item.
    start: f32,
    /// For an item that wasn't made yet, the height that was assumed for it, and how much of that was above what is visible.
    guessed: Option<(f32, f32)>,
}

impl LazyNode {
    /// Notes that items were taken out, and others put in their place.
    fn note_added(&mut self, at: u32, removed: u32, added: u32) {
        let end = at.saturating_add(removed);
        let mut all = Vec::with_capacity(self.added.len() + 1);
        for old in &self.added {
            all.push(old.start..old.end.min(at));
            let after = |item: u32| item.max(end) - removed + added;
            all.push(after(old.start)..after(old.end));
        }
        all.push(at..at + added);
        all.retain(|range| !range.is_empty());
        self.added = all;
    }

    /// The number of the item that a child is, counted among those that aren't leaving.
    pub fn number(&self, child: usize) -> Option<u32> {
        let number = self.numbers.get(child).copied();
        number.filter(|&number| number != GONE)
    }

    /// How many items there are, also those that don't exist.
    pub fn count(&self) -> u32 {
        self.heights.each.len() as u32
    }

    /// The items that exist, as ranges.
    pub fn ranges(&self) -> Vec<Range<u32>> {
        let numbers = self.numbers.iter().filter(|&&number| number != GONE);
        merged(numbers.map(|&number| number..number + 1).collect())
    }
}

/// Sorts ranges and makes one of those that touch.
fn merged(mut ranges: Vec<Range<u32>>) -> Vec<Range<u32>> {
    ranges.retain(|range| !range.is_empty());
    ranges.sort_by_key(|range| range.start);
    ranges.dedup_by(|next, before| {
        let touches = next.start <= before.end;
        if touches {
            before.end = before.end.max(next.end);
        }
        touches
    });
    ranges
}

/// Heights of all items, as far as they are known.
#[derive(Debug, Default)]
struct Heights {
    /// NaN for unknown ones.
    each: Vec<f32>,
    /// For each block, the sum of the known ones, and how many are unknown.
    blocks: Vec<(f32, u32)>,
    /// What unknown ones count as. NaN until something was laid out.
    estimate: f32,
}

impl Heights {
    fn resize(&mut self, count: usize) {
        self.each.resize(count, f32::NAN);
        self.sum_up();
    }

    fn sum_up(&mut self) {
        self.blocks.clear();
        self.blocks.extend(self.each.chunks(BLOCK).map(sum_block));
    }

    fn set(&mut self, item: usize, height: f32) -> bool {
        match self.each.get_mut(item) {
            Some(slot) if *slot != height => *slot = height,
            _ => return false,
        }
        let block = item / BLOCK;
        let end = self.each.len().min((block + 1) * BLOCK);
        self.blocks[block] = sum_block(&self.each[block * BLOCK..end]);
        true
    }

    fn guess(&self) -> f32 {
        if self.estimate.is_nan() || self.estimate <= 0.0 {
            GUESS
        } else {
            self.estimate
        }
    }

    /// Where an item starts, with `gap` after each one before it.
    fn start_of(&self, item: usize, gap: f32) -> f32 {
        let item = item.min(self.each.len());
        let guess = self.guess();
        let whole = item / BLOCK;
        // In f64, since very long lists add up many small errors.
        let mut sum = 0.0f64;
        for &(known, unknown) in &self.blocks[..whole] {
            sum += f64::from(known) + f64::from(unknown) * f64::from(guess);
        }
        for h in &self.each[whole * BLOCK..item] {
            sum += f64::from(if h.is_nan() { guess } else { *h });
        }
        (sum + item as f64 * f64::from(gap)) as f32
    }

    /// The item at a distance from the start of the first one: the last one that starts at or before it.
    fn item_at(&self, y: f32, gap: f32) -> usize {
        let guess = self.guess();
        let y = f64::from(y);
        let gap = f64::from(gap);
        let mut at = 0.0f64;
        let mut item = 0;
        for &(known, unknown) in &self.blocks {
            let count = BLOCK.min(self.each.len() - item);
            let next =
                at + f64::from(known) + f64::from(unknown) * f64::from(guess) + gap * count as f64;
            if next > y {
                break;
            }
            at = next;
            item += count;
        }
        for h in &self.each[item..] {
            at += f64::from(if h.is_nan() { guess } else { *h }) + gap;
            if at > y {
                break;
            }
            item += 1;
        }
        item.min(self.each.len().saturating_sub(1))
    }
}

impl LazyNode {
    /// Where an item starts, from where the first one does.
    fn start_of(&self, item: usize) -> f32 {
        let mut start = self.heights.start_of(item, self.gap);
        if let Some(away) = self.away.item.filter(|away| (*away as usize) < item) {
            start -= self.height_of(away) + self.gap;
        }
        if let Some((at, height)) = self.away.room
            && at as usize <= item
        {
            start += height + self.gap;
        }
        start
    }

    /// The item at a distance from there: the last one that starts at or before it.
    fn item_at(&self, mut y: f32) -> usize {
        if let Some((at, height)) = self.away.room {
            let end = self.start_of(at as usize);
            if y >= end {
                y -= height + self.gap;
            } else if y >= end - height - self.gap {
                return (at as usize).min(self.heights.each.len().saturating_sub(1));
            }
        }
        if let Some(away) = self.away.item
            && y >= self.heights.start_of(away as usize, self.gap)
        {
            y += self.height_of(away) + self.gap;
        }
        self.heights.item_at(y, self.gap)
    }

    fn height_of(&self, item: u32) -> f32 {
        let height = self.heights.each.get(item as usize).copied();
        let known = height.filter(|height| !height.is_nan());
        known.unwrap_or_else(|| self.heights.guess())
    }

    /// Takes in what is carried now. It isn't what the items do themselves, so the scroll doesn't make up for it.
    fn set_away(&mut self, away: Away) {
        if self.away == away {
            return;
        }
        let start = |lazy: &Self| {
            lazy.anchor
                .map(|anchor| lazy.start_of(anchor.item as usize))
        };
        let before = start(self);
        self.away = away;
        let after = start(self);
        if self.is_renumbered {
            // That was in other places, so nothing can be compared.
            return;
        }
        if let (Some(anchor), Some((before, after))) = (&mut self.anchor, before.zip(after)) {
            anchor.start += after - before;
        }
    }

    /// The first item that is seen between two distances from the start of the first one. It is one whose height is known, if there is any, because
    /// the others move everything below them when they are made. One that exists comes before one that was seen earlier, because between that and
    /// what is on the screen there can be others whose height isn't known. Nothing if no item is above that.
    fn at_top(&self, (top, bottom): (f32, f32)) -> Option<Anchor> {
        let count = self.heights.each.len();
        if count == 0 || top <= 0.0 {
            return None;
        }
        let start_of = |item: usize| self.start_of(item);
        let mut item = self.item_at(top);
        // In the gap after an item, nothing is seen of it anymore.
        if item + 1 < count && start_of(item + 1) - self.gap <= top {
            item += 1;
        }
        let is_away = |item: usize| self.away.item == Some(item as u32);
        let is_known = |item: &usize| !self.heights.each[*item].is_nan() && !is_away(*item);
        let seen = (item..count).take_while(|&other| other == item || start_of(other) < bottom);
        let mut known = seen.filter(is_known);
        let first = known.clone().next();
        let exists = |item: &usize| self.numbers.contains(&(*item as u32));
        if let Some(known) = known.find(exists).or(first) {
            return Some(Anchor {
                item: known as u32,
                start: start_of(known),
                guessed: None,
            });
        }
        let (start, guess) = (start_of(item), self.heights.guess());
        Some(Anchor {
            item: item as u32,
            start,
            guessed: Some((guess, (top - start).clamp(0.0, guess))),
        })
    }

    /// How far what is visible has moved since an item was noted.
    fn moved(&self, anchor: Anchor) -> f32 {
        let by = self.start_of(anchor.item as usize) - anchor.start;
        let height = self.heights.each.get(anchor.item as usize);
        match (anchor.guessed, height) {
            // The same part of it stays above.
            (Some((guess, above)), Some(height)) if !height.is_nan() => {
                by + (above * (height / guess - 1.0)).round()
            }
            _ => by,
        }
    }
}

/// The room that an item takes up, without a whole gap.
fn height_of(node: &Node, gap: f32) -> f32 {
    if node.is_layer() {
        // It takes no room here.
        return 0.0;
    }
    node.rect().height - gap * (1.0 - node.room())
}

fn sum_block(block: &[f32]) -> (f32, u32) {
    block.iter().fold((0.0, 0), |(sum, unknown), h| {
        if h.is_nan() {
            (sum, unknown + 1)
        } else {
            (sum + h, unknown)
        }
    })
}

impl Scene {
    /// Says how many items a container with `lazy` has, or that they are different ones. [`Host::items`] is called in
    /// the next frame.
    ///
    /// Heights that are known stay with the numbers of the items. If some were added or removed somewhere else than at
    /// the end, call [`splice_items`](Self::splice_items) instead.
    pub fn set_items(&mut self, node: NodeId, count: u32) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        self.make_lazy(ix);
        self.drop_items(ix, count..u32::MAX);
        if let Some(lazy) = self.nodes[ix].lazy_mut() {
            let before = lazy.heights.each.len() as u32;
            if before != count {
                lazy.heights.resize(count as usize);
                let least = before.min(count);
                lazy.note_added(least, before - least, count - least);
            }
        }
        self.items_changed(ix);
    }

    /// Says that items were taken out of a container with `lazy`, and others put in their place. Items after them keep
    /// their heights, and what is visible stays where it is.
    pub fn splice_items(&mut self, node: NodeId, at: u32, removed: u32, added: u32) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        self.make_lazy(ix);
        self.drop_items(ix, at..at.saturating_add(removed));
        let (_, visible, _) = self.lazy_view(ix);
        let seen = self.seen_in(ix, visible);
        let Some(lazy) = self.nodes[ix].lazy_mut() else {
            return;
        };
        let anchor = lazy.anchor.or_else(|| lazy.at_top(visible));
        lazy.away = Away::default();
        lazy.is_renumbered = true;
        let count = lazy.heights.each.len();
        let from = (at as usize).min(count);
        let to = from.saturating_add(removed as usize).min(count);
        let unknown = std::iter::repeat_n(f32::NAN, added as usize);
        lazy.heights.each.splice(from..to, unknown);
        lazy.note_added(from as u32, (to - from) as u32, added);
        lazy.heights.sum_up();
        for number in &mut lazy.numbers {
            *number = match *number as usize {
                _ if *number == GONE => GONE,
                at if at >= to => *number - (to - from) as u32 + added,
                at if at >= from => GONE,
                _ => *number,
            };
        }
        let is_lost = anchor.is_some_and(|anchor| (from..to).contains(&(anchor.item as usize)));
        if is_lost && lazy.seen.is_empty() {
            lazy.seen = seen;
        }
        // `learn_heights` moves the scroll as far as the item moved.
        lazy.anchor = anchor.map(|anchor| {
            let item = match anchor.item as usize {
                at if at >= to => anchor.item - (to - from) as u32 + added,
                at if at >= from => from as u32,
                _ => anchor.item,
            };
            Anchor { item, ..anchor }
        });
        // Until the program was asked, some that should be there are missing.
        lazy.range = lazy.range.start..lazy.range.start;
        self.items_changed(ix);
    }

    /// The items that exist and can be seen, except for one that is carried: see [`LazyNode::seen`].
    fn seen_in(&self, ix: u32, (top, bottom): (f32, f32)) -> Vec<(NodeId, f32, f32)> {
        let Some(lazy) = self.nodes[ix].lazy() else {
            return Vec::new();
        };
        let Some(anchor) = lazy.anchor.or_else(|| lazy.at_top((top, bottom))) else {
            return Vec::new();
        };
        let children: Vec<u32> = self.item_nodes(ix).collect();
        if children.len() != lazy.numbers.len() {
            return Vec::new();
        }
        let by = lazy.moved(anchor);
        let items = lazy.numbers.iter().zip(children);
        let items = items.filter(|(item, _)| **item != GONE && lazy.away.item != Some(**item));
        let places = items.map(|(&item, child)| {
            let start = lazy.start_of(item as usize) - by;
            (self.nodes.id(child), start, lazy.height_of(item))
        });
        places
            .filter(|(_, start, height)| *start < bottom && start + height > top)
            .collect()
    }

    /// Finds the items that could be seen, once it is known which the children are now.
    fn find_seen(&mut self, ix: u32) {
        let Some(lazy) = self.nodes[ix].lazy().filter(|lazy| !lazy.seen.is_empty()) else {
            return;
        };
        let children: Vec<u32> = self.item_nodes(ix).collect();
        if children.len() != lazy.numbers.len() {
            return;
        }
        let number = |id: NodeId| {
            let child = self.nodes.find(id)?;
            lazy.number(children.iter().position(|&other| other == child)?)
        };
        let least = lazy.seen.len() / 2 + 1;
        let found = lazy.seen.iter();
        let found: Vec<(u32, f32, f32)> = found
            .filter_map(|&(id, start, height)| Some((number(id)?, start, height)))
            .collect();
        let Some(lazy) = self.nodes[ix].lazy_mut() else {
            return;
        };
        lazy.seen.clear();
        for &(item, _, height) in &found {
            lazy.heights.set(item as usize, height);
        }
        let ways = found.iter();
        let ways: Vec<f32> = ways
            .map(|&(item, start, _)| lazy.start_of(item as usize) - start)
            .collect();
        let same = |way: f32| {
            ways.iter()
                .filter(|other| (**other - way).abs() < 0.5)
                .count()
        };
        if let Some(at) = ways.iter().position(|&way| same(way) >= least) {
            lazy.anchor = Some(Anchor {
                item: found[at].0,
                start: found[at].1,
                guessed: None,
            });
        }
    }

    /// Says which items the children of a container with `lazy` are, in order. A program calls it if that isn't what
    /// [`Host::items`] asked for, or what followed from that by [`splice_items`](Self::splice_items): after items have
    /// changed places, for example. An item that is held is found by its number.
    pub fn name_items(&mut self, node: NodeId, numbers: impl IntoIterator<Item = u32>) {
        let lazy = self.nodes.find(node).map(|ix| &mut self.nodes[ix]);
        if let Some(lazy) = lazy.and_then(|node| node.lazy_mut()) {
            lazy.numbers.clear();
            lazy.numbers.extend(numbers);
        }
    }

    /// The nodes of the items that exist. One that is leaving isn't an item anymore, even if it still takes up room.
    fn item_nodes(&self, ix: u32) -> impl Iterator<Item = u32> + '_ {
        let children = self.nodes.children(ix).iter().copied();
        children.filter(|&child| !self.nodes[child].has(Flags::LEAVING))
    }

    /// Lets items go with their transitions when the program removes them, which it may do only when it is asked for
    /// items again.
    fn drop_items(&mut self, ix: u32, which: Range<u32>) {
        let Some(lazy) = self.nodes[ix].lazy() else {
            return;
        };
        let numbers = lazy.numbers.clone();
        self.unfold_heights(ix, &numbers, &[]);
        if numbers.len() != self.item_nodes(ix).count() {
            return;
        }
        let gone = numbers.iter().zip(self.item_nodes(ix));
        let gone: Vec<NodeId> = gone
            .filter(|(item, _)| which.contains(item))
            .map(|(_, child)| self.nodes.id(child))
            .collect();
        self.motion.dropped.extend(gone);
    }

    fn items_changed(&mut self, ix: u32) {
        self.note_reorder(ix, 0.0);
        if let Some(lazy) = self.nodes[ix].lazy_mut() {
            lazy.stale = true;
            self.list(ix);
            self.lazies_stale = true;
            crate::access::changed(self, ix);
        }
    }

    fn make_lazy(&mut self, ix: u32) {
        let node = &mut self.nodes[ix];
        if node.kind == NodeKind::Column && node.lazy().is_none() {
            node.content = Content::Lazy(Box::new(LazyNode {
                heights: Heights {
                    estimate: f32::NAN,
                    ..Heights::default()
                },
                ..LazyNode::default()
            }));
        }
    }

    pub(crate) fn update_lazy_style(&mut self, ix: u32) {
        let mut lazy = false;
        self.each_value(ix, Group::Content, |prop, value| {
            if prop == PropId::Lazy {
                lazy = yes(value);
            }
        });
        if lazy != self.nodes[ix].lazy().is_some() {
            if lazy {
                self.make_lazy(ix);
                self.items_changed(ix);
            } else {
                self.nodes[ix].content = Content::None;
                self.lists_stale = true;
                self.adjust_layout(ix);
                crate::access::changed(self, ix);
            }
        }
    }

    /// Where a container starts in what its scroll shows, at offset 0, and the visible part of that: from, to.
    fn lazy_view(&self, ix: u32) -> (f32, (f32, f32), Option<u32>) {
        let scale = self.window.scale;
        let base = self.nodes[ix].base_layout();
        let inside = base.border.top.max(0.0) + base.pad.top.max(0.0);
        let Some(scroll) = self.scroll_around(ix, true) else {
            let rect = self.geometry().window_rect(ix, When::Now);
            let top = -(rect.y + inside);
            return (0.0, (top, top + self.window.size.height), None);
        };
        let mut start = inside;
        let mut at = ix;
        while at != scroll {
            start += self.nodes[at].rect().y;
            at = self.nodes[at].parent;
        }
        start -= self.nodes[scroll].layout.border.top.max(0.0);
        let Some(state) = self.nodes[scroll].scroll() else {
            return (start, (0.0, 0.0), None);
        };
        let from = state.pixels(scale).1 as f32 / scale - start;
        (start, (from, from + state.viewport.height), Some(scroll))
    }

    /// Whether a container needs items. One that the program has removed stays as it is until it is gone.
    fn is_lazy(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        node.has(Flags::ATTACHED) && !node.has(Flags::LEAVING) && node.lazy().is_some()
    }

    /// Notes which containers are above everything that is seen. Before layout.
    pub(crate) fn note_passed(&mut self) {
        for at in 0..self.lazies.len() {
            let ix = self.lazies[at];
            let is_passed = self.is_lazy(ix) && self.is_above_held(ix);
            if let Some(lazy) = self.nodes[ix].lazy_mut() {
                lazy.is_passed = is_passed;
            }
        }
    }

    /// Learns the heights of items after layout, and scrolls so that what is visible stays where it is.
    pub(crate) fn learn_heights(&mut self) {
        for at in 0..self.lazies.len() {
            let ix = self.lazies[at];
            if self.is_lazy(ix) {
                self.learn_heights_of(ix);
            }
        }
    }

    /// Finds out which item is carried, and where there is room for one.
    fn note_away(&mut self, ix: u32) {
        let away = self.away_in(ix);
        if let Some(lazy) = self.nodes[ix].lazy_mut()
            && let Some(away) = away
        {
            lazy.set_away(away);
        }
    }

    /// Nothing while it isn't known which items the children are.
    fn away_in(&self, ix: u32) -> Option<Away> {
        let (item, room) = (input::out_of_layout(self), input::room_in(self, ix));
        if item.is_none() && room.is_none() {
            return Some(Away::default());
        }
        let lazy = self.nodes[ix].lazy()?;
        if self.item_nodes(ix).count() != lazy.numbers.len() {
            return None;
        }
        let number = |child: u32| self.number_in(ix, child);
        Some(Away {
            item: item.and_then(number),
            room: room.map(|(room, next)| {
                let before = next.and_then(number).unwrap_or(lazy.count());
                (before, self.nodes[room].layout.min_height.length())
            }),
        })
    }

    /// Which item of a container with `lazy` a child of it is.
    fn number_in(&self, ix: u32, child: u32) -> Option<u32> {
        let lazy = self.nodes[ix].lazy()?;
        let at = self.item_nodes(ix).position(|other| other == child)?;
        lazy.number(at)
    }

    /// Which item of a container with `lazy` a view in it is or is in.
    pub(crate) fn number_around(&self, ix: u32, view: NodeId) -> Option<u32> {
        self.number_in(ix, self.child_around(ix, view)?)
    }

    /// Where in a container with `lazy` some of its items start from its top, and one behind the last would, if `carried`
    /// weren't among them. Nothing for the last place while the last item doesn't exist.
    pub(crate) fn starts_in_lazy(
        &self,
        ix: u32,
        items: &[Option<u32>],
        carried: u32,
    ) -> Option<Vec<Option<f32>>> {
        let lazy = self.nodes[ix].lazy()?;
        let base = self.nodes[ix].base_layout();
        let inside = base.border.top.max(0.0) + base.pad.top.max(0.0);
        let away = self.number_in(ix, carried);
        let start_of = |item: u32| {
            let less = away.filter(|away| *away < item);
            let less = less.map_or(0.0, |away| lazy.height_of(away) + lazy.gap);
            inside + lazy.heights.start_of(item as usize, lazy.gap) - less
        };
        let count = lazy.count();
        let has_last = count == 0 || lazy.numbers.contains(&(count - 1));
        let starts = items
            .iter()
            .map(|&item| self.number_in(ix, item?).map(start_of));
        Some(starts.chain([has_last.then(|| start_of(count))]).collect())
    }

    /// Leaves the right space in a container with `lazy` before the next layout. The end of a scroll comes nearer otherwise
    /// until the one after that, and what is seen with it.
    pub(crate) fn fit_pads(&mut self, ix: u32) {
        let numbers = self.nodes[ix].lazy().map(|lazy| lazy.numbers.len());
        if numbers == Some(self.item_nodes(ix).count()) {
            self.find_seen(ix);
            self.update_pads(ix);
        }
    }

    /// The program is asked for items again, because others have to exist now.
    pub(crate) fn ask_again(&mut self, ix: u32) {
        if let Some(lazy) = self.nodes[ix].lazy_mut() {
            lazy.stale = true;
            self.lazies_stale = true;
        }
    }

    fn learn_heights_of(&mut self, ix: u32) {
        self.note_away(ix);
        self.find_seen(ix);
        let away = input::out_of_layout(self);
        let gap = self.nodes[ix].base_layout().gap;
        let gap = if gap > 0.0 { gap } else { 0.0 };
        let (_, (top, bottom), scroll) = self.lazy_view(ix);
        let mut content = std::mem::take(&mut self.nodes[ix].content);
        let mut shift = 0.0;
        if let Content::Lazy(lazy) = &mut content {
            let above = lazy.folding.iter().filter(|(_, _, above)| *above);
            let above: f32 = above.map(|(_, height, _)| height).sum();
            let visible = (top - above, bottom - above);
            let anchor = lazy.anchor.take().or_else(|| lazy.at_top(visible));
            lazy.seen.clear();
            lazy.is_renumbered = false;
            lazy.gap = gap;
            let mut sum = (0.0, 0u32);
            for (&item, child) in lazy.numbers.iter().zip(self.item_nodes(ix)) {
                if away == Some(child) {
                    // Its box is the one that it had.
                    continue;
                }
                let child = &self.nodes[child];
                let height = height_of(child, gap);
                lazy.heights.set(item as usize, height);
                sum = (sum.0 + height, sum.1 + 1);
            }
            shift = self.folded_by(ix, lazy, anchor.map_or(0, |anchor| anchor.item), gap);
            if lazy.heights.estimate.is_nan() && sum.1 > 0 {
                // Whole, so that replacing one by a real height moves nothing by a part of a pixel.
                lazy.heights.estimate = (sum.0 / sum.1 as f32).round();
            }
            match anchor {
                Some(anchor) if !lazy.is_passed => shift += lazy.moved(anchor),
                _ => shift = 0.0,
            }
        }
        self.nodes[ix].content = content;
        self.update_pads(ix);
        if shift != 0.0
            && let Some(scroll) = scroll
            && let Some(state) = self.nodes[scroll].scroll_mut()
            && !(state.sticks && state.at_end)
        {
            // The content is about to be that much longer, so this isn't too far, unless something around the container is as high as before.
            state.content.height += shift.max(0.0);
            let from = state.offset;
            self.scrolls_ahead.push(scroll);
            self.set_offset(scroll, Point::new(from.x, from.y + shift));
            let now = self.nodes[scroll].scroll().map_or(from, |s| s.offset);
            self.note_reorder(ix, now.y - from.y);
        }
    }

    /// How much longer everything before an item got because of items that are leaving, which count for nothing else.
    fn folded_by(&self, ix: u32, lazy: &mut LazyNode, item: u32, gap: f32) -> f32 {
        if lazy.folding.is_empty() && !self.nodes[ix].has(Flags::HAS_LEAVING) {
            return 0.0;
        }
        let before = std::mem::take(&mut lazy.folding);
        let mut by = 0.0;
        let after_all = lazy
            .numbers
            .last()
            .map_or(0, |&last| last.saturating_add(1));
        let mut numbers = lazy.numbers.iter().copied();
        let mut next = numbers.next().unwrap_or(after_all);
        for &child in self.nodes.children(ix) {
            if motion::is_out_of_layout(self, child) {
                continue;
            }
            let node = &self.nodes[child];
            if !node.has(Flags::LEAVING) {
                next = numbers.next().unwrap_or(after_all);
                continue;
            }
            if node.apart().is_some() {
                // It was one of those that stand alone, so it takes up no room.
                continue;
            }
            let (now, above) = (height_of(node, gap) + gap, next <= item);
            lazy.folding.push((child, now, above));
            let known = before.iter().find(|(other, _, _)| *other == child);
            if above {
                by += now - known.map_or(0.0, |(_, height, _)| *height);
            }
        }
        for (child, height, above) in before {
            if above && !lazy.folding.iter().any(|(other, _, _)| *other == child) {
                by -= height;
            }
        }
        by
    }

    /// Leaves space for the items that don't exist, and puts those that stand alone at their places in it.
    fn update_pads(&mut self, ix: u32) {
        self.note_away(ix);
        let children: Vec<u32> = self.item_nodes(ix).collect();
        let room = input::room_in(self, ix).map(|(room, _)| room);
        let Some(lazy) = self.nodes[ix].lazy_mut() else {
            return;
        };
        let (count, gap) = (lazy.heights.each.len(), lazy.gap);
        let all = lazy.start_of(count);
        let exist = lazy.numbers.iter().zip(&children);
        let (at, room_height) = lazy.away.room.unwrap_or((0, -gap));
        let is_there = exist.clone().any(|(item, _)| lazy.range.contains(item));
        // Room between the items near the visible part is in line with them.
        let is_in_line =
            count == 0 || is_there && (lazy.range.start..=lazy.range.end).contains(&at);
        let pads = if count == 0 {
            (0.0, 0.0)
        } else if !is_there {
            (0.0, (all - gap).max(0.0))
        } else {
            let end = (lazy.range.end as usize).min(count);
            let first = lazy.start_of(lazy.range.start as usize);
            let before = if at == lazy.range.start {
                room_height + gap
            } else {
                0.0
            };
            (first - before, all - lazy.start_of(end))
        };
        // An item that is as high as a part of its container would make both change by the least bit forever.
        let near = |a: f32, b: f32| (a - b).abs() <= mosaic_layout::SLACK;
        let have_changed = !(near(lazy.pads.0, pads.0) && near(lazy.pads.1, pads.1));
        if have_changed {
            lazy.pads = pads;
        }
        let from = lazy.pads.0;
        let place = |item: u32| {
            let is_alone = item != GONE && !lazy.range.contains(&item);
            is_alone.then(|| lazy.start_of(item as usize) - from)
        };
        let room_place =
            (!is_in_line).then(|| lazy.start_of(at as usize) - room_height - gap - from);
        let mut places: Vec<(u32, Option<f32>)> =
            exist.map(|(&item, &child)| (child, place(item))).collect();
        places.extend(room.map(|room| (room, room_place)));
        for (child, place) in places {
            let is_same = match (self.nodes[child].apart(), place) {
                (Some(old), Some(new)) => near(old, new),
                (old, new) => old == new,
            };
            if !is_same {
                self.nodes[child].own().apart = place;
                self.mark_layout(child, true);
                if room == Some(child) {
                    // It isn't in the tree, so nobody else notes that.
                    self.layout.changed_style(child);
                    self.mark_layout(ix, false);
                }
            }
        }
        if have_changed {
            self.adjust_layout(ix);
        }
    }

    /// Asks the program for items that are missing near the visible part.
    pub(crate) fn ask_for_items(&mut self, host: &mut dyn Host) {
        self.lazies_stale = false;
        for ix in self.lazies.clone() {
            if self.is_lazy(ix) {
                self.ask_for_items_of(ix, host);
            }
        }
    }

    fn ask_for_items_of(&mut self, ix: u32, host: &mut dyn Host) {
        self.note_away(ix);
        self.find_seen(ix);
        let (_, (from, to), _) = self.lazy_view(ix);
        let node = self.nodes.id(ix);
        let exists = self.item_nodes(ix).count() as u32;
        let Some(lazy) = self.nodes[ix].lazy_mut() else {
            return;
        };
        let count = lazy.heights.each.len();
        let all = lazy.start_of(count);
        let between = |from: f32, to: f32| -> Range<u32> {
            if count == 0 || to <= 0.0 || from >= all || to <= from {
                return 0..0;
            }
            let first = lazy.item_at(from.max(0.0));
            let last = lazy.item_at(to);
            first as u32..last as u32 + 1
        };
        let visible = between(from, to);
        let covered = visible.is_empty()
            || (lazy.range.start <= visible.start && visible.end <= lazy.range.end);
        let complete = exists >= lazy.numbers.len() as u32;
        if covered && complete && !lazy.stale {
            return;
        }
        let margin = MARGIN.max((to - from) / 2.0);
        let mut range = between(from - margin, to + margin);
        if range.is_empty() && count > 0 && lazy.stale {
            // Nothing is visible, but what exists has to be brought up to date.
            let end = lazy.range.end.min(count as u32);
            range = lazy.range.start.min(end)..end;
        }
        let mut ranges = self.held_items(ix);
        ranges.push(range.clone());
        let ranges = merged(ranges);
        let numbers: Vec<u32> = ranges.iter().cloned().flatten().collect();
        // It has grown if a held one is right beside it.
        let around = ranges.iter().find(|all| all.contains(&range.start));
        let around = around.filter(|_| !range.is_empty());
        let range = around.cloned().unwrap_or(0..0);
        let Some(lazy) = self.nodes[ix].lazy_mut() else {
            return;
        };
        if numbers == lazy.numbers && range == lazy.range && !lazy.stale {
            // The program doesn't have them.
            return;
        }
        lazy.stale = false;
        lazy.range = range;
        lazy.anchor = lazy.anchor.or_else(|| lazy.at_top((from, to)));
        let before = std::mem::replace(&mut lazy.numbers, numbers.clone());
        self.unfold_heights(ix, &before, &numbers);
        let Some(lazy) = self.nodes[ix].lazy_mut() else {
            return;
        };
        let added = std::mem::take(&mut lazy.added);
        // What comes and goes by scrolling does so without transitions.
        let new = self.nodes[ix].has(Flags::FRESH);
        let quiet = std::mem::replace(&mut self.motion.quiet, !new);
        host.items(self, node, &ranges);
        self.motion.quiet = quiet;
        // Their heights are learned after the next layout.
        self.lazies_stale = true;
        if let Some(ix) = self.nodes.find(node) {
            if !new {
                let children: Vec<u32> = self.item_nodes(ix).collect();
                for (item, child) in numbers.into_iter().zip(children) {
                    let node = &mut self.nodes[child];
                    if node.has(Flags::FRESH) && !added.iter().any(|range| range.contains(&item)) {
                        node.set(Flags::SILENT);
                    }
                }
            }
            self.update_pads(ix);
            self.mark_layout(ix, false);
        }
    }

    /// Items that go out of sight while they come, and take up only a part of their room, will have all of it when they
    /// are there again.
    fn unfold_heights(&mut self, ix: u32, before: &[u32], after: &[u32]) {
        let folded: Vec<(u32, f32)> = before
            .iter()
            .zip(self.item_nodes(ix))
            .filter(|(_, child)| self.nodes[*child].room() != 1.0)
            .filter(|(item, _)| after.binary_search(item).is_err())
            .map(|(&item, child)| (item, self.nodes[child].cache.full_size().height))
            .collect();
        if folded.is_empty() {
            return;
        }
        let (_, visible, _) = self.lazy_view(ix);
        if let Some(lazy) = self.nodes[ix].lazy_mut() {
            lazy.anchor = lazy.anchor.or_else(|| lazy.at_top(visible));
            for (item, height) in folded {
                lazy.heights.set(item as usize, height);
            }
        }
    }

    /// The items that must not go away because they are pressed or have the focus, however far away they are.
    fn held_items(&self, ix: u32) -> Vec<Range<u32>> {
        let children: Vec<u32> = self.item_nodes(ix).collect();
        let Some(lazy) = self.nodes[ix].lazy() else {
            return Vec::new();
        };
        if children.len() != lazy.numbers.len() {
            // Which items the children are isn't known.
            return Vec::new();
        }
        let count = lazy.count();
        let held = input::held_children(self, ix)
            .filter_map(|child| lazy.number(children.iter().position(|&other| other == child)?))
            .filter(|&item| item < count)
            // Those next to it are where Tab goes, and arrows with what is carried.
            .map(|item| item.saturating_sub(1)..(item + 2).min(count));
        // Home and End go there.
        let ends = [0..count.min(1), count.saturating_sub(1)..count];
        let ends = ends.into_iter().filter(|_| input::goes_by_keys(self, ix));
        (held.chain(ends))
            .filter(|range| !range.is_empty())
            .collect()
    }

    /// The items of a container with `lazy` near the visible part, which exist. Others exist as long as they are pressed
    /// or have the focus: [`held`](Self::held) has all.
    pub fn items(&self, node: NodeId) -> Option<Range<u32>> {
        let lazy = self.nodes[self.nodes.find(node)?].lazy()?;
        Some(lazy.range.clone())
    }

    /// All items of a container with `lazy` that exist, in the order of its children.
    pub fn held(&self, node: NodeId) -> Vec<Range<u32>> {
        let lazy = self.nodes.find(node).and_then(|ix| self.nodes[ix].lazy());
        lazy.map_or(Vec::new(), LazyNode::ranges)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    #[test]
    fn heights_add_up() {
        let mut random = Random::new(1);
        let mut heights = Heights {
            estimate: f32::NAN,
            ..Heights::default()
        };
        heights.resize(1000);
        assert_eq!(heights.start_of(1000, 0.0), 1000.0 * GUESS);
        heights.estimate = 25.0;
        let mut plain = vec![25.0; 1000];
        for _ in 0..300 {
            let item = random.below(1000) as usize;
            let height = random.below(100) as f32;
            heights.set(item, height);
            plain[item] = height;
            let gap = random.below(3) as f32 * 4.0;
            let to = random.below(1001) as usize;
            let start: f32 = plain[..to].iter().map(|h| h + gap).sum();
            assert_eq!(heights.start_of(to, gap), start);
            let y = random.below(30_000) as f32 + 0.5;
            let found = heights.item_at(y, gap);
            let mut expected = 0;
            let mut end = plain[0] + gap;
            while end <= y && expected < 999 {
                expected += 1;
                end += plain[expected] + gap;
            }
            assert_eq!(found, expected);
        }
        heights.resize(10);
        assert_eq!(heights.blocks.len(), 1);
        assert_eq!(heights.item_at(1e9, 0.0), 9);
    }
}
