//! Sums and extremes over children, including groups of which only a few facts are known.

use std::rc::Rc;

use mosaic_solver::{Formula, Rational, Term};

use super::{Child, Geometry, NodeId, RestId};
use crate::math::{Range, is_false};

/// A size of a child.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum What {
    /// 1, for counting.
    One,
    /// What it adds to the natural width of its parent.
    Natural,
    /// What it adds to the least width of its parent.
    Least,
    /// Its width.
    Width,
    /// Its height when nothing around it has a say.
    OwnHeight,
    /// What it adds to the height of a `Box`.
    HeightInBox,
    /// Its size on a line before space is shared: sideways or not.
    Held(bool),
    /// The size below which it doesn't shrink there.
    Floor(bool),
}

impl What {
    /// Whether it is the same at every width.
    fn goes_without_width(self) -> bool {
        matches!(self, Self::One | Self::Natural | Self::Least)
    }
}

/// Sums and maxima over the items of a group.
#[derive(Clone, Debug, Default)]
pub(crate) struct Loose {
    sums: Vec<Known>,
    most: Vec<Known>,
}

impl Loose {
    /// Forgets everything that follows from widths, and returns it.
    pub(super) fn take_part(&mut self) -> Self {
        let by_width = |list: &mut Vec<Known>| {
            let all = std::mem::take(list).into_iter();
            let (stays, goes) = all.partition(|known| known.what.goes_without_width());
            *list = stays;
            goes
        };
        Self {
            sums: by_width(&mut self.sums),
            most: by_width(&mut self.most),
        }
    }

    /// The opposite. What is known already stays.
    pub(super) fn put_back(&mut self, part: &Self) {
        for (list, more) in [(&mut self.sums, &part.sums), (&mut self.most, &part.most)] {
            for known in more {
                if list.iter().all(|own| own.what != known.what) {
                    list.push(known.clone());
                }
            }
        }
    }
}

/// A sum or maximum.
#[derive(Clone, Debug)]
struct Known {
    what: What,
    /// The size of the item that stands for all of them.
    item: Term,
    all: Term,
}

impl Geometry<'_> {
    fn value(&mut self, id: NodeId, what: What) -> Term {
        match what {
            What::One => 1.into(),
            What::Natural => self.contribution(id, true),
            What::Least => self.contribution(id, false),
            What::Width => self.width(id),
            What::OwnHeight => self.own_height(id),
            What::HeightInBox => self.height_in_box(id),
            What::Held(sideways) => self.item(id, sideways).held.clone(),
            What::Floor(sideways) => self.item(id, sideways).floor.clone(),
        }
    }

    /// The sum of a size over the children that are there. Sizes are never negative.
    pub(crate) fn sum_of(&mut self, children: &[Child], what: What) -> Term {
        let mut sum = Term::zero();
        for child in children {
            sum += match *child {
                Child::One(id) => {
                    let when = self.node(id).when.clone();
                    let value = self.value(id, what);
                    self.cx.only_if(&when, value)
                }
                Child::Rest(rest) => self.rest_sum(rest, what),
            };
        }
        sum
    }

    /// The largest value of a size among the children that are there, or 0.
    pub(crate) fn most_of(&mut self, children: &[Child], what: What) -> Term {
        let mut all = vec![Term::zero()];
        for child in children {
            all.push(match *child {
                Child::One(id) => {
                    let when = self.node(id).when.clone();
                    let value = self.value(id, what);
                    self.cx.only_if(&when, value)
                }
                Child::Rest(rest) => self.rest_most(rest, what),
            });
        }
        self.cx.max(all)
    }

    /// The nodes of one item of a group, each with its condition.
    pub(crate) fn like(&self, rest: RestId) -> Vec<(NodeId, Formula)> {
        let rest = self.rest(rest);
        rest.like
            .iter()
            .filter(|(id, when)| {
                !is_false(when) && self.node(*id).kind != mosaic_abi::NodeKind::Layer
            })
            .cloned()
            .collect()
    }

    fn known_of(&self, rest: RestId, what: What, sum: bool) -> Option<Term> {
        let known = self.loose.get(&rest)?;
        let list = if sum { &known.sums } else { &known.most };
        list.iter()
            .find(|known| known.what == what)
            .map(|known| known.all.clone())
    }

    /// Remembers a sum or maximum, and compares it with those of other sizes of the same items.
    ///
    /// One item stands for all of them: nothing is known about it that isn't true of each. So if one of its sizes is never more than
    /// another one, that holds for every item, and for all of them together.
    fn learn(&mut self, rest: RestId, new: Known, sum: bool) {
        let known = self.loose.entry(rest).or_default().clone();
        let list = if sum { &known.sums } else { &known.most };
        if new.all.as_constant().is_none() {
            for other in list {
                for (a, b) in [(&new, other), (other, &new)] {
                    let holds = self.cx.le(&a.item, &b.item);
                    if self.cx.surely(&holds) {
                        self.cx.fact(a.all.le(&b.all));
                    }
                }
            }
        }
        let known = Rc::make_mut(self.loose.entry(rest).or_default());
        let list = if sum {
            &mut known.sums
        } else {
            &mut known.most
        };
        list.push(new);
    }

    /// The size of an item, as a constant if it is the same for all items.
    fn settled(&mut self, item: Term) -> Term {
        let Range { lo, hi } = self.cx.range(&item);
        for limit in [lo, hi].into_iter().flatten() {
            if self.cx.surely(&item.eq(&limit)) {
                return limit.into();
            }
        }
        item
    }

    fn rest_sum(&mut self, rest: RestId, what: What) -> Term {
        if let Some(known) = self.known_of(rest, what, true) {
            return known;
        }
        let mut item = Term::zero();
        for (id, when) in self.like(rest) {
            let value = self.value(id, what);
            item += self.cx.only_if(&when, value);
        }
        let item = self.settled(item);
        let count = self.rest(rest).count.clone();
        let sum = if item.as_constant().is_some() {
            self.cx.mul(&count, &item)
        } else {
            let why = self
                .cx
                .note("the size of a list of items that aren't all equal");
            let sum = self.cx.loose_real(why, Range::from(0));
            let range = self.cx.range(&item);
            if let Some(least) = range.lo.filter(Rational::is_positive) {
                self.cx.fact(sum.ge(&count * least));
            }
            if let Some(most) = range.hi {
                self.cx.fact(sum.le(&count * most));
            }
            self.cx.fact(count.le(0).implies(sum.eq(0)));
            self.cx.fact(count.ge(1).implies(sum.ge(&item)));
            self.cx.fact(count.eq(1).implies(sum.eq(&item)));
            self.cx.alike(sum.clone(), count.clone(), item.clone());
            sum
        };
        let all = sum.clone();
        self.learn(rest, Known { what, item, all }, true);
        // Nobody is smaller than its least size, so neither are all together.
        if let What::Held(sideways) = what {
            let floor = self.rest_sum(rest, What::Floor(sideways));
            self.cx.fact(floor.le(&sum));
        }
        sum
    }

    fn rest_most(&mut self, rest: RestId, what: What) -> Term {
        if let Some(known) = self.known_of(rest, what, false) {
            return known;
        }
        let mut each = vec![Term::zero()];
        for (id, when) in self.like(rest) {
            let value = self.value(id, what);
            each.push(self.cx.only_if(&when, value));
        }
        let item = self.cx.max(each);
        let item = self.settled(item);
        let count = self.rest(rest).count.clone();
        let any = self.cx.le(&1.into(), &count);
        let most = if item.as_constant().is_some() {
            self.cx.only_if(&any, item.clone())
        } else {
            let why = self.cx.note("the largest item of a list");
            let range = self.cx.range(&item);
            let most = self.cx.loose_real(
                why,
                Range {
                    lo: Some(Rational::ZERO),
                    hi: range.hi,
                },
            );
            if let Some(least) = range.lo {
                self.cx.fact(any.clone().implies(most.ge(least)));
            }
            self.cx.fact(any.implies(most.ge(&item)));
            self.cx.usual.push(count.ge(1).implies(most.eq(&item)));
            self.cx.fact(count.le(0).implies(most.eq(0)));
            self.cx.fact(count.eq(1).implies(most.eq(&item)));
            most
        };
        let all = most.clone();
        self.learn(rest, Known { what, item, all }, false);
        most
    }
}
