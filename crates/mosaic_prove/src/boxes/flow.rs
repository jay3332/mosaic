//! Rows that wrap.
//!
//! Views go on a line as long as they fit, so whether one starts a new line depends on all before it. For a few views this is modelled
//! exactly, with a condition for each that says whether it starts a line. For more, or for a list, it is only known that everything is
//! inside.

use std::rc::Rc;

use mosaic_abi::Justify;
use mosaic_solver::{Formula, Rational, Term};

use super::{
    Child, Geometry, NodeId,
    rest::What,
    tolerance,
    wants::{Place, Tall},
};
use crate::math::{Range, is_false, is_true};

/// The most views that are followed one by one.
const MOST: usize = 12;

/// Where the views of a flow are, relative to its content box.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lines {
    slots: Vec<Slot>,
    height: Term,
}

#[derive(Clone, Debug)]
struct Slot {
    id: NodeId,
    x: Term,
    /// Top of its line.
    top: Term,
    /// Height of its line.
    height: Term,
}

impl Geometry<'_> {
    /// Width of a child of a flow.
    pub(crate) fn flow_width(&mut self, id: NodeId) -> Term {
        let parent = self.node(id).parent.expect("in a flow");
        let space = self.room_x(parent);
        let item = self.item(id, true);
        // Alone on its line it gives way if it has to. Otherwise the line is not longer than the space.
        let least = self.cx.min([item.held.clone(), space.clone()]);
        let least = self.cx.max([least, item.floor.clone()]);
        let grows = self.wants(id).fills_x();
        if is_false(&grows) {
            return least;
        }
        let why = self.cx.note("how a line of a `Flow` shares its space");
        let width = self.cx.loose_real(why, Range::from(0));
        self.cx.fact(width.ge(&least));
        self.cx.fact((!&grows).implies(width.eq(&least)));
        let most = self.cx.max([space, least]);
        self.cx.fact(width.le(most));
        width
    }

    fn flow(&mut self, id: NodeId) -> Rc<Lines> {
        if let Some(lines) = self.flows.get(&id) {
            return lines.clone();
        }
        let children = self.inside(id);
        let mut parts = false;
        for child in self.nodes_inside(id) {
            let wants = self.wants(child);
            parts |= wants.y.iter().any(|(_, y)| matches!(y, Tall::Part(_)));
        }
        let singles = self.singles(id);
        let exact = !parts && children.len() <= MOST && singles.len() == children.len();
        let lines = Rc::new(if exact {
            self.follow_lines(id, &singles)
        } else {
            self.lines_somewhere(id, parts)
        });
        self.flows.insert(id, lines.clone());
        lines
    }

    /// With `parts`, some heights are parts of the height of the flow, so that lines are placed with other heights than those that it was
    /// measured with.
    fn lines_somewhere(&mut self, id: NodeId, parts: bool) -> Lines {
        let why = self.cx.note("the lines of a `Flow` with many views");
        let children = self.inside(id);
        let space = self.room_x(id);
        let height = self.cx.loose_real(why, Range::from(0));
        let most = self.most_of(&children, What::OwnHeight);
        self.cx.fact(height.ge(most));
        let mut slots: Vec<Slot> = Vec::new();
        for child in self.nodes_inside(id) {
            let width = self.width(child);
            let own = self.own_height(child);
            let mut real = || self.cx.loose_real(why, Range::from(0));
            let (x, top, line) = (real(), real(), real());
            let end = self.cx.max([space.clone(), width.clone()]);
            self.cx.fact((&x + width).le(end));
            let is_there = self.node(child).when.clone() & &self.in_group(id, child);
            if !parts {
                self.cx.fact(line.ge(own));
                self.cx.fact(is_there.implies((&top + &line).le(&height)));
            }
            slots.push(Slot {
                id: child,
                x,
                top,
                height: line,
            });
        }
        if !parts {
            self.keep_order(id, &slots);
            self.limit_lines(id, &height);
        }
        Lines { slots, height }
    }

    /// The lines are as high as one below the other at most, and as the highest view where all are on one line. Lined up baselines can need
    /// more than that.
    fn limit_lines(&mut self, id: NodeId, height: &Term) {
        let mut baseline = Formula::FALSE;
        for child in self.nodes_inside(id) {
            baseline = baseline | self.place_y(child).is(|p| *p == Place::Baseline);
        }
        if is_true(&baseline) {
            return;
        }
        let children = self.inside(id);
        let style = self.style(id);
        let line_gap = style.line_gap.or(&mut self.cx, style.gap.clone());
        let all = self.sum_of(&children, What::OwnHeight) + self.gaps(&children, &line_gap);
        self.cx.fact(&baseline | height.le(all));
        let one = self.sum_of(&children, What::Held(true)) + self.gaps(&children, &style.gap);
        let space = self.room_x(id);
        let fits = self.cx.le(&one, &space);
        let most = self.most_of(&children, What::OwnHeight);
        self.cx.fact(baseline | !fits | height.le(most));
    }

    /// Of two views, the second one is further along the same line or on a later one.
    fn keep_order(&mut self, id: NodeId, slots: &[Slot]) {
        let style = self.style(id);
        let gap = style.gap.clone();
        let line_gap = style.line_gap.or(&mut self.cx, gap.clone());
        // Views that stand for any item of the same list are in no known order.
        let mut lists = Vec::new();
        for (index, child) in self.inside(id).into_iter().enumerate() {
            match child {
                Child::One(id) => lists.push((id, index)),
                Child::Rest(rest) => {
                    lists.extend(self.like(rest).into_iter().map(|(id, _)| (id, index)));
                }
            }
        }
        let list = |id: NodeId| lists.iter().find(|(n, _)| *n == id).map(|(_, i)| *i);
        for (i, first) in slots.iter().enumerate().take(MOST) {
            let end = &first.x + self.width(first.id) + &gap;
            let below = &first.top + &first.height + &line_gap;
            for second in slots.iter().take(MOST).skip(i + 1) {
                if list(first.id) == list(second.id) {
                    continue;
                }
                let both = [first.id, second.id]
                    .map(|child| self.node(child).when.clone() & &self.in_group(id, child));
                let beside =
                    end.le(&second.x) & first.top.eq(&second.top) & first.height.eq(&second.height);
                let either = beside | below.le(&second.top);
                self.cx.fact_when(&Formula::and(both), either);
            }
        }
    }

    /// When the group that a node stands for isn't empty.
    pub(crate) fn in_group(&self, parent: NodeId, id: NodeId) -> Formula {
        for child in self.inside(parent) {
            if let Child::Rest(rest) = child {
                let rest = self.rest(rest);
                if rest.like.iter().any(|(n, _)| *n == id) {
                    return self.cx.le(&1.into(), &rest.count);
                }
            }
        }
        Formula::TRUE
    }

    fn follow_lines(&mut self, id: NodeId, children: &[NodeId]) -> Lines {
        let style = self.style(id);
        let space = self.room_x(id);
        let gap = style.gap.clone();
        let line_gap = style.line_gap.or(&mut self.cx, gap.clone());
        let slack = tolerance() * Rational::from(2);
        // What is known after the views so far.
        let mut any = Formula::FALSE;
        let mut used = Term::zero();
        let mut end = Term::zero();
        let mut top = Term::zero();
        let mut run = Term::zero();
        let mut slots = Vec::new();
        let mut starts = Vec::new();
        for &child in children {
            let when = self.node(child).when.clone();
            let held = self.item(child, true).held.clone();
            let width = self.width(child);
            let mut height = self.own_height(child);
            if !is_false(&self.place_y(child).is(|p| *p == Place::Baseline)) {
                let why = self.cx.note("the baselines on the lines of a `Flow`");
                let more = self.cx.loose_real(why, Range::from(0));
                height += more;
            }
            let with = &used + &gap + &held;
            let too_long = self.cx.lt(&(&space + slack.clone()), &with);
            let maybe = self.cx.lt(&space, &with);
            let breaks =
                if matches!(too_long, Formula::Const(_)) && matches!(maybe, Formula::Const(_)) {
                    too_long
                } else {
                    let why = self
                        .cx
                        .note("rounding where a line is as long as its space");
                    let either = self.cx.loose_truth(why);
                    too_long | (maybe & either)
                };
            let start = !&any | breaks;
            let next_top = &top + &run + &line_gap;
            let below = self.cx.ite(&start, next_top, top.clone());
            let my_top = self.cx.ite(&any, below, Term::zero());
            let x = self.cx.ite(&start, Term::zero(), &end + &gap);
            let my_used = self.cx.ite(&start, held, with);
            let higher = self.cx.max([run.clone(), height.clone()]);
            let my_run = self.cx.ite(&start, height, higher);
            let my_end = &x + &width;
            let most = self.cx.max([space.clone(), width]);
            self.cx.fact(my_end.le(most + slack.clone()));
            slots.push(Slot {
                id: child,
                x,
                top: my_top.clone(),
                height: my_run.clone(),
            });
            starts.push((when.clone(), start));
            used = self.cx.ite(&when, my_used, used);
            end = self.cx.ite(&when, my_end, end);
            top = self.cx.ite(&when, my_top, top);
            run = self.cx.ite(&when, my_run, run);
            any = any | when;
        }
        // The height of a line is known at its last view.
        let mut continues = Formula::FALSE;
        let mut line = Term::zero();
        for (slot, (when, start)) in slots.iter_mut().zip(&starts).rev() {
            slot.height = self.cx.ite(&continues, line.clone(), slot.height.clone());
            continues = Formula::ite(when.clone(), !start, continues);
            line = self.cx.ite(when, slot.height.clone(), line);
        }
        if style.justify.only() != Some(&Justify::Start) {
            self.spread_lines(&mut slots, &starts, &space, &gap);
        }
        Lines {
            slots,
            height: top + run,
        }
    }

    /// Moves views along their lines, by an unknown distance that keeps their order.
    fn spread_lines(
        &mut self,
        slots: &mut [Slot],
        starts: &[(Formula, Formula)],
        space: &Term,
        gap: &Term,
    ) {
        let why = self.cx.note("`justify` on the lines of a `Flow`");
        for i in 0..slots.len() {
            let width = self.width(slots[i].id);
            let moved = self.cx.loose_real(why, Range::from(0));
            self.cx.fact(moved.ge(&slots[i].x));
            let end = self.cx.max([space.clone(), &slots[i].x + &width]);
            self.cx.fact((&moved + &width).le(end));
            slots[i].x = moved;
            // Everything between the last start of a line and this view is on the same line.
            let mut same_line = Formula::TRUE;
            for before in (0..i).rev() {
                let (when, start) = &starts[before + 1];
                same_line = same_line & !(when.clone() & start);
                if is_false(&same_line) {
                    break;
                }
                let there = starts[before].0.clone() & &starts[i].0 & &same_line;
                let other = &slots[before].x + self.width(slots[before].id) + gap;
                self.cx.fact(there.implies(other.le(&slots[i].x)));
            }
        }
    }

    pub(crate) fn flow_height(&mut self, id: NodeId) -> Term {
        self.flow(id).height.clone()
    }

    fn slot(&mut self, id: NodeId, parent: NodeId) -> Slot {
        let lines = self.flow(parent);
        let slot = lines.slots.iter().find(|slot| slot.id == id);
        slot.expect("every child but layers has a place").clone()
    }

    pub(crate) fn flow_x(&mut self, id: NodeId, parent: NodeId) -> Term {
        self.slot(id, parent).x
    }

    pub(crate) fn flow_y(&mut self, id: NodeId, parent: NodeId) -> Term {
        let slot = self.slot(id, parent);
        let free = slot.height - self.height(id);
        let places = self.place_y(id);
        let at = self.pick(&places, |g, place| match place {
            Place::Baseline => {
                let why = g.cx.note("the baselines on the lines of a `Flow`");
                let down = g.cx.loose_real(why, Range::from(0));
                g.cx.fact(down.le(&free));
                down
            }
            place => place.offset(free.clone()),
        });
        slot.top + at
    }

    pub(crate) fn flow_child_height(&mut self, id: NodeId, parent: NodeId) -> Term {
        let stretches = self.place_y(id).is(|p| *p == Place::Stretch);
        let own = self.partly_own_height(id, parent);
        if is_false(&stretches) {
            return own;
        }
        let slot = self.slot(id, parent);
        let whole = self.limit_height(id, slot.height);
        self.cx.ite(&stretches, whole, own)
    }
}
