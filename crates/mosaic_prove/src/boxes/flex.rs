//! Sharing space along a line, as `mosaic_layout::flex` does it.
//!
//! What that algorithm finds has a short description. Every view has a base size, limits, a weight for growing and a part that can shrink.
//! If the sizes at the base, within the limits, leave space, then there is a number `growth` with
//!
//! ```text
//! size = clamp(base + growth * weight)        0 <= growth <= first_free
//! sum of sizes = space, or growth = first_free
//! ```
//!
//! where `first_free` is what is left with everything that grows at its base. (With weights that add up to 1 or more, `growth` only gets
//! there when nothing can grow any more.) If they need more than the space, there is a `shrinking` from 0 to 1 with
//!
//! ```text
//! size = clamp(base - shrinking * inner)
//! sum of sizes = space, or shrinking = 1, where everything has its least size
//! ```

use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_solver::{Formula, Rational, Term};

use super::{
    Child, Ext, Geometry, Limit, NodeId, RestId, Within,
    rest::What,
    wants::{Model, Tall},
};
use crate::math::{Range, is_false};

/// A view on a line, before sharing.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    /// Size it starts from.
    pub base: Term,
    /// The part of `base` that isn't padding or border.
    inner: Term,
    /// Size when nothing is shared.
    pub held: Term,
    /// Size below which it doesn't shrink. Not more than `held`.
    pub floor: Term,
    /// Lower limit, which may be more than `base`.
    min: Term,
    max: super::Limit,
    /// Weight for growing.
    grow: Term,
    /// It can become smaller than `held`.
    shrinks: Formula,
    /// Its upper limit is below `base`, so it doesn't grow.
    capped: Formula,
}

/// How a parent shares its space.
#[derive(Clone, Debug)]
pub(crate) struct Shares {
    /// The size of each child, in the order of [`Geometry::inside`]. For a group, of all its items together.
    pub sizes: Vec<Term>,
    /// What is left over: negative if things don't fit.
    pub free: Term,
    growing: Formula,
}

/// More than rounding does to a sum of weights, and less than what can be seen of it.
fn nearly_nothing() -> Rational {
    Rational::new(1, 1 << 20)
}

/// The most views with weights that are compared with each other.
const MOST_COMPARED: usize = 6;

impl Geometry<'_> {
    /// A child of a row or column, before sharing.
    pub(crate) fn item(&mut self, id: NodeId, sideways: bool) -> Rc<Item> {
        if let Some(item) = self.items.get(&(id, sideways)) {
            return item.clone();
        }
        let item = Rc::new(if self.is_unknown(id) {
            // Whatever it does, the others get the space that it leaves. So it may as well have a size of its own, the one that it has in the end.
            let size = if !sideways && self.sets_its_height(id) {
                self.own_height(id)
            } else {
                let why = self.cx.note("the size of something unknown");
                self.cx.loose_real(why, Range::from(0))
            };
            Item {
                base: size.clone(),
                inner: Term::zero(),
                held: size.clone(),
                floor: size.clone(),
                min: size,
                max: super::Limit::unset(),
                grow: Term::zero(),
                shrinks: Formula::FALSE,
                capped: Formula::FALSE,
            }
        } else if sideways {
            self.line_item(id)
        } else {
            self.column_item(id)
        });
        self.items.insert((id, sideways), item.clone());
        item
    }

    fn make_item(
        &mut self,
        (base, inset): (Term, Term),
        least: Term,
        max: super::Limit,
        (grow, shrinks): (Term, Formula),
    ) -> Item {
        let inner = self.cx.positive(&base - &inset);
        let base = self.cx.max([base, inset.clone()]);
        let min = self.cx.max([least, inset]);
        let held = max.at_most(&mut self.cx, base.clone());
        let held = self.cx.max([held, min.clone()]);
        let capped = max.set.clone() & self.cx.lt(&held, &base);
        let can = shrinks & self.cx.lt(&min, &base) & self.cx.lt(&Term::zero(), &inner);
        let floor = if is_false(&can) {
            held.clone()
        } else {
            let lowest = self.cx.min([min.clone(), held.clone()]);
            self.cx.ite(&can, lowest, held.clone())
        };
        Item {
            base,
            inner,
            held,
            floor,
            min,
            max,
            grow,
            shrinks: can,
            capped,
        }
    }

    /// A child of a row, a flow or a sideways scroll.
    pub(crate) fn line_item(&mut self, id: NodeId) -> Item {
        let parent = self.node(id).parent.expect("on a line");
        let scrolls = self.model(parent).scrolls();
        let wants = self.wants(id);
        let style = self.style(id);
        let inset = self.frame_x(id);
        let picture = self.is_image(id) || self.is_icon(id);
        let around = if style.max_width.is_length() && style.min_width.is_length() {
            Term::zero()
        } else {
            self.room_x(parent)
        };
        let mut max = self.limit_x(id, &style.max_width, Within::Space(&around));
        let min = self.limit_x(id, &style.min_width, Within::Space(&around));
        let is_text = self.node(id).kind == NodeKind::Text;
        if (self.is_image(id) || is_text) && !scrolls {
            // It matters where a flow breaks its lines, and a `Text` breaks a word that is longer than its line.
            let space = self.room_x(parent);
            let flexible = wants.x.is(|x| !matches!(x, Ext::Px(_) | Ext::Part(_)));
            let set = max.set.clone() | &flexible;
            max = Limit::length(set, max.or(&mut self.cx, space));
        }
        let base = self.pick(&wants.x, |g, x| match x {
            Ext::Px(v) => v.clone(),
            Ext::Part(p) => {
                let space = g.room_x(parent);
                g.cx.mul(p, &space)
            }
            Ext::Fill(_) if scrolls && !is_false(&style.min_width.set) => {
                let natural = g.content_width(id, true);
                g.cx.ite(&style.min_width.set, natural, Term::zero())
            }
            Ext::Fill(_) => Term::zero(),
            Ext::Auto | Ext::Hug => g.content_width(id, true),
        });
        let otherwise = if crate::math::is_true(&style.min_width.set) {
            Term::zero()
        } else {
            self.pick(&wants.x, |g, x| match x {
                Ext::Px(_) | Ext::Part(_) => Term::zero(),
                Ext::Fill(_) if scrolls => g.content_width(id, true),
                _ if picture => Term::zero(),
                _ => {
                    let least = g.content_width(id, false);
                    max.at_most(&mut g.cx, least)
                }
            })
        };
        let least = min.or(&mut self.cx, otherwise);
        let grow = self.pick(&wants.x, |_, x| match x {
            Ext::Fill(weight) => weight.clone(),
            _ => Term::zero(),
        });
        let shrinks = if scrolls {
            Formula::FALSE
        } else {
            wants.x.is(|x| !matches!(x, Ext::Px(_) | Ext::Part(_)))
        };
        self.make_item((base, inset), least, max, (grow, shrinks))
    }

    /// A child of a column or a vertical scroll, or the root.
    fn column_item(&mut self, id: NodeId) -> Item {
        let parent = self.node(id).parent;
        let scrolls = parent.is_some_and(|p| self.model(p).scrolls());
        let given = self.room_given(parent);
        let wants = self.wants(id);
        let style = self.style(id);
        let inset = self.frame_y(id);
        let shrinks = if scrolls {
            Formula::FALSE
        } else {
            self.can_shrink(id)
        };
        let base = self.pick(&wants.y, |g, y| match y {
            Tall::Px(v) => v.clone(),
            Tall::Part(p) => {
                let part = if is_false(&given) {
                    Term::zero()
                } else {
                    let space = g.room_y(parent);
                    g.cx.mul(p, &space)
                };
                let natural = g.natural_if(id, &!&given);
                g.cx.ite(&given, part, natural)
            }
            Tall::Fill(_) => {
                let from_nothing = if scrolls {
                    given.clone() & !&style.min_height.set
                } else {
                    given.clone()
                };
                let natural = g.natural_if(id, &!&from_nothing);
                g.cx.ite(&from_nothing, Term::zero(), natural)
            }
            _ => g.content_height(id),
        });
        let icon = self.is_icon(id);
        let limited = crate::math::is_true(&style.min_height.set);
        let otherwise = self.pick(&wants.y, |g, y| match y {
            Tall::Px(_) | Tall::Part(_) | Tall::ByWidth => Term::zero(),
            _ if icon || limited => Term::zero(),
            _ => {
                let natural = g.natural_if(id, &!&shrinks);
                let whole = style.max_height.at_most(&mut g.cx, natural);
                let least = g.least_height(id);
                let least = style.max_height.at_most(&mut g.cx, least);
                g.cx.ite(&shrinks, least, whole)
            }
        });
        let least = style.min_height.or(&mut self.cx, otherwise);
        let grow = self.pick(&wants.y, |_, y| match y {
            Tall::Fill(weight) => weight.clone(),
            _ => Term::zero(),
        });
        let flexes = if scrolls {
            Formula::FALSE
        } else {
            wants.fills_y() | (wants.y.is(|y| matches!(y, Tall::Auto | Tall::Hug)) & shrinks)
        };
        self.make_item(
            (base, inset),
            least,
            style.max_height.clone(),
            (grow, flexes),
        )
    }

    /// The least width that some children of `parent` need inside of it: together in a row, and each one elsewhere. In a row, that is either
    /// what they shrink to (`shrunk`), or what they ask for in the least width of the row.
    pub(crate) fn need_inside(&mut self, parent: NodeId, children: &[Child], shrunk: bool) -> Term {
        if self.model(parent) != Model::Row {
            return self.most_of(children, What::Least);
        }
        let what = if shrunk {
            What::Floor(true)
        } else {
            What::Least
        };
        let gap = self.style(parent).gap.clone();
        self.sum_of(children, what) + self.gaps(children, &gap)
    }

    /// What the others in a row need at least beside `id`, with the gaps. 0 outside of rows.
    pub(crate) fn need_beside(&mut self, id: NodeId, shrunk: bool) -> Term {
        let Some(parent) = self.node(id).parent else {
            return Term::zero();
        };
        let children = self.inside(parent);
        if self.model(parent) != Model::Row || children.len() < 2 {
            return Term::zero();
        }
        let own = if shrunk {
            self.item(id, true).floor.clone()
        } else {
            self.contribution(id, false)
        };
        self.need_inside(parent, &children, shrunk) - own
    }

    /// The height of the content, or 0 if it only matters in a case that can't be.
    fn natural_if(&mut self, id: NodeId, when: &Formula) -> Term {
        if is_false(when) {
            Term::zero()
        } else {
            self.content_height(id)
        }
    }

    /// How `parent` divides its width or height among its children. `None` stands for the window around the root.
    pub(crate) fn shares(
        &mut self,
        parent: Option<NodeId>,
        sideways: bool,
        top: NodeId,
    ) -> Rc<Shares> {
        let key = (parent.unwrap_or(top), sideways, parent.is_none());
        if let Some(shares) = self.shares.get(&key) {
            return shares.clone();
        }
        let children = match parent {
            Some(parent) => self.inside(parent),
            None => vec![Child::One(top)],
        };
        let space = if sideways {
            self.room_x(parent.expect("roots aren't on a line"))
        } else {
            self.room_y(parent)
        };
        let gaps = match parent {
            Some(id) if self.model(id) != Model::Layer => {
                let gap = self.style(id).gap.clone();
                self.gaps(&children, &gap)
            }
            _ => Term::zero(),
        };
        let shares = Rc::new(self.resolve(&children, space - gaps, sideways));
        self.shares.insert(key, shares.clone());
        shares
    }

    fn resolve(&mut self, children: &[Child], space: Term, sideways: bool) -> Shares {
        let mut held = Vec::new();
        let mut growers = Vec::new();
        let mut shrinkers = Vec::new();
        for (i, child) in children.iter().enumerate() {
            held.push(self.sum_of(std::slice::from_ref(child), What::Held(sideways)));
            let members = match *child {
                Child::One(id) => vec![(id, self.node(id).when.clone())],
                Child::Rest(rest) => self.like(rest),
            };
            for (id, when) in members {
                let item = self.item(id, sideways);
                let grows = when.clone() & self.cx.lt(&Term::zero(), &item.grow);
                if !is_false(&grows) && growers.last() != Some(&i) {
                    growers.push(i);
                }
                if !is_false(&(when & &item.shrinks)) && shrinkers.last() != Some(&i) {
                    shrinkers.push(i);
                }
            }
        }
        let total: Term = held.iter().sum();
        let free = &space - &total;
        let growing = if growers.is_empty() {
            Formula::FALSE
        } else {
            self.cx.lt(&total, &space)
        };
        let shrinking = if shrinkers.is_empty() {
            Formula::FALSE
        } else {
            self.cx.lt(&space, &total)
        };
        let grown = if is_false(&growing) {
            held.clone()
        } else {
            self.grown(children, &growers, &held, &space, &growing, sideways)
        };
        let shrunk = if is_false(&shrinking) {
            held.clone()
        } else {
            self.shrunk(children, &shrinkers, &held, &space, &shrinking, sideways)
        };
        let mut sizes = Vec::new();
        for (i, held) in held.into_iter().enumerate() {
            let less = self.cx.ite(&shrinking, shrunk[i].clone(), held);
            sizes.push(self.cx.ite(&growing, grown[i].clone(), less));
        }
        let free = if growers.is_empty() && shrinkers.is_empty() {
            free
        } else {
            &space - sizes.iter().sum::<Term>()
        };
        Shares {
            sizes,
            free,
            growing,
        }
    }

    fn grown(
        &mut self,
        children: &[Child],
        growers: &[usize],
        held: &[Term],
        space: &Term,
        growing: &Formula,
        sideways: bool,
    ) -> Vec<Term> {
        let mut sizes = held.to_vec();
        if self.has_small_weights(children, growers, sideways)
            && self
                .nodes_of(children)
                .iter()
                .any(|id| self.is_unknown(*id))
        {
            // Something unknown may have a weight too, which matters where all of them together are less than 1.
            let why = self.cx.note("how something unknown shares space");
            for &i in growers {
                let size = self.cx.loose_real(why, Range::from(0));
                self.cx.fact_when(growing, size.ge(&held[i]));
                sizes[i] = size;
            }
            let sum: Term = sizes.iter().sum();
            self.cx.fact_when(growing, sum.le(space));
            return sizes;
        }
        if let &[only] = growers
            && let Child::One(id) = children[only]
        {
            // It gets everything that is left, or a part of that if its weight is less than 1.
            let item = self.item(id, sideways);
            let others: Term = (0..held.len())
                .filter(|i| *i != only)
                .map(|i| &held[i])
                .sum();
            let first_free = space - others - &item.base;
            let part = self.cx.min([item.grow.clone(), 1.into()]);
            let more = self.cx.mul(&first_free, &part);
            let grown = self.limited(&item, &item.base + more);
            // Something above its upper limit already, or without a weight, stays.
            let stays = self.cx.le(&item.grow, &Term::zero()) | &item.capped;
            let size = self.cx.ite(&stays, item.held.clone(), grown);
            let when = self.node(id).when.clone();
            sizes[only] = self.cx.only_if(&when, size);
            return sizes;
        }
        let why = self
            .cx
            .note("how several views share the space that is left");
        let growth = self.cx.loose_real(why, Range::from(0));
        let mut first_free = space.clone();
        let (mut all_weights, mut all_more) = (Term::zero(), Term::zero());
        let mut each_more = Vec::new();
        for (i, child) in children.iter().enumerate() {
            let Child::One(id) = *child else {
                // At least its items are never above what they had.
                first_free -= &held[i];
                if growers.contains(&i) {
                    let size = self.cx.loose_real(why, Range::from(0));
                    self.cx.fact_when(growing, size.ge(&held[i]));
                    sizes[i] = size;
                }
                continue;
            };
            if !growers.contains(&i) {
                first_free -= &held[i];
                continue;
            }
            let item = self.item(id, sideways);
            let stays = self.cx.le(&item.grow, &Term::zero()) | &item.capped;
            let when = self.node(id).when.clone();
            let start = self.cx.ite(&stays, item.held.clone(), item.base.clone());
            first_free -= self.cx.only_if(&when, start);
            let more = self.cx.mul(&growth, &item.grow);
            all_weights += &item.grow;
            all_more += &more;
            each_more.push((item.grow.clone(), more.clone()));
            let grown = self.limited(&item, &item.base + more);
            let size = self.cx.ite(&stays, item.held.clone(), grown);
            sizes[i] = self.cx.only_if(&when, size);
        }
        // Less is known about each product than about their sum, if the weights are parts of a whole such as `x` and `1 - x`.
        let together = self.cx.mul(&growth, &all_weights);
        self.cx.fact(all_more.eq(&together));
        self.parts_of_a_whole(&growth, &all_weights, &all_more);
        self.larger_gets_more(&each_more);
        let sum: Term = sizes.iter().sum();
        self.cx.fact_when(growing, sum.le(space));
        let has_group = growers
            .iter()
            .any(|i| matches!(children[*i], Child::Rest(_)));
        if !has_group {
            self.cx.fact_when(growing, growth.le(&first_free));
            self.cx
                .fact_when(growing, sum.eq(space) | growth.eq(&first_free));
            return sizes;
        }
        // Something with a whole share and no upper limit takes all that is left.
        let mut takes_all = Vec::new();
        for child in children {
            let (members, there) = match *child {
                Child::One(id) => (vec![(id, self.node(id).when.clone())], Formula::TRUE),
                Child::Rest(rest) => {
                    let count = self.rest(rest).count.clone();
                    (self.like(rest), self.cx.le(&1.into(), &count))
                }
            };
            for (id, when) in members {
                let item = self.item(id, sideways);
                let whole = self.cx.le(&1.into(), &item.grow);
                takes_all.push(there.clone() & when & whole & !&item.max.set);
            }
        }
        let takes_all = Formula::or(takes_all);
        self.cx.fact_when(growing, takes_all.implies(sum.eq(space)));
        sizes
    }

    /// Weights such as `x` and `1.0 - x` are 1 together, except for rounding, and so is their part of what is left.
    fn parts_of_a_whole(&mut self, growth: &Term, all_weights: &Term, all_more: &Term) {
        if all_weights.as_constant().is_some() {
            return;
        }
        let (less, more) = (
            Rational::ONE - nearly_nothing(),
            Rational::ONE + nearly_nothing(),
        );
        let is_whole = all_weights.ge(less.clone()) & all_weights.le(more.clone());
        let growth = |by: Rational| growth.clone() * by;
        let gets_all = all_more.ge(growth(less)) & all_more.le(growth(more));
        self.cx.fact(is_whole.implies(gets_all));
    }

    /// `shares` has pairs of a weight and its product with a growth that isn't negative. Between two weights that aren't constant this is
    /// more than what is known about each product.
    fn larger_gets_more(&mut self, shares: &[(Term, Term)]) {
        if shares.len() > MOST_COMPARED {
            return;
        }
        for (i, (a, more_a)) in shares.iter().enumerate() {
            for (b, more_b) in &shares[i + 1..] {
                if (a - b).as_constant().is_none() {
                    self.cx.fact(a.le(b).implies(more_a.le(more_b)));
                    self.cx.fact(b.le(a).implies(more_b.le(more_a)));
                }
            }
        }
    }

    fn nodes_of(&self, children: &[Child]) -> Vec<NodeId> {
        let mut all = Vec::new();
        for child in children {
            match *child {
                Child::One(id) => all.push(id),
                Child::Rest(rest) => all.extend(self.like(rest).into_iter().map(|(id, _)| id)),
            }
        }
        all
    }

    /// Whether something that grows may have a weight below 1.
    fn has_small_weights(&mut self, children: &[Child], growers: &[usize], sideways: bool) -> bool {
        let one = mosaic_solver::Rational::ONE;
        growers.iter().any(|i| {
            self.nodes_of(&children[*i..=*i]).into_iter().any(|id| {
                let item = self.item(id, sideways);
                let zero = item.grow.as_constant().is_some_and(|g| g.is_zero());
                !zero && self.cx.range(&item.grow).lo.is_none_or(|lo| lo < one)
            })
        })
    }

    fn shrunk(
        &mut self,
        children: &[Child],
        shrinkers: &[usize],
        held: &[Term],
        space: &Term,
        shrinking: &Formula,
        sideways: bool,
    ) -> Vec<Term> {
        let mut sizes = held.to_vec();
        if let &[only] = shrinkers {
            // It gives everything that is missing, as far as it can.
            let floor = self.sum_of(&children[only..=only], What::Floor(sideways));
            let others: Term = (0..held.len())
                .filter(|i| *i != only)
                .map(|i| &held[i])
                .sum();
            sizes[only] = self.cx.max([space - others, floor]);
            return sizes;
        }
        let why = self
            .cx
            .note("how several views share the space that is missing");
        let shrunk = self.cx.loose_real(why, Range::new(0, 1));
        let mut floors = Term::zero();
        for (i, child) in children.iter().enumerate() {
            if !shrinkers.contains(&i) {
                floors += &held[i];
                continue;
            }
            let floor = self.sum_of(std::slice::from_ref(child), What::Floor(sideways));
            floors += &floor;
            let exact = match *child {
                Child::One(id) => {
                    let item = self.item(id, sideways);
                    (item.inner.as_constant().is_some() || self.cx.choices(&item.inner).is_some())
                        .then_some((id, item))
                }
                Child::Rest(_) => None,
            };
            sizes[i] = if let Some((id, item)) = exact {
                let less = self.cx.mul(&shrunk, &item.inner);
                let size = self.limited(&item, &item.base - less);
                let size = self.cx.ite(&item.shrinks, size, item.held.clone());
                let when = self.node(id).when.clone();
                self.cx.only_if(&when, size)
            } else {
                let size = self.cx.loose_real(why, Range::from(0));
                self.cx.fact_when(shrinking, size.ge(&floor));
                self.cx.fact_when(shrinking, size.le(&held[i]));
                size
            };
        }
        let sum: Term = sizes.iter().sum();
        self.cx.fact_when(shrinking, sum.ge(space));
        self.cx
            .fact_when(shrinking, sum.eq(space) | sum.eq(&floors));
        sizes
    }

    fn limited(&mut self, item: &Item, size: Term) -> Term {
        let size = item.max.at_most(&mut self.cx, size);
        self.cx.max([size, item.min.clone()])
    }

    /// The size of one child of a row or column.
    pub(crate) fn share(&mut self, id: NodeId, sideways: bool) -> Term {
        let parent = self.node(id).parent;
        let shares = self.shares(parent, sideways, id);
        let Some(parent) = parent else {
            return shares.sizes[0].clone();
        };
        for (i, child) in self.inside(parent).into_iter().enumerate() {
            match child {
                Child::One(one) if one == id => {
                    let size = shares.sizes[i].clone();
                    // Without the condition that it is there, which every question about it brings along.
                    return self.without_presence(id, size, sideways, &shares);
                }
                Child::Rest(rest) if self.rest(rest).like.iter().any(|(n, _)| *n == id) => {
                    return self.share_in_group(id, rest, i, sideways, &shares);
                }
                _ => {}
            }
        }
        unreachable!("every child but layers is on the line")
    }

    /// `size` is 0 where the view isn't there. Where it can't shrink or grow, its size is simpler than that.
    fn without_presence(
        &mut self,
        id: NodeId,
        size: Term,
        sideways: bool,
        shares: &Shares,
    ) -> Term {
        let item = self.item(id, sideways);
        let fixed = is_false(&item.shrinks)
            && (item.grow.as_constant().is_some_and(|g| g.is_zero()) || is_false(&shares.growing));
        if fixed { item.held.clone() } else { size }
    }

    /// The size of a view that stands for any item of a group.
    fn share_in_group(
        &mut self,
        id: NodeId,
        rest: RestId,
        at: usize,
        sideways: bool,
        shares: &Shares,
    ) -> Term {
        let item = self.item(id, sideways);
        let grows = self.cx.lt(&Term::zero(), &item.grow) & &shares.growing;
        if is_false(&item.shrinks) && is_false(&grows) {
            return item.held.clone();
        }
        let why = self.cx.note("how the items of a list share space");
        let size = self.cx.loose_real(why, Range::from(0));
        self.cx.fact(size.ge(&item.floor));
        self.cx.fact((!&item.shrinks).implies(size.ge(&item.held)));
        self.cx.fact((!&grows).implies(size.le(&item.held)));
        let there = self.cx.le(&1.into(), &self.rest(rest).count.clone()) & &self.node(id).when;
        self.cx.fact(there.implies(size.le(&shares.sizes[at])));
        if !is_false(&item.max.set) {
            let most = self.cx.max([item.max.value.clone(), item.min.clone()]);
            self.cx.fact(item.max.set.clone().implies(size.le(most)));
        }
        size
    }
}
