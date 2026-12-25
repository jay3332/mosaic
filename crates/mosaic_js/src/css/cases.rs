//! What is true in which case, for a view with so many conditions that not every choice of them can be written down.
//!
//! Only the last condition that holds decides about a property. So a case says which one that is, and that later ones which say something else don't hold.
//! Of those there are few, where the choices of twenty conditions are a million.

use super::when::{When, can_meet};

/// More conditions than this have no cases.
const MOST_CONDITIONS: usize = 128;

/// More cases than this aren't looked at.
const MOST_CASES: usize = 4096;

/// Some conditions that hold and some that don't, as bits. The rest is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Case {
    on: u128,
    off: u128,
}

impl Case {
    pub const fn is_on(self, condition: usize) -> bool {
        self.on >> condition & 1 == 1
    }

    const fn and(self, other: Self) -> Self {
        Self {
            on: self.on | other.on,
            off: self.off | other.off,
        }
    }

    const fn is_never(self) -> bool {
        self.on & self.off != 0
    }

    /// Whether this is so whenever the other one is.
    const fn covers(self, other: Self) -> bool {
        self.on & !other.on == 0 && self.off & !other.off == 0
    }

    const fn can_meet(self, other: Self) -> bool {
        !self.and(other).is_never()
    }
}

/// The numbers of the bits that are set.
fn each(bits: u128) -> impl Iterator<Item = usize> {
    (0..MOST_CONDITIONS).filter(move |i| bits >> i & 1 == 1)
}

/// The conditions that say something about one thing, the weakest first, each with a number for what it says. `None` is what holds whatever happens. What
/// is said with the same number means the same.
pub(crate) type Says = Vec<(Option<usize>, usize)>;

/// Conditions with what each says about the others.
pub(crate) struct Conditions<'w> {
    whens: &'w [When],
    /// What also holds, and what doesn't, when a condition holds.
    with: Vec<Case>,
    /// The conditions that hold only when this one does.
    under: Vec<u128>,
}

impl<'w> Conditions<'w> {
    /// `None` if there are too many.
    pub fn new(whens: &'w [When]) -> Option<Self> {
        if whens.len() > MOST_CONDITIONS {
            return None;
        }
        let nots: Vec<Vec<When>> = whens.iter().map(When::denials).collect();
        let mut with = vec![Case::default(); whens.len()];
        let mut under = vec![0; whens.len()];
        for i in 0..whens.len() {
            for j in (0..whens.len()).filter(|j| *j != i) {
                if !can_meet([&whens[i], &whens[j]]) {
                    with[i].off |= 1 << j;
                } else if !can_meet([&whens[i]].into_iter().chain(&nots[j])) {
                    with[i].on |= 1 << j;
                    under[j] |= 1 << i;
                }
            }
        }
        Some(Self { whens, with, under })
    }

    /// The same case with everything that follows from it. `None` if it can't be.
    fn complete(&self, mut case: Case) -> Option<Case> {
        loop {
            let mut next = case;
            for i in each(case.on) {
                next = next.and(self.with[i]);
            }
            for i in each(case.off) {
                next.off |= self.under[i];
            }
            if next.is_never() {
                return None;
            }
            if next == case {
                return Some(case);
            }
            case = next;
        }
    }

    /// All cases for several things at once. Every state of the program is in one of them, and in all states of a case the same is said about each thing.
    /// `None` if there are too many.
    pub fn cases(&self, things: &[Says]) -> Option<Vec<Case>> {
        // With what is said about each thing until now.
        let mut all: Vec<(Vec<usize>, Case)> = vec![(Vec::new(), Case::default())];
        for says in things {
            let own = self.of_one(says);
            let mut next: Vec<(Vec<usize>, Case)> = Vec::new();
            for (said, case) in &all {
                for (what, one) in &own {
                    let Some(both) = self.complete(case.and(*one)) else {
                        continue;
                    };
                    let mut said = said.clone();
                    said.push(*what);
                    if next
                        .iter()
                        .any(|(other, wider)| *other == said && wider.covers(both))
                    {
                        continue;
                    }
                    next.retain(|(other, narrow)| *other != said || !both.covers(*narrow));
                    if next.len() == MOST_CASES {
                        return None;
                    }
                    next.push((said, both));
                }
            }
            all = next;
        }
        let nots: Vec<Vec<When>> = self.whens.iter().map(When::denials).collect();
        all.retain(|(_, case)| {
            let hold = each(case.on).map(|i| &self.whens[i]);
            can_meet(hold.chain(each(case.off).flat_map(|i| &nots[i])))
        });
        Some(all.into_iter().map(|(_, case)| case).collect())
    }

    /// What is said about one thing, and when: a condition holds, and no later one that says something else.
    fn of_one(&self, says: &Says) -> Vec<(usize, Case)> {
        let mut out = Vec::new();
        for (at, (condition, what)) in says.iter().enumerate().rev() {
            let others = says[at + 1..].iter().filter(|(_, other)| other != what);
            let off = others.filter_map(|(other, _)| *other);
            let case = Case {
                on: condition.map_or(0, |i| 1 << i),
                off: off.fold(0, |off, i| off | 1 << i),
            };
            out.extend(self.complete(case).map(|case| (*what, case)));
            if condition.is_none() {
                break;
            }
        }
        out
    }

    /// A condition that holds in the cases with `true`, and not in those with `false`. It is short, but another one may be shorter.
    pub fn short(&self, cases: &[(Case, Option<bool>)]) -> When {
        let of = |wanted: bool| {
            let some = cases.iter().filter(move |(_, is)| *is == Some(wanted));
            some.map(|(case, _)| *case).collect::<Vec<Case>>()
        };
        let (yes, no) = (of(true), of(false));
        // Each says no more than it has to. What doesn't hold is the longer thing to say, so that goes first.
        let shorter = |case: &Case| {
            let mut short = *case;
            let is_enough = |case: Case| !no.iter().any(|other| case.can_meet(*other));
            for i in each(case.off) {
                let off = short.off & !(1 << i);
                if is_enough(Case { off, ..short }) {
                    short.off = off;
                }
            }
            for i in each(case.on) {
                let on = short.on & !(1 << i);
                if is_enough(Case { on, ..short }) {
                    short.on = on;
                }
            }
            short
        };
        let ways: Vec<Case> = yes.iter().map(shorter).collect();
        let mut left = yes;
        let mut out = When::never();
        while !left.is_empty() {
            let count = |way: &Case| left.iter().filter(|case| way.covers(**case)).count();
            let Some(best) = ways.iter().rev().max_by_key(|way| count(way)).copied() else {
                break;
            };
            left.retain(|case| !best.covers(*case));
            let mut when = When::always();
            for i in each(best.on) {
                when = when.and(&self.whens[i]);
            }
            for i in each(best.off) {
                when = when.and(&self.whens[i].not());
            }
            out = out.or(when);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use mosaic_abi::Interaction;
    use mosaic_ir::style::Widths;

    use super::super::when::{Fact, choices};
    use super::*;

    /// Some that exclude each other, some that follow from others, and some that have nothing to do with the rest.
    fn whens() -> Vec<When> {
        const INF: f32 = f32::INFINITY;
        let window = |from, below| When::fact(Fact::Window(Widths { from, below }));
        let state = |what| When::fact(Fact::State(what));
        let hovered = When::fact(Fact::CanHover).and(&state(Interaction::Hovered));
        vec![
            window(-INF, 300.0),
            window(-INF, 600.0),
            window(900.0, INF),
            hovered.clone(),
            state(Interaction::Pressed),
            state(Interaction::Selected).and(&window(500.0, INF)),
            hovered.or(state(Interaction::Focused)),
        ]
    }

    /// What the last one that holds says.
    fn last(says: &Says, on: &dyn Fn(usize) -> bool) -> usize {
        let mut holding = says.iter().rev().filter(|(i, _)| i.is_none_or(on));
        holding.next().expect("the first always holds").1
    }

    #[test]
    fn a_case_is_right_for_every_state_in_it() {
        let whens = whens();
        let all = Conditions::new(&whens).expect("few conditions");
        let mut seed = 7_u32;
        let mut any = |below: u32| {
            seed = seed.wrapping_mul(0x915f_77f5).wrapping_add(1);
            (seed >> 16) % below
        };
        for _ in 0..300 {
            // Two things, about each of which most of the conditions say one of three things.
            let things: [Says; 2] = std::array::from_fn(|_| {
                let mut says: Says = vec![(None, 0)];
                for i in 0..whens.len() {
                    if any(4) > 0 {
                        says.push((Some(i), any(3) as usize));
                    }
                    if any(20) == 0 {
                        says.push((None, any(3) as usize));
                    }
                }
                says
            });
            let what = |on: &dyn Fn(usize) -> bool| [last(&things[0], on), last(&things[1], on)];
            let cases = all.cases(&things).expect("few cases");
            let wanted = [any(3) as usize, any(3) as usize];
            let rows: Vec<(Case, Option<bool>)> = cases
                .iter()
                .map(|case| (*case, Some(what(&|i| case.is_on(i)) == wanted)))
                .collect();
            let short = all.short(&rows);
            for (row, can_be) in choices(&whens).into_iter().enumerate() {
                if !can_be {
                    continue;
                }
                let on = |i: usize| row >> i & 1 == 1;
                let state = Case {
                    on: row as u128,
                    off: !row as u128 & 0x7f,
                };
                let its: Vec<&Case> = cases.iter().filter(|case| case.covers(state)).collect();
                assert!(!its.is_empty(), "{things:?} {row:b}");
                for case in its {
                    assert_eq!(what(&|i| case.is_on(i)), what(&on), "{things:?} {row:b}");
                }
                // The short condition holds in the same states.
                let holds: Vec<When> = (0..whens.len())
                    .map(|i| {
                        if on(i) {
                            whens[i].clone()
                        } else {
                            whens[i].not()
                        }
                    })
                    .collect();
                let is_wanted = can_meet(holds.iter().chain([&short]));
                assert_eq!(
                    is_wanted,
                    what(&on) == wanted,
                    "{things:?} {row:b} {short:?}"
                );
            }
        }
    }

    #[test]
    fn forty_conditions_have_few_cases() {
        let whens: Vec<When> = (0..40)
            .map(|i| When::fact(Fact::Attribute(ATTRIBUTES[i % 40])))
            .collect();
        let all = Conditions::new(&whens).expect("few conditions");
        // Every second one says something else.
        let says: Says = std::iter::once((None, 0))
            .chain((0..40).map(|i| (Some(i), i % 2)))
            .collect();
        let cases = all.cases(&[says.clone(), says.clone()]).expect("few cases");
        assert!(cases.len() < 1000, "{}", cases.len());
        let is_odd = |case: &Case| last(&says, &|i| case.is_on(i)) == 1;
        let rows: Vec<(Case, Option<bool>)> = cases
            .iter()
            .map(|case| (*case, Some(is_odd(case))))
            .collect();
        assert_eq!(all.short(&rows).0.len(), 20);
    }

    const ATTRIBUTES: [&str; 40] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
        "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
        "32", "33", "34", "35", "36", "37", "38", "39",
    ];
}
