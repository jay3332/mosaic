//! Conditions in a form that selectors and queries can express: one of several lists of facts, all of which hold.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;

use mosaic_abi::Interaction;
use mosaic_ir::style::Widths;

use super::slot::Test;
use super::web::Count;

/// A view by number, with what calls add to it: a call of a component is a view of its own.
pub(crate) type Marker = u32;

/// What a view knows of the others in the one around it.
#[derive(Default)]
pub(crate) struct Beside {
    /// Itself, if it is there once at most. What is said about such a view there is said about this one.
    pub own: Option<Marker>,
    /// Those that are never there together with it.
    pub apart: Vec<Marker>,
}

/// Something about the page, or about an element, that is true or not.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Fact {
    /// The device can hover. Others leave `:hover` on what was tapped last.
    CanHover,
    /// The device asks for dark colors.
    DarkDevice,
    /// The person asked for less motion.
    ReducedMotion,
    /// The width of the window is in this range.
    Window(Widths),
    /// The width of the nearest element with this number that can be asked is in this range.
    Container(Marker, Widths),
    /// The `<html>` element has this attribute.
    Page(String),
    /// The view, or one around it, has this attribute.
    Around(String),
    /// What people do with the view.
    State(Interaction),
    /// The view has this attribute.
    Attribute(&'static str),
    /// A class that the program switches on in the view, because this is true for one of its values.
    Switch(Switch),
    /// This view is directly in it, and all of this is true for that one. `true` if it can be there only once.
    Content(Marker, bool, Nested),
    /// It is directly in this view, for which all of this is true.
    Parent(Marker, Nested),
}

impl Fact {
    /// Whether it is the same everywhere on the page.
    const fn is_global(&self) -> bool {
        matches!(
            self,
            Self::CanHover
                | Self::DarkDevice
                | Self::ReducedMotion
                | Self::Window(_)
                | Self::Page(_)
                | Self::Around(_)
        )
    }
}

/// What a class that the program switches on stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Switch {
    /// The view that has the value. Views that are made of it by a call have it too.
    pub owner: Marker,
    pub what: What,
}

/// What the program looks at to switch a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    /// The value in a slot.
    Slot(u8, Test),
    /// The width that the component was given.
    SelfWidth(Widths),
}

/// Facts about another view. They are often compared, seldom the same and rarely changed, so their hash is there from the beginning.
#[derive(Clone, Debug)]
pub(crate) struct Nested(Rc<(u64, All)>);

impl From<All> for Nested {
    fn from(all: All) -> Self {
        let mut hasher = DefaultHasher::new();
        all.hash(&mut hasher);
        Self(Rc::new((hasher.finish(), all)))
    }
}

impl Deref for Nested {
    type Target = All;

    fn deref(&self) -> &All {
        &self.0.1
    }
}

impl PartialEq for Nested {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || self.0.0 == other.0.0 && self.0.1 == other.0.1
    }
}

impl Eq for Nested {}

impl Hash for Nested {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.0.hash(state);
    }
}

/// A fact, or that it isn't so.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Term {
    pub fact: Fact,
    pub holds: bool,
}

impl Term {
    fn not(&self) -> Self {
        Self {
            fact: self.fact.clone(),
            holds: !self.holds,
        }
    }
}

/// Facts that all have to hold.
pub(crate) type All = Vec<Term>;

/// One of these lists has to hold. None never does, and an empty list always.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct When(pub Vec<All>);

/// A condition can have so many alternatives. A view that shows what it is given has one for each view that it is given somewhere.
const MOST: usize = 4096;

/// The same in a build that people read, and for [`When::not`], which can have many more alternatives than its condition. A build for development still has
/// everything that a component can be given and never is. With all alternatives, sheets of examples would have up to 25 MB there.
const MOST_READABLE: usize = 256;

thread_local! {
    /// How many alternatives a condition can have now.
    static ROOM: Cell<usize> = const { Cell::new(MOST) };
    /// An alternative was left out, because there were too many.
    static LOST: Cell<bool> = const { Cell::new(false) };
}

/// Makes room for as many alternatives as a build has that people read, or as any other has.
pub(crate) fn make_room(is_readable: bool) {
    ROOM.set(if is_readable { MOST_READABLE } else { MOST });
    LOST.set(false);
}

/// Whether a condition isn't right because it has too many alternatives. Says it once.
pub(crate) fn take_lost() -> bool {
    LOST.replace(false)
}

impl When {
    pub const fn never() -> Self {
        Self(Vec::new())
    }

    pub fn always() -> Self {
        Self(vec![Vec::new()])
    }

    pub fn fact(fact: Fact) -> Self {
        Self::always().and_term(&Term { fact, holds: true })
    }

    pub fn is_always(&self) -> bool {
        self.0.iter().any(Vec::is_empty)
    }

    pub const fn is_never(&self) -> bool {
        self.0.is_empty()
    }

    fn and_term(self, term: &Term) -> Self {
        let mut out = Self::never();
        for all in self.0 {
            add_term(all, term, &mut out);
        }
        out
    }

    pub fn and(self, other: &Self) -> Self {
        let mut out = Self::never();
        for right in &other.0 {
            let mut left = self.clone();
            for term in right {
                left = left.and_term(term);
            }
            out = out.or(left);
        }
        out
    }

    pub fn or(mut self, other: Self) -> Self {
        for all in other.0 {
            self.add(all);
        }
        self
    }

    /// Adds an alternative, unless another one says it already.
    fn add(&mut self, all: All) {
        let covers = |a: &All, b: &All| a.iter().all(|term| b.contains(term));
        if self.0.iter().any(|other| covers(other, &all)) {
            return;
        }
        if self.0.len() >= ROOM.get() {
            LOST.set(true);
            return;
        }
        self.0.retain(|other| !covers(&all, other));
        // `a && b || a && !b` is `a`.
        let merged = self.0.iter().enumerate().find_map(|(i, other)| {
            if other.len() != all.len() {
                return None;
            }
            // Exactly one is different, and that one is the opposite.
            let mut different = (0..all.len()).filter(|at| !other.contains(&all[*at]));
            let (at, None) = (different.next()?, different.next()) else {
                return None;
            };
            let is_opposite = |t: &Term| t.holds != all[at].holds && t.fact == all[at].fact;
            other.iter().any(is_opposite).then_some((i, at))
        });
        match merged {
            Some((i, at)) => {
                self.0.remove(i);
                let mut rest = all;
                rest.remove(at);
                self.add(rest);
            }
            None => self.0.push(all),
        }
    }

    /// Whether there is room for the alternatives of another one.
    pub fn can_take(&self, other: &Self) -> bool {
        self.0.len() + other.0.len() <= ROOM.get()
    }

    /// Conditions that all hold exactly when this one doesn't.
    pub fn denials(&self) -> Vec<Self> {
        let deny = |all: &All| Self(all.iter().map(|term| vec![term.not()]).collect());
        self.0.iter().map(deny).collect()
    }

    pub fn not(&self) -> Self {
        let mut out = Self::always();
        for all in &self.0 {
            let mut none = Self::never();
            for term in all {
                none = none.or(Self::always().and_term(&term.not()));
            }
            out = out.and(&none);
            if out.0.len() > MOST_READABLE {
                LOST.set(true);
                out.0.truncate(MOST_READABLE);
            }
        }
        out
    }

    /// The same as the view around sees it. `count` says how often this view is in it. `None` if the one around would have to ask for its own width,
    /// which `asks_itself` tells. `has_theme` says that this view can have another theme than the one around.
    pub fn seen_around(
        &self,
        this: Marker,
        count: Count,
        has_theme: bool,
        asks_itself: &dyn Fn(Marker) -> bool,
    ) -> Option<Self> {
        let mut out = Self::never();
        for all in &self.0 {
            let (mut around, inside) = split(all, has_theme);
            if around
                .iter()
                .any(|t| matches!(t.fact, Fact::Container(c, _) if asks_itself(c)))
            {
                return None;
            }
            if depth(&inside) > DEEPEST {
                continue;
            }
            if count != Count::One || !inside.is_empty() {
                around.push(Term {
                    fact: Fact::Content(this, count != Count::Many, inside.into()),
                    holds: true,
                });
            }
            out.add(around);
        }
        Some(out)
    }

    /// The same as a view sees it that is in this one, next to those `beside` it. `has_theme` says that it can have another theme.
    pub fn seen_inside(&self, this: Marker, beside: &Beside, has_theme: bool) -> Self {
        let mut out = Self::never();
        for all in &self.0 {
            let (mut around, inside) = split(all, has_theme);
            let (mut rest, mut own) = (All::new(), Self::always());
            for term in inside {
                match &term.fact {
                    Fact::Content(id, true, all) if beside.own == Some(*id) => {
                        let all = Self(vec![all.to_vec()]);
                        own = own.and(&if term.holds { all } else { all.not() });
                    }
                    Fact::Content(id, ..) if beside.apart.contains(id) => {
                        if term.holds {
                            own = Self::never();
                        }
                    }
                    _ => rest.push(term),
                }
            }
            around.push(Term {
                fact: Fact::Parent(this, rest.into()),
                holds: true,
            });
            out = out.or(Self(vec![around]).and(&own));
        }
        out
    }

    /// Without what can't be: two views in one that are never there together. `are_apart` says so of two views in the first one. `this` is the view that the
    /// conditions are about.
    pub fn possible(&self, this: Marker, are_apart: &AreApart<'_>) -> Self {
        let lists = self.0.iter();
        lists
            .filter_map(|all| possible(all, this, are_apart))
            .fold(Self::never(), |out, all| out.or(Self(vec![all])))
    }

    pub fn facts(&self) -> impl Iterator<Item = &Fact> {
        self.0.iter().flatten().map(|term| &term.fact)
    }
}

/// Whether the last two views are never in the first one together.
pub(crate) type AreApart<'a> = dyn Fn(Marker, Marker, Marker) -> bool + 'a;

/// A list as it is for [`When::possible`]. `None` if it never holds.
fn possible(all: &All, this: Marker, are_apart: &AreApart<'_>) -> Option<All> {
    let there: Vec<Marker> = all
        .iter()
        .filter_map(|term| match term.fact {
            Fact::Content(id, ..) if term.holds => Some(id),
            _ => None,
        })
        .collect();
    let is_out = |id: Marker| there.iter().any(|other| are_apart(this, id, *other));
    let mut out = All::with_capacity(all.len());
    for term in all {
        let within = |id: Marker, all: &All| possible(all, id, are_apart).map(Nested::from);
        let fact = match &term.fact {
            Fact::Content(id, ..) if is_out(*id) => None,
            Fact::Content(id, once, all) => {
                within(*id, all).map(|all| Fact::Content(*id, *once, all))
            }
            Fact::Parent(id, all) => within(*id, all).map(|all| Fact::Parent(*id, all)),
            other => Some(other.clone()),
        };
        let holds = term.holds;
        match fact {
            Some(fact) => out.push(Term { fact, holds }),
            // What can't be isn't so.
            None if holds => return None,
            None => {}
        }
    }
    Some(out)
}

/// The same without saying of a view that is there at most once that it isn't like something: it is missing, or it is there and something of that isn't so.
/// `:has` can't be in itself, so a selector can only say such a thing of what has nothing more inside.
pub(crate) fn unfolded(all: &All) -> When {
    let each = |when: &When, fact: &dyn Fn(Nested) -> Fact| {
        let one = |all: &All| When::fact(fact(all.clone().into()));
        when.0.iter().map(one).fold(When::never(), When::or)
    };
    let mut out = When::always();
    for term in all {
        let part = match (&term.fact, term.holds) {
            (Fact::Content(id, once, inside), true) => {
                each(&unfolded(inside), &|all| Fact::Content(*id, *once, all))
            }
            (Fact::Parent(id, around), true) => {
                each(&unfolded(around), &|all| Fact::Parent(*id, all))
            }
            (Fact::Content(id, true, inside), false) if !inside.is_empty() => {
                let missing = Fact::Content(*id, true, All::new().into());
                let not = When(vec![inside.to_vec()]).not();
                let not = not.0.iter().map(unfolded).fold(When::never(), When::or);
                let there = each(&not, &|all| Fact::Content(*id, true, all));
                When::fact(missing).not().or(there)
            }
            _ => When::always().and_term(term),
        };
        out = out.and(&part);
    }
    out
}

/// Views further inside than this don't change what is said about the content.
const DEEPEST: usize = 6;

fn depth(all: &All) -> usize {
    let deeper = |term: &Term| match &term.fact {
        Fact::Content(.., all) => 1 + depth(all),
        _ => 0,
    };
    all.iter().map(deeper).max().unwrap_or(0)
}

/// What is the same for a view and the one around it, and what isn't.
fn split(all: &All, has_theme: bool) -> (All, All) {
    all.iter().cloned().partition(|term| match term.fact {
        Fact::Container(..) => true,
        Fact::Around(_) => !has_theme,
        _ => term.fact.is_global(),
    })
}

/// More sets of conditions than this aren't looked at.
const MOST_SETS: usize = 1500;

/// Whether there are more sets than [`sets`] has found.
pub(crate) const fn is_cut(sets: &[Set]) -> bool {
    sets.len() >= MOST_SETS
}

/// Whether so many conditions can have more sets than [`sets`] looks for.
pub(crate) const fn may_be_cut(conditions: usize) -> bool {
    conditions > MOST_SETS.ilog2() as usize
}

/// Conditions that hold together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Set {
    /// Their numbers, in order.
    pub on: Vec<usize>,
    /// Some of them. When these hold, all do.
    pub from: Vec<usize>,
}

/// The sets of conditions that can hold together, each with all others that then hold too, the empty one first. What can be true while the program runs is
/// one of them. `is_next` says whether a condition matters for some that hold. Those for which it doesn't are left out.
///
/// This looks for one way in which conditions can hold, and never writes down all of them: with a few conditions of fifty alternatives each those are
/// millions.
pub(crate) fn sets(whens: &[When], is_next: &dyn Fn(&[usize], usize) -> bool) -> Vec<Set> {
    sets_to_see(whens, is_next, &|_, _| false)
}

/// The same without what can't be seen: `is_hidden(on, i)` says of a condition in a set that others in it hide what it does. Such a one is left out, and sets
/// that are the same then are there once. When it holds all the same, the set is still the right one.
pub(crate) fn sets_to_see(
    whens: &[When],
    is_next: &dyn Fn(&[usize], usize) -> bool,
    is_hidden: &dyn Fn(&[usize], usize) -> bool,
) -> Vec<Set> {
    let nots: Vec<Vec<When>> = whens.iter().map(When::denials).collect();
    // What two of them say about each other answers most questions about more of them.
    let about = |ask: &dyn Fn(usize, usize) -> bool| -> Vec<Vec<bool>> {
        let row = |i: usize| (0..whens.len()).map(|j| i != j && ask(i, j)).collect();
        (0..whens.len()).map(row).collect()
    };
    let excludes = about(&|i, j| !can_meet([&whens[i], &whens[j]]));
    let implies = about(&|i, j| !can_meet([&whens[i]].into_iter().chain(&nots[j])));
    let mut all = vec![Set::default()];
    // One way for each.
    let mut ways = vec![All::new()];
    let mut seen: HashSet<Vec<usize>> = HashSet::new();
    // Each set is reached in the order of its conditions and in many others.
    let mut tried: HashSet<Vec<usize>> = HashSet::new();
    let mut done = 0;
    while done < all.len() {
        for i in 0..whens.len() {
            // The rest would only be looked at to be left out, and there are more than a million ways to combine 20 conditions.
            if all.len() == MOST_SETS {
                return all;
            }
            let Set { on, from } = &all[done];
            if on.contains(&i) || !on.is_empty() && !is_next(on, i) {
                continue;
            }
            let mut on = on.clone();
            on.insert(on.partition_point(|j| *j < i), i);
            if on.iter().any(|j| excludes[i][*j]) || !tried.insert(on.clone()) {
                continue;
            }
            let from: Vec<usize> = from.iter().copied().chain([i]).collect();
            // What is in the set is seen, so a way that needs something hidden isn't needed.
            if from.iter().any(|j| is_hidden(&on, *j)) {
                continue;
            }
            let hold = || from.iter().map(|i| &whens[*i]);
            let Some(way) = way_from(&ways[done], [&whens[i]], hold()) else {
                continue;
            };
            let mut open: Vec<usize> = (0..whens.len()).filter(|j| !on.contains(j)).collect();
            while let Some(at) = open.iter().position(|j| is_next(&on, *j)) {
                let j = open.remove(at);
                if on.iter().any(|i| implies[*i][j])
                    || way_from(&way, &nots[j], hold().chain(&nots[j])).is_none()
                {
                    on.push(j);
                }
            }
            on.sort_unstable();
            // Only now: something that is hidden can still make something else hold.
            let on: Vec<usize> = on.iter().copied().filter(|j| !is_hidden(&on, *j)).collect();
            if from.iter().all(|j| on.contains(j)) && seen.insert(on.clone()) {
                all.push(Set { on, from });
                ways.push(way);
            }
        }
        done += 1;
    }
    all
}

/// For each choice of these conditions, as bits, whether they can hold together.
pub(crate) fn choices(whens: &[When]) -> Vec<bool> {
    let mut ways = vec![Some(All::new())];
    for (i, when) in whens.iter().enumerate() {
        // Each has one condition more than an earlier one.
        for row in 0..ways.len() {
            let on = (0..i).filter(|j| row >> j & 1 == 1).chain([i]);
            let hold = on.map(|j| &whens[j]);
            let way = ways[row].as_ref();
            ways.push(way.and_then(|way| way_from(way, [when], hold)));
        }
    }
    ways.iter().map(Option::is_some).collect()
}

/// Whether all of these can be true at once.
pub(crate) fn can_meet<'a>(whens: impl IntoIterator<Item = &'a When>) -> bool {
    way(All::new(), whens).is_some()
}

/// A way in which `all` can hold. Looks first for one that goes on from a known way, to which only `more` is new.
fn way_from<'a>(
    known: &All,
    more: impl IntoIterator<Item = &'a When>,
    all: impl IntoIterator<Item = &'a When>,
) -> Option<All> {
    way(known.clone(), more).or_else(|| way(All::new(), all))
}

/// After so many steps, a search gives up.
const MOST_STEPS: usize = 2000;

/// One way in which all of these are true at once, together with what is known already: facts that make each of them true. If it takes too long to find out,
/// this is what was found until then. Whoever asks then looks at a state that there may never be, which costs a rule and breaks nothing.
fn way<'a>(known: All, whens: impl IntoIterator<Item = &'a When>) -> Option<All> {
    let left: Vec<Vec<&All>> = whens.into_iter().map(|w| w.0.iter().collect()).collect();
    meet(known, left, &mut { MOST_STEPS })
}

/// A way in which one of the lists in each of `left` is true together with `all`.
fn meet(mut all: All, mut left: Vec<Vec<&All>>, steps: &mut usize) -> Option<All> {
    loop {
        // What is true already asks for nothing more. What can't be true any more isn't tried again further down.
        left.retain(|ways| {
            let is_true = |way: &&All| way.iter().all(|term| says(&all, term));
            !ways.iter().any(is_true)
        });
        for ways in &mut left {
            ways.retain(|way| fits(&all, way));
        }
        // Where only one way is left there is nothing to try.
        let (sure, open): (Vec<_>, Vec<_>) = left.into_iter().partition(|ways| ways.len() < 2);
        left = open;
        if sure.is_empty() {
            break;
        }
        let mut lists = vec![all];
        for ways in sure {
            let way = ways.first()?;
            lists = lists.iter().flat_map(|all| with_all(all, way)).collect();
        }
        if lists.len() > 1 {
            return lists
                .into_iter()
                .find_map(|all| meet(all, left.clone(), steps));
        }
        all = lists.pop()?;
    }
    // The fewest ways first, so that a contradiction is found early.
    let Some(at) = (0..left.len()).min_by_key(|at| left[*at].len()) else {
        return Some(all);
    };
    let ways = left.swap_remove(at);
    for way in ways {
        let Some(rest) = steps.checked_sub(1) else {
            return Some(all);
        };
        *steps = rest;
        for more in with_all(&all, way) {
            if let Some(found) = meet(more, left.clone(), steps) {
                return Some(found);
            }
        }
    }
    None
}

/// Whether these can be true together with those.
fn fits(all: &All, more: &All) -> bool {
    match more.as_slice() {
        [] => true,
        [term] if is_plain(term) => !is_against(all, term),
        _ => !with_all(all, more).is_empty(),
    }
}

/// All of these and all of those, which is several lists for a range of widths that isn't so, and none if they contradict each other.
fn with_all(all: &All, more: &All) -> Vec<All> {
    let mut lists = vec![all.clone()];
    for term in more {
        if is_plain(term) {
            lists.retain(|all| !is_against(all, term));
            for all in &mut lists {
                if !all.contains(term) {
                    all.push(term.clone());
                }
            }
            continue;
        }
        let mut next = When::never();
        for all in lists {
            if !says(&all, &term.not()) {
                add_term(all, term, &mut next);
            }
        }
        lists = next.0;
    }
    lists
}

/// Whether a fact can be added to others as it is, instead of being joined with one of them.
const fn is_plain(term: &Term) -> bool {
    match term.fact {
        Fact::Window(_) | Fact::Container(..) => false,
        Fact::Parent(..) => !term.holds,
        _ => true,
    }
}

thread_local! {
    /// What [`can_be_one`] has found out.
    static KNOWN: RefCell<HashMap<Vec<(bool, Nested)>, bool>> = RefCell::default();
}

/// More answers than this aren't kept.
const MOST_KNOWN: usize = 20_000;

/// Whether all of this can be true of one view: the facts of some lists, and not all of those of others.
///
/// The answer is kept. The same few lists are compared again and again, each time with everything inside of them, so without that the time grows with a power
/// of how deep the views are in each other.
fn can_be_one(mut said: Vec<(bool, Nested)>) -> bool {
    said.sort_unstable_by_key(|(holds, inside)| (*holds, inside.0.0));
    said.dedup();
    if let Some(known) = KNOWN.with_borrow(|known| known.get(&said).copied()) {
        return known;
    }
    let one = |(holds, inside): &(bool, Nested)| {
        if *holds {
            When(vec![inside.to_vec()])
        } else {
            When(inside.iter().map(|term| vec![term.not()]).collect())
        }
    };
    let whens: Vec<When> = said.iter().map(one).collect();
    let can_be = can_meet(&whens);
    KNOWN.with_borrow_mut(|known| {
        if known.len() == MOST_KNOWN {
            known.clear();
        }
        known.insert(said, can_be);
    });
    can_be
}

/// Whether a plain fact can't be true together with these.
fn is_against(all: &All, term: &Term) -> bool {
    if let Fact::Content(_, true, inside) | Fact::Parent(_, inside) = &term.fact {
        // A view that is there once at most, or the one around: everything that is said about it is about the same one.
        let about = |t: &Term| match (&t.fact, &term.fact) {
            (Fact::Content(one, _, inside), Fact::Content(other, ..))
            | (Fact::Parent(one, inside), Fact::Parent(other, _))
                if one == other =>
            {
                Some((t.holds, inside.clone()))
            }
            _ => None,
        };
        let mut said: Vec<(bool, Nested)> = all.iter().filter_map(about).collect();
        said.push((term.holds, inside.clone()));
        return said.iter().any(|(holds, _)| *holds) && !can_be_one(said);
    }
    let is_not = |t: &Term| t.holds != term.holds && t.fact == term.fact;
    all.iter().any(is_not) || excluded(all, term)
}

/// Whether something is true whenever all of this is.
fn says(all: &All, term: &Term) -> bool {
    let is_in = |a: &Widths, b: &Widths| a.from >= b.from && a.below <= b.below;
    all.iter().any(|t| match (&t.fact, &term.fact) {
        _ if t.holds != term.holds => false,
        (Fact::Window(a), Fact::Window(b)) => is_in(a, b),
        (Fact::Container(one, a), Fact::Container(other, b)) => one == other && is_in(a, b),
        (Fact::Parent(one, a), Fact::Parent(other, b)) if t.holds => {
            one == other && b.iter().all(|term| says(a, term))
        }
        (one, other) => one == other,
    })
}

/// The part that two ranges have in common.
fn both(a: Widths, b: Widths) -> Widths {
    Widths {
        from: a.from.max(b.from),
        below: a.below.min(b.below),
    }
}

/// Adds one more fact to a list, which gives none, one or two lists.
fn add_term(mut all: All, term: &Term, out: &mut When) {
    // Ranges are always positive, and there is one at most.
    if let Fact::Window(range) | Fact::Container(_, range) = term.fact {
        let same = |fact: &Fact| match (fact, &term.fact) {
            (Fact::Window(_), Fact::Window(_)) => true,
            (Fact::Container(a, _), Fact::Container(b, _)) => a == b,
            _ => false,
        };
        let old = all
            .iter()
            .position(|t| same(&t.fact))
            .map(|i| all.remove(i));
        let old = match old {
            Some(Term {
                fact: Fact::Window(range) | Fact::Container(_, range),
                ..
            }) => range,
            _ => EVERYTHING,
        };
        let ranges = if term.holds {
            vec![range]
        } else {
            let (from, below) = (f32::NEG_INFINITY, f32::INFINITY);
            let (before, after) = (range.from, range.below);
            vec![
                Widths {
                    from,
                    below: before,
                },
                Widths { from: after, below },
            ]
        };
        for new in ranges {
            let range = both(old, new);
            if range.is_empty() {
                continue;
            }
            let mut all = all.clone();
            if range != EVERYTHING {
                all.push(Term {
                    fact: match term.fact {
                        Fact::Container(name, _) => Fact::Container(name, range),
                        _ => Fact::Window(range),
                    },
                    holds: true,
                });
            }
            out.add(all);
        }
        return;
    }
    if let (Fact::Parent(id, more), true) = (&term.fact, term.holds) {
        // A view is in one other only, for which all of it is true. That it isn't in some says nothing about the one that it is in.
        let is_parent = |t: &Term| t.holds && matches!(t.fact, Fact::Parent(..));
        let mut ways = When(vec![more.to_vec()]);
        if let Some(old) = all.iter().position(is_parent).map(|i| all.remove(i)) {
            match old.fact {
                Fact::Parent(old_id, old) if old_id == *id => {
                    ways = When(vec![old.to_vec()]).and(&ways);
                }
                _ => return,
            }
        }
        for inside in ways.0 {
            let parent = Term {
                fact: Fact::Parent(*id, inside.into()),
                holds: true,
            };
            if !is_against(&all, &parent) {
                let mut all = all.clone();
                all.push(parent);
                out.add(all);
            }
        }
        return;
    }
    if let Fact::Content(id, true, _) = term.fact
        && let Some(both) = in_one_child(&mut all, id, term)
    {
        for inside in both.0 {
            let mut all = all.clone();
            all.push(Term {
                fact: Fact::Content(id, true, inside.into()),
                holds: true,
            });
            out.add(all);
        }
        return;
    }
    match all.iter().find(|t| t.fact == term.fact) {
        Some(t) if t.holds != term.holds => {}
        Some(_) => out.add(all),
        None if is_against(&all, term) => {}
        None => {
            all.push(term.clone());
            out.add(all);
        }
    }
}

/// Everything that is said about a view that is there once at most, together with one more term, if any of it says that it is there. Takes the terms
/// out of the list. A selector can't say of an element inside that it has something in it and also hasn't, so this has to be as short as possible.
fn in_one_child(all: &mut All, id: Marker, term: &Term) -> Option<When> {
    let is_about = |t: &Term| matches!(t.fact, Fact::Content(other, ..) if other == id);
    if !term.holds && !all.iter().any(|t| t.holds && is_about(t)) {
        return None;
    }
    let (about, rest): (All, All) = std::mem::take(all).into_iter().partition(is_about);
    *all = rest;
    let mut out = When::always();
    for Term { fact, holds } in about.into_iter().chain([term.clone()]) {
        if let Fact::Content(_, _, inside) = fact {
            let inside = When(vec![inside.to_vec()]);
            out = out.and(&if holds { inside } else { inside.not() });
        }
    }
    Some(out)
}

/// Whether a class can't be on because another one for the same value is.
fn excluded(all: &All, term: &Term) -> bool {
    let Fact::Switch(Switch {
        owner,
        what: What::Slot(slot, test),
    }) = &term.fact
    else {
        return false;
    };
    let excludes = |t: &Term| match &t.fact {
        Fact::Switch(Switch {
            owner: other_owner,
            what: What::Slot(other, other_test),
        }) => t.holds && (other_owner, other) == (owner, slot) && other_test.excludes(*test),
        _ => false,
    };
    term.holds && all.iter().any(excludes)
}

const EVERYTHING: Widths = Widths {
    from: f32::NEG_INFINITY,
    below: f32::INFINITY,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn state(what: Interaction) -> When {
        When::fact(Fact::State(what))
    }

    fn window(from: f32, below: f32) -> When {
        When::fact(Fact::Window(Widths { from, below }))
    }

    #[test]
    fn combines() {
        let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
        assert!(hovered.clone().and(&hovered.not()).is_never());
        assert!(hovered.clone().or(hovered.not()).is_always());
        assert_eq!(hovered.not().not(), hovered);
        assert_eq!(hovered.clone().and(&When::always()), hovered);
        assert!(hovered.clone().and(&When::never()).is_never());
        // The first covers the second.
        assert_eq!(hovered.clone().or(hovered.clone().and(&pressed)), hovered);
        let neither = hovered.clone().or(pressed.clone()).not();
        assert_eq!(neither, hovered.not().and(&pressed.not()));
        assert_eq!(hovered.clone().and(&pressed).not().0.len(), 2);
    }

    /// Whether it can only hold while the other one does. `false` if that can't be seen.
    fn is_within(when: &When, other: &When) -> bool {
        let covers = |all: &All, more: &All| more.iter().all(|term| says(all, term));
        when.0
            .iter()
            .all(|all| other.0.iter().any(|more| covers(all, more)))
    }

    /// The same as `sets`, with every way written down. This is how it was done before.
    fn together(
        whens: &[When],
        is_next: &dyn Fn(&[usize], usize) -> bool,
    ) -> Vec<(Vec<usize>, When)> {
        let mut all: Vec<(Vec<usize>, When)> = vec![(Vec::new(), When::always())];
        let mut seen: HashSet<Vec<usize>> = HashSet::new();
        let mut done = 0;
        while done < all.len() {
            let (on, when) = all[done].clone();
            for i in (0..whens.len()).filter(|i| !on.contains(i)) {
                if !on.is_empty() && !is_next(&on, i) {
                    continue;
                }
                let both = when.clone().and(&whens[i]);
                if both.is_never() {
                    continue;
                }
                let mut next = on.clone();
                next.push(i);
                while let Some(more) = (0..whens.len()).find(|j| {
                    !next.contains(j) && is_next(&next, *j) && is_within(&both, &whens[*j])
                }) {
                    next.push(more);
                }
                next.sort_unstable();
                if seen.insert(next.clone()) {
                    all.push((next, both));
                }
            }
            done += 1;
        }
        all
    }

    #[test]
    fn sets_are_found_in_two_ways() {
        const INF: f32 = f32::INFINITY;
        let slot = |tag| {
            let what = What::Slot(0, Test::Tag(tag));
            When::fact(Fact::Switch(Switch { owner: 1, what }))
        };
        let child = |id| When::fact(Fact::Content(id, false, All::new().into()));
        let hovered = state(Interaction::Hovered);
        let all = [
            hovered.clone(),
            hovered.not().and(&slot(1)),
            slot(2).or(child(5)),
            slot(1).or(slot(2)),
            window(-INF, 600.0),
            window(500.0, 900.0).or(child(5).and(&hovered)),
            child(5).not().and(&window(900.0, INF).or(slot(2))),
            child(6).or(child(5)),
        ];
        // Every choice of these.
        for choice in 0..1 << all.len() {
            let whens: Vec<When> = (0..all.len())
                .filter(|i| choice >> i & 1 == 1)
                .map(|i| all[i].clone())
                .collect();
            // All, and only those that are next to each other.
            let next = |on: &[usize], i: usize| on.iter().any(|j| j.abs_diff(i) < 2);
            for is_next in [
                &|_: &[usize], _| true,
                &next as &dyn Fn(&[usize], usize) -> bool,
            ] {
                let found = sets(&whens, is_next).into_iter().map(|set| {
                    let from = set.from.iter();
                    let when = from.fold(When::always(), |when, i| when.and(&whens[*i]));
                    (set.on, when)
                });
                let found: Vec<(Vec<usize>, When)> = found.collect();
                assert_eq!(found, together(&whens, is_next), "{whens:#?}");
            }
            // Each changes some of three things, and later ones win.
            let changes = |i: usize| [0b001_u32, 0b110, 0b010, 0b011, 0b100][i % 5];
            let is_hidden = |on: &[usize], i: usize| {
                let later = on.iter().filter(|j| **j > i);
                changes(i) & !later.fold(0, |all, j| all | changes(*j)) == 0
            };
            let seen = sets(&whens, &|_, _| true).into_iter().map(|set| {
                let on = set.on.iter().copied();
                on.filter(|i| !is_hidden(&set.on, *i)).collect()
            });
            let seen: BTreeSet<Vec<usize>> = seen.collect();
            let found = sets_to_see(&whens, &|_, _| true, &is_hidden);
            assert!(
                found
                    .iter()
                    .all(|set| set.from.iter().all(|i| set.on.contains(i)))
            );
            let found: Vec<Vec<usize>> = found.into_iter().map(|set| set.on).collect();
            assert_eq!(found.len(), seen.len(), "{whens:#?}");
            assert_eq!(BTreeSet::from_iter(found), seen, "{whens:#?}");
            for set in 0..1_usize << whens.len() {
                let on = || (0..whens.len()).filter(|i| set >> i & 1 == 1);
                let both = on().fold(When::always(), |both, i| both.and(&whens[i]));
                assert_eq!(can_meet(on().map(|i| &whens[i])), !both.is_never());
                assert_eq!(choices(&whens)[set], !both.is_never());
            }
        }
    }

    #[test]
    fn many_ways_are_not_written_down() {
        // Six conditions with forty ways each, which are four thousand million together.
        let some = |from: u32| {
            let children = (from..from + 40).map(|id| Fact::Content(id, false, All::new().into()));
            children.fold(When::never(), |when, fact| when.or(When::fact(fact)))
        };
        let whens: Vec<When> = (0..6).map(|i| some(100 * i)).collect();
        let start = std::time::Instant::now();
        assert_eq!(sets(&whens, &|_, _| true).len(), 64);
        let nothing = whens[0].not();
        assert!(!can_meet(whens.iter().chain([&nothing])));
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    #[test]
    fn ranges_meet() {
        const INF: f32 = f32::INFINITY;
        let (small, large) = (window(-INF, 600.0), window(1200.0, INF));
        assert!(small.clone().and(&large).is_never());
        assert_eq!(small.not(), window(600.0, INF));
        assert_eq!(small.not().and(&large.not()), window(600.0, 1200.0));
        assert_eq!(small.clone().or(large.clone()).not(), window(600.0, 1200.0));
        assert!(small.clone().or(small.not()).0.len() == 2);
        assert!(window(5.0, 5.0).is_never());
    }

    #[test]
    fn some_conditions_hold_together() {
        let window = |below| {
            let from = f32::NEG_INFINITY;
            When::fact(Fact::Window(Widths { from, below }))
        };
        let state = |state| When::fact(Fact::State(state));
        let hovered = state(Interaction::Hovered);
        let sets = |whens: &[When], is_next: &dyn Fn(&[usize], usize) -> bool| {
            let sets = together(whens, is_next).into_iter();
            sets.map(|(on, _)| on).collect::<Vec<_>>()
        };
        // What is narrower than 200 is also narrower than 500.
        let whens = [window(500.0), window(200.0), hovered.clone()];
        assert_eq!(
            sets(&whens, &|_, _| true),
            [&[][..], &[0], &[0, 1], &[2], &[0, 2], &[0, 1, 2]]
        );
        // Being hovered has nothing to do with the others.
        let apart = sets(&whens, &|on, i| (i == 2) == on.contains(&2));
        assert_eq!(apart, [&[][..], &[0], &[0, 1], &[2]]);
        assert_eq!(
            sets(&[hovered.clone(), hovered.not()], &|_, _| true),
            [&[][..], &[0], &[1]]
        );
        // Each follows from the next one, so there are few sets and not 2^40.
        let many: Vec<When> = (0..40).map(|i| window(900.0 - i as f32)).collect();
        assert_eq!(together(&many, &|_, _| true).len(), 41);
    }

    #[test]
    fn views_see_each_other() {
        let hovered = When::fact(Fact::CanHover).and(&state(Interaction::Hovered));
        let small = window(0.0, 600.0);
        let of = |fact| Term { fact, holds: true };
        let inner = vec![of(Fact::State(Interaction::Hovered))];
        // What is true everywhere stays outside.
        let nothing = |_| false;
        let seen = hovered
            .and(&small)
            .seen_around(7, Count::One, false, &nothing);
        let expected = [
            Fact::CanHover,
            Fact::Window(Widths {
                from: 0.0,
                below: 600.0,
            }),
            Fact::Content(7, true, inner.into()),
        ];
        assert_eq!(seen, Some(When(vec![expected.map(of).into()])));
        // Something that isn't always there is a condition by itself.
        assert_eq!(
            When::always().seen_around(7, Count::One, false, &nothing),
            Some(When::always())
        );
        let there = When::fact(Fact::Content(7, false, vec![].into()));
        assert_eq!(
            When::always().seen_around(7, Count::Many, false, &nothing),
            Some(there)
        );
        // An element can't ask for its own width.
        let narrow = When::fact(Fact::Container(
            1,
            Widths {
                from: 0.0,
                below: 600.0,
            },
        ));
        assert_eq!(narrow.seen_around(7, Count::One, false, &|c| c == 1), None);
        assert!(
            narrow
                .seen_around(7, Count::One, false, &|c| c == 2)
                .is_some()
        );
    }

    #[test]
    fn what_is_there_once_is_one_thing() {
        let of = |once, state| {
            let inside = When::fact(Fact::State(state)).0.remove(0);
            When::fact(Fact::Content(7, once, inside.into()))
        };
        let (hovered, pressed) = (Interaction::Hovered, Interaction::Pressed);
        let both = When::fact(Fact::State(hovered)).and(&When::fact(Fact::State(pressed)));
        let not_pressed =
            When::fact(Fact::State(hovered)).and(&When::fact(Fact::State(pressed)).not());
        let inside = |all: &When| When::fact(Fact::Content(7, true, all.0[0].clone().into()));
        assert_eq!(of(true, hovered).and(&of(true, pressed)), inside(&both));
        assert_eq!(
            of(true, hovered).and(&of(true, pressed).not()),
            inside(&not_pressed)
        );
        assert_eq!(of(true, pressed).not().and(&of(true, hovered)).0.len(), 1);
        assert!(of(true, hovered).and(&of(true, hovered).not()).is_never());
        // Of several, one can be hovered and another one pressed.
        assert_eq!(of(false, hovered).and(&of(false, pressed)).0[0].len(), 2);
    }

    /// The same for all ways in which three views can be in each other, and never something that has more inside and isn't there.
    #[test]
    fn unfolds_what_is_not_inside() {
        let term = |fact, holds| Term { fact, holds };
        let (hovered, pressed) = (
            Fact::State(Interaction::Hovered),
            Fact::State(Interaction::Pressed),
        );
        let inner = vec![
            term(
                Fact::Content(3, true, vec![term(hovered, true)].into()),
                false,
            ),
            term(
                Fact::Content(3, true, vec![term(pressed, true)].into()),
                true,
            ),
        ];
        let middle = vec![term(Fact::Content(2, true, inner.into()), false)];
        let all = vec![term(Fact::Content(1, true, middle.into()), false)];
        let found = unfolded(&all);
        /// Whether it holds for something in which these views are in each other, the last of which is in these states.
        fn holds(all: &All, there: &[Marker], states: &[Interaction]) -> bool {
            all.iter().all(|t| {
                t.holds
                    == match &t.fact {
                        Fact::Content(id, _, inside) => {
                            there.first() == Some(id) && holds(inside, &there[1..], states)
                        }
                        Fact::State(state) => there.is_empty() && states.contains(state),
                        _ => panic!("another fact"),
                    }
            })
        }
        fn is_simple(all: &All) -> bool {
            all.iter().all(|t| match &t.fact {
                Fact::Content(_, _, inside) => {
                    is_simple(inside)
                        && (t.holds || inside.iter().all(|t| !matches!(t.fact, Fact::Content(..))))
                }
                _ => true,
            })
        }
        assert!(
            !is_simple(&all) && found.0.iter().all(is_simple),
            "{found:?}"
        );
        let both = [Interaction::Hovered, Interaction::Pressed];
        for depth in 0..=3 {
            for states in [&[][..], &both[..1], &both[1..], &both] {
                let there = &[1, 2, 3][..depth];
                let wanted = holds(&all, there, states);
                let is = found.0.iter().any(|all| holds(all, there, states));
                assert_eq!(is, wanted, "{there:?} {states:?} {found:?}");
            }
        }
    }

    #[test]
    fn a_view_is_in_one_other() {
        let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
        assert!(
            hovered
                .seen_inside(1, &Beside::default(), false)
                .and(&pressed.seen_inside(2, &Beside::default(), false))
                .is_never()
        );
        assert!(
            hovered
                .seen_inside(1, &Beside::default(), false)
                .and(&hovered.not().seen_inside(1, &Beside::default(), false))
                .is_never()
        );
        let both = hovered.clone().and(&pressed);
        assert_eq!(
            hovered
                .seen_inside(1, &Beside::default(), false)
                .and(&pressed.seen_inside(1, &Beside::default(), false)),
            both.seen_inside(1, &Beside::default(), false)
        );
        // To be in one of them says that it isn't in the other, and nothing about whether that one is hovered.
        let (in_one, in_other) = (
            hovered.seen_inside(1, &Beside::default(), false),
            hovered.seen_inside(2, &Beside::default(), false),
        );
        assert!(can_meet([&in_one, &in_other.not()]));
        assert!(can_meet([&in_other.not(), &in_one]));
        assert!(!can_meet([&in_one, &in_one.not()]));
        // What is true of the one around, and what isn't, is about the same view, in any order.
        let both = both.seen_inside(1, &Beside::default(), false);
        for (all, can) in [
            ([&both, &in_one.not()], false),
            ([&in_one, &both.not()], true),
        ] {
            assert_eq!(can_meet(all), can);
            assert_eq!(can_meet([all[1], all[0]]), can);
        }
    }

    #[test]
    fn some_views_are_never_there_together() {
        // The views 3 and 4 are two branches in the view 1.
        let are_apart = |parent, a, b| parent == 1 && matches!((a, b), (3, 4) | (4, 3));
        let hovered = state(Interaction::Hovered);
        let has = |id| {
            let nothing = |_| false;
            let seen = hovered.seen_around(id, Count::Maybe, false, &nothing);
            seen.expect("a condition")
        };
        let both = has(3).and(&has(4));
        assert!(both.possible(1, &are_apart).is_never());
        assert_eq!(both.possible(2, &are_apart), both);
        let without = has(3).and(&has(4).not());
        assert_eq!(without.possible(1, &are_apart), has(3));
        // The same as a view inside or around sees it.
        let around = Beside::default();
        let inside = both.seen_inside(1, &around, false);
        assert!(inside.possible(9, &are_apart).is_never());
        let outside = both.seen_around(1, Count::Many, false, &|_| false);
        let outside = outside.expect("a condition").not();
        assert!(outside.possible(9, &are_apart).is_always());
        // What the view around says of the view 3, this one says of itself, and nothing of the view 4.
        let beside = Beside {
            own: Some(3),
            apart: vec![4],
        };
        let is_in = When::always().seen_inside(1, &around, false);
        assert!(both.seen_inside(1, &beside, false).is_never());
        assert_eq!(without.seen_inside(1, &beside, false), is_in.and(&hovered));
    }

    #[test]
    fn places_exclude_each_other() {
        // The same component in two places, each with three conditions about the view around.
        let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
        let both = hovered.clone().and(&pressed);
        let places = [1, 2].map(|id| {
            [&hovered, &pressed, &both].map(|w| w.seen_inside(id, &Beside::default(), false))
        });
        let whens = places.concat();
        let on: Vec<Vec<usize>> = sets(&whens, &|_, _| true)
            .into_iter()
            .map(|set| set.on)
            .collect();
        let expected: [&[usize]; 7] = [&[], &[0], &[1], &[0, 1, 2], &[3], &[4], &[3, 4, 5]];
        assert_eq!(on, expected);
    }

    #[test]
    fn a_value_is_one_thing() {
        let is = |test| {
            When::fact(Fact::Switch(Switch {
                owner: 1,
                what: What::Slot(0, test),
            }))
        };
        assert!(is(Test::Tag(1)).and(&is(Test::Tag(2))).is_never());
        assert!(!is(Test::Tag(1)).and(&is(Test::Tag(2)).not()).is_never());
    }
}
