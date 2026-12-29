//! What is known at a place in the program.

use std::collections::{HashMap, HashSet};

use super::answer::fits;
use super::part::Part;
use super::term::{Compare, Kind, Node, Refinement, Stability, Term, Terms};

/// Something that holds whenever a place is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Known {
    /// The condition was evaluated and is true.
    True(Term),
    /// The first one, a name or a path from a variable, has the value of the second one.
    Same(Term, Term),
}

impl Known {
    /// Whether one of its terms is such a one.
    fn is_any(self, is_one: impl Fn(Term) -> bool) -> bool {
        match self {
            Known::True(condition) => is_one(condition),
            Known::Same(place, value) => is_one(place) || is_one(value),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Fact {
    /// Facts are numbered as they are found, so the ones that two branches share are recognized.
    number: u32,
    known: Known,
    moved: Option<Moved>,
}

/// A fact says what the count of a list is after a change, or was before it, and not what a condition or an assignment says.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Moved {
    /// The numbers of the facts that it was worked out from. If one of them doesn't hold, neither does this one.
    from: [Option<u32>; 2],
}

/// What the count of a list is after a change, for [`Facts::assume_count`].
#[derive(Clone, Copy, Debug)]
pub struct NewCount {
    condition: Term,
    moved: Moved,
}

/// The facts at a place in the program, which is the environment of the rules in chapter 4 of the specification.
///
/// Cloning is cheap: a fact is a few numbers.
#[derive(Clone, Default, Debug)]
pub struct Facts {
    list: Vec<Fact>,
    /// What was known in front of the loops around this place, and only there, because they can change it. It proves nothing here, and is
    /// for the message that says why.
    ended: Vec<Fact>,
    /// What held around a handler or a lambda when it was made, and may not hold when it runs. It proves nothing either, and is for the message.
    before: Vec<Fact>,
    /// Variables of functions around this one, counted from the outermost, may have other values in what views see of them, because this code
    /// runs later than the code around it. `usize::MAX` if that is so for all of them.
    later: usize,
}

/// What the loops around a loop have ended.
pub struct Around(Vec<Fact>);

impl Facts {
    /// Nothing but what the types say.
    pub fn new() -> Self {
        Self::default()
    }

    /// From here on `condition` is true: inside of `if condition`, after `condition &&`, in an arm with this guard.
    pub fn assume(&mut self, terms: &mut Terms, condition: Term) {
        match *terms.node(condition) {
            // What always holds says nothing, and halves of an `&&` can end one by one.
            Node::Bool(true) => {}
            Node::And([a, b]) => {
                self.assume(terms, a);
                self.assume(terms, b);
            }
            _ => self.add(terms, Known::True(condition)),
        }
    }

    /// From here on `condition` is false: after `else`, after `condition ||`, or behind a block that always leaves.
    pub fn assume_not(&mut self, terms: &mut Terms, condition: Term) {
        // `!(a || b)` is `!a` and `!b`, each a fact of its own.
        if let Node::Or([a, b]) = *terms.node(condition) {
            self.assume_not(terms, a);
            self.assume_not(terms, b);
        } else {
            let not = terms.not(condition);
            self.assume(terms, not);
        }
    }

    /// `place` got a value: `let x = e`, `x = e`, `x.part = e`. The place is a name, or a path of
    /// [`Terms::unknown`] members and indexes that starts with one. What was known about it ends, but not what was known about other fields.
    ///
    /// For an expression that isn't pure, call [`Facts::forget`] instead.
    pub fn set(&mut self, terms: &mut Terms, place: Term, value: Term) {
        let Some(part) = terms.part(place) else {
            return;
        };
        self.forget(terms, &part);
        // `x = x + 1` says nothing about the new value, because the old one is gone.
        if place != value && !terms.is_about(value, &[part], false) {
            self.add(terms, Known::Same(place, value));
        }
    }

    /// The list at `part` changes, so everything about it ends, but not what its count is after that: `grow` gives the new one for the old one,
    /// or nothing if nobody knows. `list` is the path to it. Gives what says so, for [`Facts::assume_count`] when the change is
    /// done. If the list only keeps its count, which `grows` says, there is one only if something is known about it.
    pub fn resize(
        &mut self,
        terms: &mut Terms,
        list: Term,
        part: &Part,
        grows: bool,
        grow: impl FnOnce(&mut Terms, Term) -> Option<Term>,
    ) -> Option<NewCount> {
        let (was, is_known, moved) = self.count_before(terms, list, part);
        if !is_known && !grows {
            self.forget(terms, part);
            return None;
        }
        let own = terms.count(list);
        let grown = grow(terms, was);
        // What it was changed with can be about the list itself, as in `xs.append(xs)`.
        let grown = grown.map(|count| terms.replace(&[count], &HashMap::from([(own, was)]))[0]);
        self.forget(terms, part);
        let count = grown.filter(|c| !terms.is_about(*c, std::slice::from_ref(part), false))?;
        let condition = terms.compare(Compare::Eq, own, count);
        Some(NewCount { condition, moved })
    }

    /// The change that [`Facts::resize`] was told about is done.
    pub fn assume_count(&mut self, terms: &mut Terms, count: NewCount) {
        let NewCount { condition, moved } = count;
        if !matches!(terms.node(condition), Node::Bool(true)) {
            self.add_moved(terms, Known::True(condition), Some(moved));
        }
    }

    /// The list at the path `list` has just got an item, whatever was in it before.
    pub fn has_an_item(&mut self, terms: &mut Terms, list: Term) {
        let (count, none) = (terms.count(list), terms.int(0));
        let condition = terms.compare(Compare::Gt, count, none);
        if !matches!(terms.node(condition), Node::Bool(true)) {
            self.add_moved(terms, Known::True(condition), Some(Moved::default()));
        }
    }

    /// What the count of a list is that is about to change, written without the list. What is known about it goes on with that.
    /// Says too whether something is, and what that comes from.
    fn count_before(&mut self, terms: &mut Terms, list: Term, part: &Part) -> (Term, bool, Moved) {
        // So many conditions about the count of one list aren't worth it.
        const MOST: usize = 16;
        let part = std::slice::from_ref(part);
        let own = terms.count(list);
        let known = self.list.iter().rev().find_map(|fact| {
            let count = match fact.known {
                Known::Same(place, value) if place == list => value,
                Known::True(condition) => match *terms.node(condition) {
                    Node::Compare(Compare::Eq, [count, other]) if count == own => other,
                    Node::Compare(Compare::Eq, [other, count]) if count == own => other,
                    _ => return None,
                },
                Known::Same(..) => return None,
            };
            let is_own = terms.is_about(count, part, false);
            (!is_own).then_some((count, fact.known, fact.number))
        });
        let mut is_known = known.is_some();
        let equal = known.map(|(.., number)| number);
        let was = match known {
            Some((list, Known::Same(..), _)) => terms.count(list),
            Some((count, Known::True(_), _)) => count,
            None => {
                // Another list, which has as many items as this one had.
                let old = terms.fresh(Kind::Other, None);
                terms.count(old)
            }
        };
        let conditions = self.list.iter().rev().filter_map(|fact| match fact.known {
            Known::True(condition) if terms.within([condition]).contains(&own) => {
                Some((condition, fact.number))
            }
            _ => None,
        });
        let conditions: Vec<(Term, u32)> = conditions.take(MOST).collect();
        for (condition, number) in conditions {
            let about_old = terms.replace(&[condition], &HashMap::from([(own, was)]))[0];
            let says_nothing = matches!(terms.node(about_old), Node::Bool(true));
            if !says_nothing && !terms.is_about(about_old, part, false) {
                let from = [Some(number), equal];
                self.add_moved(terms, Known::True(about_old), Some(Moved { from }));
                is_known = true;
            }
        }
        let from = [equal, None];
        (was, is_known, Moved { from })
    }

    /// Two names stand for the same value, and what is known about each of them stays. `value` is a variable of function number `function`. If
    /// this code runs later than that one, they don't any more: `place` has the newer value.
    pub fn same(&mut self, terms: &mut Terms, place: Term, value: Term, function: usize) {
        if function < self.later {
            // For the message: what a condition around this code says about `value` was true of `place` then.
            if self.later != usize::MAX {
                let number = terms.next_fact();
                let known = Known::Same(place, value);
                self.before.push(Fact {
                    number,
                    known,
                    moved: None,
                });
            }
            return;
        }
        let known = Known::Same(place, value);
        if !self.list.iter().any(|fact| fact.known == known) {
            self.add(terms, known);
        }
    }

    /// A part of a variable got a value that nothing is known about, or may get one in the body of a loop that starts here.
    pub fn forget(&mut self, terms: &Terms, part: &Part) {
        let part = std::slice::from_ref(part);
        self.end(|term| terms.is_about(term, part, false));
        self.before
            .retain(|fact| !fact.known.is_any(|term| terms.is_about(term, part, false)));
    }

    /// Something with effects was called, or the code has waited: every state may have changed.
    pub fn effect(&mut self, terms: &Terms) {
        self.later = usize::MAX;
        self.end(|term| terms.mentions(term, |name| terms.stability(name).follows_states()));
    }

    /// The code of function number `function` begins here, and runs later than the code around it. Every state may have changed until then, but
    /// its own variables are new.
    pub fn begin(&mut self, terms: &Terms, function: usize) {
        self.before.extend_from_slice(&self.list);
        self.effect(terms);
        self.later = function;
    }

    /// Ends the facts that `old` has too and that are about one of these parts, or about a state if `states`, with the counts that were worked
    /// out from them. Gives the name in the first one that has changed.
    pub fn end_old(
        &mut self,
        terms: &Terms,
        old: &Facts,
        changed: &[Part],
        states: bool,
    ) -> Option<Term> {
        let mut gone = None;
        let changed_in = |known: Known| match known {
            Known::True(condition) => terms.changed_in(condition, changed, states),
            Known::Same(place, value) => terms
                .changed_in(place, changed, states)
                .or_else(|| terms.changed_in(value, changed, states)),
        };
        let find_old = |number: u32| {
            let at = old.list.binary_search_by_key(&number, |f| f.number);
            at.ok().map(|at| &old.list[at])
        };
        self.list.retain(|fact| {
            let ended = match (find_old(fact.number), fact.moved) {
                (Some(_), _) => changed_in(fact.known),
                (None, None) => None,
                (None, Some(moved)) => {
                    // Several changes one after the other each come from the ones before.
                    let mut left: Vec<u32> = moved.from.into_iter().flatten().collect();
                    let mut seen = HashSet::new();
                    let mut ended = None;
                    while let Some(number) = left.pop() {
                        if !seen.insert(number) {
                            continue;
                        }
                        ended = match find_old(number) {
                            Some(fact) => changed_in(fact.known),
                            None => {
                                left.extend(terms.origins(number));
                                None
                            }
                        };
                        if ended.is_some() {
                            break;
                        }
                    }
                    ended
                }
            };
            gone = gone.or(ended);
            ended.is_none()
        });
        gone
    }

    /// For code that runs later in the same function, when every variable and state may have another value.
    pub fn fixed(&mut self, terms: &Terms) {
        self.later = usize::MAX;
        self.end(|term| terms.mentions(term, |name| terms.stability(name) != Stability::Fixed));
    }

    /// Whether nothing is known.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Every state may have changed, for code that runs later, when only what `keeps` names has the values from before.
    pub fn later(&mut self, terms: &Terms, keeps: &[Term]) {
        self.later = usize::MAX;
        let keeps: Vec<u32> = keeps.iter().filter_map(|t| terms.variable(*t)).collect();
        self.end(|term| {
            terms.mentions(term, |name| {
                terms.stability(name).follows_states() && !keeps.contains(&name)
            })
        });
    }

    /// What is known after an `if` or `match`: the facts from before it that ended in none of the branches. Branches
    /// that always leave are left out; if all do, what follows is never reached, and everything is kept.
    pub fn join(self, branches: &[Facts]) -> Facts {
        let mut list = self.list;
        let later = branches.iter().map(|branch| branch.later);
        let later = later.fold(self.later, usize::max);
        for branch in branches {
            let mut theirs = branch.list.iter().peekable();
            list.retain(|fact| {
                while theirs.next_if(|other| other.number < fact.number).is_some() {}
                theirs
                    .peek()
                    .is_some_and(|other| other.number == fact.number)
            });
        }
        Facts {
            list,
            ended: self.ended,
            before: self.before,
            later,
        }
    }

    /// The body of a loop begins here, and `before` is what was known in front of it. Gives what has to go to [`Facts::end_loop`].
    pub fn begin_loop(&mut self, before: Facts) -> Around {
        let goes_on = |fact: &Fact| {
            let here = &self.list;
            here.binary_search_by_key(&fact.number, |f| f.number)
                .is_ok()
        };
        let mut ended = before.ended;
        ended.extend(before.list.into_iter().filter(|fact| !goes_on(fact)));
        Around(std::mem::replace(&mut self.ended, ended))
    }

    /// Behind the loop.
    pub fn end_loop(&mut self, around: Around) {
        self.ended = around.0;
    }

    /// If a value would fit with what was known in front of the loops around this place: what they can change, for a message.
    pub fn changed_by_loops(
        &self,
        terms: &mut Terms,
        value: Term,
        refinement: Refinement,
    ) -> Option<String> {
        let mut fits_with = |ended: &[Fact]| {
            let mut list = [ended, &self.list].concat();
            list.sort_by_key(|fact| fact.number);
            let known = Facts {
                list,
                ..Facts::default()
            };
            fits(terms, &known, value, refinement).is_ok()
        };
        let alone = self.ended.iter().find(|fact| fits_with(&[**fact]));
        let needed = match alone {
            Some(fact) => fact,
            None if self.ended.len() > 1 && fits_with(&self.ended) => self.ended.last()?,
            None => return None,
        };
        Some(terms.changeable(needed.known, value))
    }

    /// Whether a value would fit if everything that held around this code when it was made still held, for a message.
    pub fn fits_before(&self, terms: &mut Terms, value: Term, refinement: Refinement) -> bool {
        if self.before.is_empty() {
            return false;
        }
        let mut list = [&self.before[..], &self.list].concat();
        list.sort_by_key(|fact| fact.number);
        list.dedup_by_key(|fact| fact.number);
        let known = Facts {
            list,
            ..Facts::default()
        };
        fits(terms, &known, value, refinement).is_ok()
    }

    /// Everything known, from first to last.
    pub(super) fn all(&self) -> Vec<Known> {
        self.list.iter().map(|fact| fact.known).collect()
    }

    /// The facts that have to do with some terms: those that share a name with one of them, or with another such fact.
    /// There can be some more.
    pub(super) fn about(&self, terms: &Terms, about: &[Term]) -> Vec<Known> {
        let mask = |known: &Known| match known {
            Known::True(condition) => terms.mask(*condition),
            Known::Same(place, value) => terms.mask(*place) | terms.mask(*value),
        };
        let mut wanted = about.iter().fold(0, |all, term| all | terms.mask(*term));
        loop {
            let before = wanted;
            for fact in self.list.iter().rev() {
                let mask = mask(&fact.known);
                if mask & wanted != 0 {
                    wanted |= mask;
                }
            }
            if wanted == before {
                break;
            }
        }
        let facts = self.list.iter().map(|fact| fact.known);
        facts.filter(|known| mask(known) & wanted != 0).collect()
    }

    fn end(&mut self, has_changed: impl Fn(Term) -> bool) {
        let holds = |fact: &Fact| !fact.known.is_any(&has_changed);
        self.list.retain(holds);
        self.ended.retain(holds);
    }

    fn add(&mut self, terms: &mut Terms, known: Known) {
        self.add_moved(terms, known, None);
    }

    fn add_moved(&mut self, terms: &mut Terms, known: Known, moved: Option<Moved>) {
        let number = terms.next_fact();
        if let Some(moved) = moved {
            terms.comes_from(number, moved.from);
        }
        self.list.push(Fact {
            number,
            known,
            moved,
        });
    }
}
