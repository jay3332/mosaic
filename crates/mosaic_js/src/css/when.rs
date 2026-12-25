//! Conditions in a form that selectors and queries can express: one of several lists of facts, all of which hold.

use std::collections::HashSet;

use mosaic_abi::Interaction;
use mosaic_ir::style::Widths;

use super::slot::Test;
use super::web::Count;

/// A view by number, with what calls add to it: a call of a component is a view of its own.
pub(crate) type Marker = u32;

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
    Content(Marker, bool, All),
    /// It is directly in this view, for which all of this is true.
    Parent(Marker, All),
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

/// A fact, or that it isn't so.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Term {
    pub fact: Fact,
    pub holds: bool,
}

/// Facts that all have to hold.
pub(crate) type All = Vec<Term>;

/// One of these lists has to hold. None never does, and an empty list always.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct When(pub Vec<All>);

/// More alternatives than anybody writes.
const MOST: usize = 256;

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
        if self.0.len() >= MOST || self.0.iter().any(|other| covers(other, &all)) {
            return;
        }
        self.0.retain(|other| !covers(&all, other));
        // `a && b || a && !b` is `a`.
        let merged = self.0.iter().enumerate().find_map(|(i, other)| {
            if other.len() != all.len() {
                return None;
            }
            let rest: All = all.iter().filter(|t| other.contains(t)).cloned().collect();
            let last = all.iter().find(|t| !other.contains(t))?;
            let opposite = Term {
                fact: last.fact.clone(),
                holds: !last.holds,
            };
            (rest.len() + 1 == all.len() && other.contains(&opposite)).then_some((i, rest))
        });
        match merged {
            Some((i, rest)) => {
                self.0.remove(i);
                self.add(rest);
            }
            None => self.0.push(all),
        }
    }

    /// Whether it can only hold while the other one does. `false` if that can't be seen.
    pub fn is_within(&self, other: &Self) -> bool {
        let covers = |all: &All, more: &All| more.iter().all(|term| says(all, term));
        self.0
            .iter()
            .all(|all| other.0.iter().any(|more| covers(all, more)))
    }

    pub fn not(&self) -> Self {
        let mut out = Self::always();
        for all in &self.0 {
            let mut none = Self::never();
            for term in all {
                none = none.or(Self::always().and_term(&Term {
                    fact: term.fact.clone(),
                    holds: !term.holds,
                }));
            }
            out = out.and(&none);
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
                    fact: Fact::Content(this, count != Count::Many, inside),
                    holds: true,
                });
            }
            out.add(around);
        }
        Some(out)
    }

    /// The same as a view sees it that is in this one. `has_theme` says that it can have another theme.
    pub fn seen_inside(&self, this: Marker, has_theme: bool) -> Self {
        let mut out = Self::never();
        for all in &self.0 {
            let (mut around, inside) = split(all, has_theme);
            around.push(Term {
                fact: Fact::Parent(this, inside),
                holds: true,
            });
            out.add(around);
        }
        out
    }

    pub fn facts(&self) -> impl Iterator<Item = &Fact> {
        self.0.iter().flatten().map(|term| &term.fact)
    }
}

/// The same without saying of a view that is there at most once that it isn't like something: it is missing, or it is there and something of that isn't so.
/// `:has` can't be in itself, so a selector can only say such a thing of what has nothing more inside.
pub(crate) fn unfolded(all: &All) -> When {
    let each = |when: &When, fact: &dyn Fn(All) -> Fact| {
        let one = |all: &All| When::fact(fact(all.clone()));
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
                let missing = Fact::Content(*id, true, Vec::new());
                let not = When(vec![inside.clone()]).not();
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

/// The part that two ranges have in common.
/// More sets of conditions than this aren't looked at.
const MOST_SETS: usize = 1500;

/// Conditions that hold together: their numbers, and when they all do.
pub(crate) type Together = (Vec<usize>, When);

/// The sets of conditions that can hold together, each with all others that then hold too, the empty one first. What can be true while the program runs is
/// one of them. `is_next` says whether a condition matters for some that hold. Those for which it doesn't are left out.
pub(crate) fn together(whens: &[When], is_next: &dyn Fn(&[usize], usize) -> bool) -> Vec<Together> {
    let mut all: Vec<Together> = vec![(Vec::new(), When::always())];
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
            while let Some(more) = (0..whens.len())
                .find(|j| !next.contains(j) && is_next(&next, *j) && both.is_within(&whens[*j]))
            {
                next.push(more);
            }
            next.sort_unstable();
            if all.len() < MOST_SETS && seen.insert(next.clone()) {
                all.push((next, both));
            }
        }
        done += 1;
    }
    all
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
        // A view is in one other only, for which all of it is true.
        let is_parent = |t: &Term| matches!(t.fact, Fact::Parent(..));
        if let Some(old) = all.iter().position(is_parent).map(|i| all.remove(i)) {
            let Fact::Parent(old_id, old) = old.fact else {
                return;
            };
            if old_id != *id {
                return;
            }
            let both = When(vec![old]).and(&When(vec![more.clone()]));
            for inside in both.0 {
                let mut all = all.clone();
                all.push(Term {
                    fact: Fact::Parent(*id, inside),
                    holds: true,
                });
                out.add(all);
            }
            return;
        }
    }
    if let Fact::Content(id, true, _) = term.fact
        && let Some(both) = in_one_child(&mut all, id, term)
    {
        for inside in both.0 {
            let mut all = all.clone();
            all.push(Term {
                fact: Fact::Content(id, true, inside),
                holds: true,
            });
            out.add(all);
        }
        return;
    }
    match all.iter().find(|t| t.fact == term.fact) {
        Some(t) if t.holds != term.holds => {}
        Some(_) => out.add(all),
        None if excluded(&all, term) => {}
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
            let inside = When(vec![inside]);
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
    fn one_is_within_another() {
        let state = |state| When::fact(Fact::State(state));
        let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
        let window = |from, below| When::fact(Fact::Window(Widths { from, below }));
        let both = hovered.clone().and(&pressed);
        assert!(both.is_within(&hovered) && !hovered.is_within(&both));
        assert!(both.is_within(&hovered.clone().or(window(0.0, 5.0))));
        assert!(window(2.0, 3.0).is_within(&window(1.0, 3.0)));
        assert!(!window(2.0, 3.0).is_within(&window(2.0, 2.5)));
        assert!(!hovered.not().is_within(&hovered));
        // Of the view around.
        let inside = |when: &When| when.seen_inside(1, false);
        assert!(inside(&both).is_within(&inside(&hovered)));
        assert!(!inside(&hovered).is_within(&hovered));
        assert!(When::never().is_within(&pressed) && !When::always().is_within(&pressed));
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
            Fact::Content(7, true, inner),
        ];
        assert_eq!(seen, Some(When(vec![expected.map(of).into()])));
        // Something that isn't always there is a condition by itself.
        assert_eq!(
            When::always().seen_around(7, Count::One, false, &nothing),
            Some(When::always())
        );
        let there = When::fact(Fact::Content(7, false, vec![]));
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
            When::fact(Fact::Content(7, once, inside))
        };
        let (hovered, pressed) = (Interaction::Hovered, Interaction::Pressed);
        let both = When::fact(Fact::State(hovered)).and(&When::fact(Fact::State(pressed)));
        let not_pressed =
            When::fact(Fact::State(hovered)).and(&When::fact(Fact::State(pressed)).not());
        let inside = |all: &When| When::fact(Fact::Content(7, true, all.0[0].clone()));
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
            term(Fact::Content(3, true, vec![term(hovered, true)]), false),
            term(Fact::Content(3, true, vec![term(pressed, true)]), true),
        ];
        let middle = vec![term(Fact::Content(2, true, inner), false)];
        let all = vec![term(Fact::Content(1, true, middle), false)];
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
                .seen_inside(1, false)
                .and(&pressed.seen_inside(2, false))
                .is_never()
        );
        assert!(
            hovered
                .seen_inside(1, false)
                .and(&hovered.not().seen_inside(1, false))
                .is_never()
        );
        let both = hovered.clone().and(&pressed);
        assert_eq!(
            hovered
                .seen_inside(1, false)
                .and(&pressed.seen_inside(1, false)),
            both.seen_inside(1, false)
        );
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
