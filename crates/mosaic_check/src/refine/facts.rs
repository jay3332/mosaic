//! What is known at a place in the program.

use super::term::{Node, Stability, Term, Terms};

/// Something that holds whenever a place is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Known {
    /// The condition was evaluated and is true.
    True(Term),
    /// The first one, a name or a path from a variable, has the value of the second one.
    Same(Term, Term),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Fact {
    /// Facts are numbered as they are found, so the ones that two branches share are recognized.
    number: u32,
    known: Known,
}

/// The facts at a place in the program, which is the environment of the rules in chapter 4 of the specification.
///
/// Cloning is cheap: a fact is a few numbers.
#[derive(Clone, Default, Debug)]
pub struct Facts {
    list: Vec<Fact>,
}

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
    /// [`Terms::unknown`] members and indexes that starts with one. What was known about the variable ends.
    ///
    /// For an expression that isn't pure, call [`Facts::forget`] instead.
    pub fn set(&mut self, terms: &mut Terms, place: Term, value: Term) {
        self.forget(terms, place);
        let Some(variable) = terms.variable(place) else {
            return;
        };
        // `x = x + 1` says nothing about the new value, because the old one is gone.
        let ends = |name| name == variable || self.ends_with(terms, variable, name);
        if place != value && !terms.mentions(value, ends) {
            self.add(terms, Known::Same(place, value));
        }
    }

    /// The variable of `place` got a value that nothing is known about, or may get one in the body of a loop that
    /// starts here.
    pub fn forget(&mut self, terms: &Terms, place: Term) {
        if let Some(variable) = terms.variable(place) {
            let shared = terms.stability(variable) == Stability::State;
            self.end(terms, |name| {
                name == variable || shared && terms.stability(name) == Stability::Derived
            });
        }
    }

    /// Something with effects was called, or the code has waited: every state may have changed.
    pub fn effect(&mut self, terms: &Terms) {
        self.end(terms, |name| {
            matches!(terms.stability(name), Stability::State | Stability::Derived)
        });
    }

    /// Ends the facts that `old` has too and that are about one of these variables, or about a state if `states`. Gives the name in the
    /// first one that has changed.
    pub fn end_old(
        &mut self,
        terms: &Terms,
        old: &Facts,
        changed: &[Term],
        states: bool,
    ) -> Option<Term> {
        let mut gone = None;
        self.list.retain(|fact| {
            let is_old = old.list.binary_search_by_key(&fact.number, |f| f.number);
            if is_old.is_err() {
                return true;
            }
            let ended = match fact.known {
                Known::True(condition) => terms.changed_in(condition, changed, states),
                Known::Same(place, value) => terms
                    .changed_in(place, changed, states)
                    .or_else(|| terms.changed_in(value, changed, states)),
            };
            gone = gone.or(ended);
            ended.is_none()
        });
        gone
    }

    /// Whether nothing is known.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Every state may have changed, for code that runs later, when only what `keeps` names has the values from before.
    pub fn later(&mut self, terms: &Terms, keeps: &[Term]) {
        let keeps: Vec<u32> = keeps.iter().filter_map(|t| terms.variable(*t)).collect();
        self.end(terms, |name| {
            matches!(terms.stability(name), Stability::State | Stability::Derived)
                && !keeps.contains(&name)
        });
    }

    /// What is known after an `if` or `match`: the facts from before it that ended in none of the branches. Branches
    /// that always leave are left out; if all do, what follows is never reached, and everything is kept.
    pub fn join(self, branches: &[Facts]) -> Facts {
        let mut list = self.list;
        for branch in branches {
            let mut theirs = branch.list.iter().peekable();
            list.retain(|fact| {
                while theirs.next_if(|other| other.number < fact.number).is_some() {}
                theirs
                    .peek()
                    .is_some_and(|other| other.number == fact.number)
            });
        }
        Facts { list }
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

    fn ends_with(&self, terms: &Terms, variable: u32, name: u32) -> bool {
        terms.stability(variable) == Stability::State && terms.stability(name) == Stability::Derived
    }

    fn end(&mut self, terms: &Terms, changed: impl Fn(u32) -> bool) {
        self.list.retain(|fact| match fact.known {
            Known::True(condition) => !terms.mentions(condition, &changed),
            Known::Same(place, value) => {
                !terms.mentions(place, &changed) && !terms.mentions(value, &changed)
            }
        });
    }

    fn add(&mut self, terms: &mut Terms, known: Known) {
        let number = terms.next_fact();
        self.list.push(Fact { number, known });
    }
}
