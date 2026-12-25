//! The blocks of a `for`: which item has which block, and the few that a lazy column needs.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::iter::successors;
use std::ops::Range;
use std::rc::Rc;

use mosaic_scene::NodeId;

use super::{Runtime, Warning};
use crate::context::Outside;
use crate::instance::Scope;
use crate::plan::{ForPlan, Matching, Quick, ViewPlan};
use crate::value::{hash, room_for, same_key};
use crate::views::{Item, Items, Lazy, NodeView, Place};
use crate::{Trap, Value};

/// For each new key the place of the old one that is the same. The first of several equal ones belongs to the first, and so on. With `asks`,
/// it is also found out whether some of the new ones are equal, unless nothing has changed.
fn pair(old: &[Value], new: &[Value], asks: bool) -> (Vec<Option<usize>>, bool) {
    let same = old.iter().zip(new);
    let same = same.take_while(|(old, new)| same_key(old, new)).count();
    let mut found: Vec<Option<usize>> =
        (0..new.len()).map(|at| (at < same).then_some(at)).collect();
    let mut is_twice = false;
    if same == old.len() && same == new.len() {
        return (found, is_twice);
    }
    // The first place with each hash, and for each place the next one with the same hash.
    let mut first = HashMap::with_capacity_and_hasher(new.len(), Spread::default());
    let mut next = vec![NOWHERE; new.len()];
    for (at, key) in new.iter().enumerate().rev() {
        if let Some(after) = first.insert(hash(key), at as u32) {
            next[at] = after;
            is_twice =
                is_twice || asks && chain(&next, after).any(|other| same_key(&new[other], key));
        }
    }
    for (at, key) in old.iter().enumerate() {
        let Some(start) = first.get_mut(&hash(key)) else {
            continue;
        };
        let mut before = None;
        let place = chain(&next, *start).find(|place| {
            let is_same = same_key(&new[*place], key);
            if !is_same {
                before = Some(*place);
            }
            is_same
        });
        let Some(place) = place else { continue };
        found[place] = Some(at);
        // Nothing else gets it.
        match before {
            Some(before) => next[before] = next[place],
            None => *start = next[place],
        }
    }
    (found, is_twice)
}

/// In place of the next one with the same hash, when there is none.
const NOWHERE: u32 = u32::MAX;

/// The places that follow each other from the first one on.
fn chain(next: &[u32], first: u32) -> impl Iterator<Item = usize> + '_ {
    let at = |place: u32| (place != NOWHERE).then_some(place as usize);
    successors(at(first), move |place| at(next[*place]))
}

/// For numbers as keys that nobody chooses to be slow: hashes and the numbers of nodes.
pub(super) type Spread = BuildHasherDefault<Hashed>;

#[derive(Default)]
pub(super) struct Hashed(u64);

impl Hasher for Hashed {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte) ^ self.0);
        }
    }

    fn write_u32(&mut self, number: u32) {
        self.write_u64(u64::from(number));
    }

    fn write_u64(&mut self, number: u64) {
        let product = u128::from(number) * 0x9e37_79b9_7f4a_7c15;
        self.0 = (product as u64) ^ (product >> 64) as u64;
    }
}

impl Runtime {
    /// Gives names to the parts of a value, in a block without views. False if the pattern doesn't match.
    pub(super) fn bind(
        &mut self,
        pattern: &Matching,
        block: &Rc<Scope>,
        value: Value,
    ) -> Result<bool, Trap> {
        match pattern {
            Matching::Any => Ok(true),
            Matching::Bind(index) => {
                block.cells[*index as usize].value.replace(value);
                Ok(true)
            }
            Matching::Chunk(chunk) => {
                let matches = self.call_chunk(
                    chunk.clone(),
                    Some(block.clone()),
                    &[],
                    &mut [value],
                    &mut Outside::Nothing,
                )?;
                Ok(matches.as_bool())
            }
        }
    }

    /// The items that a `for` goes through.
    pub(super) fn items_of(
        &mut self,
        plan: &ForPlan,
        scope: &Rc<Scope>,
    ) -> Result<Vec<Value>, Trap> {
        let value = self.run_part(&plan.items, Some(scope), None)?;
        if let Some(without_end) = plan.range {
            let ends = value.as_struct();
            if let Value::UInt64(from) = ends[0] {
                let to = ends[1].as_uint64();
                let last = if without_end {
                    to.checked_sub(1)
                } else {
                    Some(to)
                };
                return Ok(
                    last.map_or_else(Vec::new, |last| (from..=last).map(Value::UInt64).collect())
                );
            }
            let (from, to) = (ends[0].as_int(), ends[1].as_int());
            let items = from..if without_end {
                to
            } else {
                to.saturating_add(1)
            };
            let count = usize::try_from(items.end.saturating_sub(items.start)).unwrap_or(0);
            room_for(count, size_of::<Value>()).map_err(|trap| trap.at(plan.span))?;
            return Ok(items.map(Value::Int).collect());
        }
        Ok(match value {
            Value::List(list) => list.iter().collect(),
            Value::Set(set) => set.iter().cloned().collect(),
            Value::Map(map) => map
                .iter()
                .map(|(key, value)| Value::structure([key.clone(), value.clone()]))
                .collect(),
            Value::Str(text) => text.as_str().chars().map(Value::Char).collect(),
            _ => Vec::new(),
        })
    }

    /// The key of each item, or nothing if they go by position.
    fn keys_of(
        &mut self,
        plan: &ForPlan,
        values: &[Value],
        scope: &Rc<Scope>,
    ) -> Result<Vec<Value>, Trap> {
        let Some(key) = &plan.key else {
            return Ok(Vec::new());
        };
        self.note_run(scope, key.at);
        if let (Matching::Bind(name), Quick::Cell { hops: 0, index }) = (&plan.pattern, &key.code)
            && name == index
        {
            return Ok(values.to_vec());
        }
        let scratch = self.new_block(scope, plan.body, scope, &scope.level);
        let mut keys = Vec::with_capacity(values.len());
        for value in values {
            for slot in &scratch.cells {
                slot.seen.set(0);
            }
            self.bind(&plan.pattern, &scratch, value.clone())?;
            keys.push(self.evaluate(&key.code, &scratch)?);
        }
        Ok(keys)
    }

    /// Makes a block for an item.
    fn make_item(
        &mut self,
        plan: &ForPlan,
        (at, key): (usize, Option<&Value>),
        value: Value,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Rc<Scope>, Trap> {
        let block = self.new_block(scope, plan.body, scope, &place.level);
        self.name_item(&block, at, key);
        self.bind(&plan.pattern, &block, value)?;
        self.fill(
            &block,
            &Place {
                root: None,
                ..place.clone()
            },
        )?;
        Ok(block)
    }

    /// Gives a block that stays its item.
    fn give_item(
        &mut self,
        plan: &ForPlan,
        block: &Rc<Scope>,
        value: Value,
        scope: &Rc<Scope>,
    ) -> Result<(), Trap> {
        match &plan.pattern {
            Matching::Any => {}
            Matching::Bind(index) => self.rebind(block, [(*index, value)]),
            Matching::Chunk(_) => {
                let scratch = self.new_block(scope, plan.body, scope, &scope.level);
                self.bind(&plan.pattern, &scratch, value)?;
                let params = scope.plan.blocks[plan.body].params.iter();
                self.rebind(
                    block,
                    params.map(|at| (*at, scratch.cells[*at as usize].value.take())),
                );
            }
        }
        Ok(())
    }

    /// Brings a `for` up to date. The first time, it makes everything.
    pub(super) fn show_items(
        &mut self,
        plan: &ForPlan,
        items: &mut Items,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<(), Trap> {
        let values = self.items_of(plan, scope)?;
        let keys = self.keys_of(plan, &values, scope)?;
        let old_keys = std::mem::replace(&mut items.keys, keys);
        if items.lazy.is_some() {
            return self.show_lazy_items(plan, items, &old_keys, values, scope, place);
        }
        let old = std::mem::take(&mut items.blocks);
        let from = match plan.key {
            Some(_) => self.matches(plan, &old_keys, &items.keys),
            None => (0..values.len())
                .map(|at| (at < old.len()).then_some(at))
                .collect(),
        };
        self.remove_others(&old, &from, place)?;
        let mut blocks = Vec::with_capacity(values.len());
        for (at, (from, value)) in from.iter().zip(&values).enumerate() {
            blocks.push(match from {
                Some(old_at) => old[*old_at].clone(),
                None => {
                    let name = (at, items.keys.get(at));
                    self.make_item(plan, name, value.clone(), scope, place)?
                }
            });
        }
        for ((from, value), block) in from.iter().zip(values).zip(&blocks) {
            if from.is_some() {
                self.give_item(plan, block, value, scope)?;
            }
        }
        let stays = |(at, from): (usize, &Option<usize>)| *from == Some(at);
        if !from.iter().enumerate().all(stays) {
            place.moved.set(true);
        }
        items.blocks = blocks;
        Ok(())
    }

    /// Removes the blocks that no item has.
    fn remove_others(
        &mut self,
        old: &[Rc<Scope>],
        from: &[Option<usize>],
        place: &Place,
    ) -> Result<(), Trap> {
        let mut stays = vec![false; old.len()];
        from.iter().flatten().for_each(|at| stays[*at] = true);
        let gone: Vec<_> = old
            .iter()
            .zip(stays)
            .filter(|(_, stays)| !stays)
            .map(|(block, _)| block.clone())
            .collect();
        if gone.is_empty() {
            return Ok(());
        }
        let gone = Items {
            blocks: gone,
            ..Items::default()
        };
        self.remove_items(&[Item::For(Box::new(gone))], place.window)
    }

    /// For each new key the place of the old one that is the same, and a warning if there are equal ones.
    fn matches(&mut self, plan: &ForPlan, old: &[Value], new: &[Value]) -> Vec<Option<usize>> {
        let (found, is_twice) = pair(old, new, !plan.warned.get());
        if is_twice {
            plan.warned.set(true);
            let message =
                "two items of this `for` have the same key, so what belongs to which may change";
            self.warn(Warning {
                message: message.to_owned(),
                span: plan.span,
            });
        }
        found
    }

    // Lazy columns

    /// Tells the scene which items of a lazy column are others. Those that are there and stay get their new values.
    fn show_lazy_items(
        &mut self,
        plan: &ForPlan,
        items: &mut Items,
        old_keys: &[Value],
        values: Vec<Value>,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<(), Trap> {
        let lazy = items.lazy.as_mut().expect("the column is lazy");
        let (node, old_count, new_count) = (lazy.node, lazy.values.len(), values.len());
        let from = match plan.key {
            Some(_) => {
                let same = |(old, new): &(&Value, &Value)| same_key(old, new);
                let start = old_keys.iter().zip(&items.keys).take_while(same).count();
                let room = old_count.min(new_count) - start;
                let end = old_keys
                    .iter()
                    .rev()
                    .zip(items.keys.iter().rev())
                    .take(room)
                    .take_while(same)
                    .count();
                let (removed, added) = (old_count - start - end, new_count - start - end);
                let from = self.matches(plan, old_keys, &items.keys);
                if removed + added > 0 {
                    self.scene_of(place.window).splice_items(
                        node,
                        start as u32,
                        removed as u32,
                        added as u32,
                    );
                }
                from
            }
            None => {
                if old_count != new_count {
                    self.scene_of(place.window)
                        .set_items(node, new_count as u32);
                }
                (0..new_count)
                    .map(|at| (at < old_count).then_some(at))
                    .collect()
            }
        };
        let mut to = vec![None; old_count];
        for (new, old) in from.iter().enumerate() {
            if let Some(old) = old {
                to[*old] = Some(new);
            }
        }
        let lazy = items.lazy.as_mut().expect("the column is lazy");
        lazy.values = values;
        let places = std::mem::take(&mut lazy.places);
        let blocks = std::mem::take(&mut items.blocks);
        let new: Vec<Option<usize>> = places.iter().map(|at| to[*at]).collect();
        let kept: Vec<Option<usize>> = new
            .iter()
            .enumerate()
            .map(|(at, new)| new.map(|_| at))
            .collect();
        self.remove_others(&blocks, &kept, place)?;
        let mut stay: Vec<(usize, Rc<Scope>)> = new
            .into_iter()
            .zip(blocks)
            .filter_map(|(at, block)| Some((at?, block)))
            .collect();
        stay.sort_by_key(|(at, _)| *at);
        for (at, block) in &stay {
            let value = items.lazy.as_ref().expect("the column is lazy").values[*at].clone();
            self.give_item(plan, block, value, scope)?;
        }
        let lazy = items.lazy.as_mut().expect("the column is lazy");
        (lazy.places, items.blocks) = stay.into_iter().unzip();
        // Some may have changed places, and one that has the focus stays, wherever it is now.
        let places = lazy.places.iter().map(|at| *at as u32);
        self.scene_of(place.window).name_items(node, places);
        place.moved.set(true);
        Ok(())
    }

    /// Makes exactly these items of a lazy column exist.
    pub(super) fn lazy_ranges(
        &mut self,
        view: &Rc<NodeView>,
        ranges: &[Range<u32>],
        window: u32,
    ) -> Result<(), Trap> {
        let Some(node) = view.plan.clone() else {
            return Ok(());
        };
        let [ViewPlan::For(plan)] = &node.children[..] else {
            return Ok(());
        };
        let level = view.level.as_ref().unwrap_or(&view.scope.level).clone();
        let place = Place::inside(&level, window);
        let theme = self.enter_theme(&view.scope, &place);
        let mut children = view.children.take();
        let result = match &mut children[..] {
            [Item::For(items)] if items.lazy.is_some() => {
                self.make_ranges(plan, items, ranges, &view.scope, &place)
            }
            _ => Ok(()),
        };
        self.theme_now = theme;
        if result.is_ok() {
            self.order(window, view.id, &children);
        }
        view.children.replace(children);
        result
    }

    fn make_ranges(
        &mut self,
        plan: &ForPlan,
        items: &mut Items,
        ranges: &[Range<u32>],
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<(), Trap> {
        let lazy = items.lazy.as_mut().expect("the column is lazy");
        let count = lazy.values.len();
        let wanted = |at: &usize| {
            let holds = |range: &Range<u32>| range.contains(&(*at as u32));
            ranges.iter().any(holds)
        };
        let places = std::mem::take(&mut lazy.places);
        let blocks = std::mem::take(&mut items.blocks);
        let kept: Vec<Option<usize>> = places
            .iter()
            .enumerate()
            .map(|(i, at)| wanted(at).then_some(i))
            .collect();
        self.remove_others(&blocks, &kept, place)?;
        let mut old = places
            .into_iter()
            .zip(blocks)
            .filter(|(at, _)| wanted(at))
            .peekable();
        let all = ranges.iter().cloned().flatten().map(|at| at as usize);
        for at in all.take_while(|at| *at < count) {
            let block = match old.next_if(|(place, _)| *place == at) {
                Some((_, block)) => block,
                None => {
                    let value = items.lazy.as_ref().expect("the column is lazy").values[at].clone();
                    let name = (at, items.keys.get(at));
                    self.make_item(plan, name, value, scope, place)?
                }
            };
            items.blocks.push(block);
            items
                .lazy
                .as_mut()
                .expect("the column is lazy")
                .places
                .push(at);
        }
        Ok(())
    }

    /// Starts or ends being lazy, after the property `lazy` of a column has got another value.
    pub(super) fn change_laziness(
        &mut self,
        view: &NodeView,
        plan: &ForPlan,
        window: u32,
    ) -> Result<(), Trap> {
        let is_lazy = self.is_lazy(window, view.id);
        let mut children = view.children.take();
        if let [Item::For(items)] = &mut children[..]
            && items.lazy.is_some() != is_lazy
        {
            if let Some(lazy) = items.lazy.take() {
                let keys = std::mem::take(&mut items.keys);
                items.keys = lazy
                    .places
                    .iter()
                    .filter_map(|at| keys.get(*at).cloned())
                    .collect();
                if plan.key.is_none() {
                    // They go by position, and those before the first one that is there were missing.
                    let gone = std::mem::take(&mut items.blocks);
                    let place = Place::inside(&view.scope.level, window);
                    self.remove_others(&gone, &[], &place)?;
                }
            } else {
                let values = self.items_of(plan, &view.scope)?;
                items.keys = self.keys_of(plan, &values, &view.scope)?;
                self.scene_of(window)
                    .set_items(view.id, values.len() as u32);
                let gone = std::mem::take(&mut items.blocks);
                self.remove_others(&gone, &[], &Place::inside(&view.scope.level, window))?;
                items.lazy = Some(Lazy {
                    values,
                    places: Vec::new(),
                    node: view.id,
                });
            }
            if let Some(ran) = view.scope.ran.get(plan.items.at as usize) {
                ran.due.set(crate::instance::Due::Yes);
            }
        }
        view.children.replace(children);
        Ok(())
    }

    /// The first items of a new lazy column: none, until the scene asks for them.
    pub(super) fn lazy_items(
        &mut self,
        plan: &ForPlan,
        node: NodeId,
        scope: &Rc<Scope>,
        window: u32,
    ) -> Result<Items, Trap> {
        let values = self.items_of(plan, scope)?;
        let keys = self.keys_of(plan, &values, scope)?;
        self.matches(plan, &[], &keys);
        self.scene_of(window).set_items(node, values.len() as u32);
        Ok(Items {
            keys,
            blocks: Vec::new(),
            lazy: Some(Lazy {
                values,
                places: Vec::new(),
                node,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::pair;
    use crate::Value;

    /// The same as [`pair`], in the simplest way.
    fn looked_for(old: &[i64], new: &[i64]) -> (Vec<Option<usize>>, bool) {
        let mut found = vec![None; new.len()];
        for (at, key) in old.iter().enumerate() {
            let place = (0..new.len()).find(|place| new[*place] == *key && found[*place].is_none());
            if let Some(place) = place {
                found[place] = Some(at);
            }
        }
        let is_twice = (1..new.len()).any(|at| new[..at].contains(&new[at]));
        (found, is_twice && old != new)
    }

    #[test]
    fn equal_keys_belong_together() {
        let mut state = 1u64;
        let mut below = |n: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) % n
        };
        for _ in 0..20_000 {
            let kinds = 1 + below(12);
            let mut list = || -> Vec<i64> { (0..below(9)).map(|_| below(kinds) as i64).collect() };
            let (old, new) = (list(), list());
            let values = |list: &[i64]| list.iter().map(|key| Value::Int(*key)).collect::<Vec<_>>();
            let paired = pair(&values(&old), &values(&new), true);
            assert_eq!(paired, looked_for(&old, &new), "{old:?} to {new:?}");
        }
    }
}
