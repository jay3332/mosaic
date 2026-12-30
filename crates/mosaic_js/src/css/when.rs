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
    /// Those that are never there together with it, by number.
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
    /// The person asked for more contrast.
    MoreContrast,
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
                | Self::MoreContrast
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
                    Fact::Content(id, ..) if beside.apart.binary_search(id).is_ok() => {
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

    /// What says something about the view around, about another one instead.
    pub fn in_other(&self, this: Marker, other: Marker) -> Self {
        let mut out = self.clone();
        for term in out.0.iter_mut().flatten() {
            if let Fact::Parent(id, _) = &mut term.fact
                && *id == this
            {
                *id = other;
            }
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

    /// The views in this one that the condition is about, by number.
    pub fn children(&self) -> Vec<Marker> {
        let ids = self.facts().filter_map(|fact| match fact {
            Fact::Content(id, ..) => Some(*id),
            _ => None,
        });
        let mut ids: Vec<Marker> = ids.collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// Conditions with numbers in place of the views that something is said about beyond the one that they are about, in the order in which these come. What is
/// said about the view around is only compared with more about that one. So with the same numbers, conditions can hold together and exclude each other in
/// the same way.
pub(crate) fn numbered(whens: &[&When]) -> Vec<When> {
    fn inside(all: &All, numbers: &mut HashMap<Marker, Marker>) -> Nested {
        let mut out = All::with_capacity(all.len());
        for term in all {
            let mut number = |id: Marker| {
                let next = numbers.len() as Marker;
                *numbers.entry(id).or_insert(next)
            };
            let fact = match &term.fact {
                Fact::Switch(Switch { owner, what }) => Fact::Switch(Switch {
                    owner: number(*owner),
                    what: *what,
                }),
                Fact::Content(id, once, all) => {
                    Fact::Content(number(*id), *once, inside(all, numbers))
                }
                Fact::Parent(id, all) => Fact::Parent(number(*id), inside(all, numbers)),
                other => other.clone(),
            };
            let holds = term.holds;
            out.push(Term { fact, holds });
        }
        out.into()
    }
    let mut numbers = HashMap::new();
    let mut term = |term: &Term| match &term.fact {
        // It is in one view only.
        Fact::Parent(_, all) => Term {
            fact: Fact::Parent(0, inside(all, &mut numbers)),
            holds: term.holds,
        },
        _ => term.clone(),
    };
    let mut list = |all: &All| all.iter().map(&mut term).collect();
    let whens = whens.iter();
    whens
        .map(|when| When(when.0.iter().map(&mut list).collect()))
        .collect()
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
pub(crate) const MOST_SETS: usize = 1500;

/// Whether there are more sets than [`sets`] has found.
pub(crate) const fn is_cut(sets: &[Set]) -> bool {
    sets.len() >= MOST_SETS
}

/// Whether so many conditions can have more sets than [`sets`] looks for.
pub(crate) const fn may_be_cut(conditions: usize) -> bool {
    conditions > MOST_SETS.ilog2() as usize
}

/// Conditions that hold together.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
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

thread_local! {
    /// How often a search gave up, or used the answer of one that did.
    static UNSURE: Cell<u64> = const { Cell::new(0) };
}

/// What `find` gives, and whether no search gave up meanwhile.
fn is_sure<T>(find: impl FnOnce() -> T) -> (T, bool) {
    let before = UNSURE.get();
    let found = find();
    (found, UNSURE.get() == before)
}

/// One way in which all of these are true at once, together with what is known already: facts that make each of them true. If it takes too long to find out,
/// this is what was found until then. Whoever asks then looks at a state that there may never be, which costs a rule and breaks nothing.
fn way<'a>(known: All, whens: impl IntoIterator<Item = &'a When>) -> Option<All> {
    let left = whens.into_iter().filter(|when| !when.is_always());
    let left = left.map(|when| {
        let ways = when.0.iter().map(|all| (all, topics(all)));
        Rc::new(ways.collect())
    });
    meet(known, left.collect(), !0, &mut { MOST_STEPS })
}

/// What facts are about, each thing as one of the bits. Facts only cover or exclude each other if they are about the same thing. Two things can have the
/// same bit, so a common one says nothing.
type Topics = u128;

fn topics(all: &All) -> Topics {
    all.iter().fold(0, |all, term| all | topic(term))
}

fn topic(term: &Term) -> Topics {
    let (kind, id): (u32, Marker) = match &term.fact {
        Fact::Window(_) => (0, 0),
        // A view is in one other only.
        Fact::Parent(..) => (1, 0),
        Fact::Container(id, _) => (2, *id),
        Fact::Content(id, ..) => (3, *id),
        Fact::CanHover => (4, 0),
        Fact::DarkDevice => (5, 0),
        Fact::ReducedMotion => (6, 0),
        // With `ReducedMotion`: it is asked seldom.
        Fact::MoreContrast => (6, 0),
        Fact::Page(_) => (7, 0),
        Fact::Around(_) => (8, 0),
        Fact::State(_) => (9, 0),
        Fact::Attribute(_) => (10, 0),
        Fact::Switch(Switch { owner, what }) => match what {
            What::SelfWidth(_) => (11, *owner),
            What::Slot(slot, _) => (12 + u32::from(*slot), *owner),
        },
    };
    // Numbers that are close to each other get different bits.
    1 << (kind.wrapping_mul(37).wrapping_add(id) % Topics::BITS)
}

/// The alternatives of a condition with what each is about. Most searches that go on from the same place leave most of them as they are.
type Ways<'a> = Rc<Vec<(&'a All, Topics)>>;

/// A way in which one of the lists in each of `left` is true together with `all`. `new` is what was said since these were looked at: whether the others fit
/// can't have changed.
fn meet(mut all: All, mut left: Vec<Ways<'_>>, mut new: Topics, steps: &mut usize) -> Option<All> {
    loop {
        // What is true already asks for nothing more. What can't be true any more isn't tried again further down.
        left.retain_mut(|ways| {
            let is_true = |way: &All| way.iter().all(|term| says(&all, term));
            if (ways.iter()).any(|(way, about)| about & new != 0 && is_true(way)) {
                return false;
            }
            let is_left =
                |(way, about): &(&All, Topics)| about & new == 0 || fits(&all, way, *about);
            let count = ways.iter().take_while(|way| is_left(way)).count();
            if count < ways.len() {
                let (fit, rest) = ways.split_at(count);
                let rest = rest[1..].iter().filter(|way| is_left(way));
                *ways = Rc::new(fit.iter().chain(rest).copied().collect());
            }
            true
        });
        // Where only one way is left there is nothing to try.
        let (sure, open): (Vec<_>, Vec<_>) = left.into_iter().partition(|ways| ways.len() < 2);
        left = open;
        if sure.is_empty() {
            break;
        }
        new = 0;
        let mut lists = vec![all];
        for ways in sure {
            let (way, about) = *ways.first()?;
            new |= about;
            lists = (lists.into_iter())
                .flat_map(|all| with_all(all, way))
                .collect();
        }
        if lists.len() > 1 {
            return lists
                .into_iter()
                .find_map(|all| meet(all, left.clone(), new, steps));
        }
        all = lists.pop()?;
    }
    // The fewest ways first, so that a contradiction is found early.
    let Some(at) = (0..left.len()).min_by_key(|at| left[*at].len()) else {
        return Some(all);
    };
    let ways = left.swap_remove(at);
    for (way, about) in ways.iter() {
        let Some(rest) = steps.checked_sub(1) else {
            UNSURE.set(UNSURE.get() + 1);
            return Some(all);
        };
        *steps = rest;
        for more in with_all(all.clone(), way) {
            if let Some(found) = meet(more, left.clone(), *about, steps) {
                return Some(found);
            }
        }
    }
    None
}

/// Whether these can be true together with those, which are about these topics.
fn fits(all: &All, more: &All, about: Topics) -> bool {
    match more.as_slice() {
        [] => true,
        [term] if is_plain(term) => !is_against(all, term),
        _ => {
            let is_near = |term: &&Term| topic(term) & about != 0;
            let near = all.iter().filter(is_near).cloned().collect();
            !with_all(near, more).is_empty()
        }
    }
}

/// All of these and all of those, which is several lists for a range of widths that isn't so, and none if they contradict each other.
fn with_all(all: All, more: &All) -> Vec<All> {
    let mut lists = vec![all];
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

/// What is said about one view: that all of a list is true, or that it isn't.
type Said = Vec<(bool, Nested)>;

/// Whether something can be true of one view.
#[derive(Clone)]
struct Answer {
    can_be: bool,
    /// A way, if there surely is one.
    way: Option<Rc<All>>,
    /// Whether no search gave up.
    is_sure: bool,
}

thread_local! {
    /// What [`can_be_one`] has found out.
    static KNOWN: RefCell<HashMap<Said, Answer>> = RefCell::default();
}

/// More answers than this aren't kept.
const MOST_KNOWN: usize = 20_000;

/// Whether all of this can be true of one view: the facts of some lists, and not all of those of others. `more` is one of them that is new.
///
/// The answer is kept. The same few lists are compared again and again, each time with everything inside of them, so without that the time grows with a power
/// of how deep the views are in each other. And mostly the others were asked about before, one after the other: then the way in which they can be true is
/// tried first, since with a hundred of them it takes long to find one again.
fn can_be_one(mut said: Said, more: (bool, Nested)) -> bool {
    let order = |(holds, inside): &(bool, Nested)| (*holds, inside.0.0);
    said.sort_unstable_by_key(order);
    said.dedup();
    let at = said.partition_point(|one| order(one) < order(&more));
    let is_new = said.get(at) != Some(&more);
    if is_new {
        said.insert(at, more);
    }
    let known = |said: &Said| KNOWN.with_borrow(|known| known.get(said).cloned());
    if let Some(answer) = known(&said) {
        if !answer.is_sure {
            UNSURE.set(UNSURE.get() + 1);
        }
        return answer.can_be;
    }
    let when = |(holds, inside): &(bool, Nested)| {
        if *holds {
            When(vec![inside.to_vec()])
        } else {
            When(inside.iter().map(|term| vec![term.not()]).collect())
        }
    };
    let further = || {
        if !is_new || said.len() < 3 {
            return None;
        }
        let mut before = said.clone();
        let more = when(&before.remove(at));
        let start = known(&before)?.way?;
        let (found, is_sure) = is_sure(|| way(start.to_vec(), [&more]));
        found.filter(|_| is_sure)
    };
    let (found, is_sure) = match further() {
        Some(found) => (Some(found), true),
        None => {
            let whens: Vec<When> = said.iter().map(when).collect();
            is_sure(|| way(All::new(), &whens))
        }
    };
    let can_be = found.is_some();
    let answer = Answer {
        can_be,
        way: found.filter(|_| is_sure).map(Rc::new),
        is_sure,
    };
    KNOWN.with_borrow_mut(|known| {
        if known.len() == MOST_KNOWN {
            known.clear();
        }
        known.insert(said, answer);
    });
    can_be
}

#[cfg(test)]
thread_local! {
    /// How many facts were compared with another one, which is most of what a search does.
    static COMPARED: Cell<usize> = const { Cell::new(0) };
}

/// Whether a plain fact can't be true together with these.
fn is_against(all: &All, term: &Term) -> bool {
    #[cfg(test)]
    COMPARED.set(COMPARED.get() + all.len());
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
        let said: Said = all.iter().filter_map(about).collect();
        let is_there = term.holds || said.iter().any(|(holds, _)| *holds);
        return is_there && !can_be_one(said, (term.holds, inside.clone()));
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
mod tests;
