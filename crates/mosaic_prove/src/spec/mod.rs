//! What assertions say, as formulas.
//!
//! The code of a `spec` runs like any other, with two differences.
//!
//! **Quantifiers.** Lists whose length isn't known show some items one by one and the others as groups (see [`crate::scene`]). A `forall` that has to
//! hold for the assertion to hold is asked only about the ones that stand for themselves, because these can be any items. In every other place a
//! quantifier also depends on the groups, and then all that is known is what follows from one item of each.
//!
//! **Lengths.** The engine computes with 32 bits, so an edge can be off by a tiny bit. A comparison of lengths is therefore judged in favor of the
//! assertion where the difference is at most [`Judging::slack`].

mod color;
mod facts;
mod laws;
mod meaning;
mod nodes;

use std::rc::Rc;

use mosaic_ir::{BinaryOp, CellId, Dim, Expr, Quantifier, Ty, TyId, TypeTable};
use mosaic_solver::{Formula, Rational, Term};

use crate::exec::{Frame, Machine};
use crate::math::{Range, is_false, is_true};
use crate::prove::slack_to_prove;
use crate::scope::Scope;
use crate::value::{List, Time, Value};
pub(crate) use facts::{IN_LINE, IS_AT, place_name};
pub(crate) use laws::Law;
pub use nodes::{Group, NodeList};

/// How code of an assertion is evaluated.
#[derive(Clone, Debug)]
pub struct Judging {
    /// What the value is good for: `Some(true)` if the assertion needs it to be true, `Some(false)` if it needs it to be false, and `None` if both
    /// can matter.
    side: Option<bool>,
    /// Differences of lengths up to this one count as none.
    slack: Rational,
    /// It is a condition on inputs and not what has to hold. Then the benefit of a tiny difference goes to more inputs, so that none is left
    /// out that the program would accept.
    is_given: bool,
    /// How many items of lists the last expression talks about at once.
    needs: usize,
}

/// What the view alone doesn't say: `self.states`, `s.reaches(…)`. The state graph implements this for statements that are about time.
#[allow(unused_variables)]
pub trait MoreFacts {
    /// What always holds for the cells that change while a component is on the screen.
    fn always(&self, m: &mut Machine<'_>, scope: &Scope) -> Formula {
        Formula::TRUE
    }
    /// `of.name`, or `None` if this isn't a fact either.
    fn fact(&self, m: &mut Machine<'_>, of: &Value, name: &str, ty: TyId) -> Option<Value> {
        None
    }
    /// `of.name(args)`
    fn relation(
        &self,
        m: &mut Machine<'_>,
        of: &Value,
        name: &str,
        args: &[Value],
        ty: TyId,
    ) -> Option<Value> {
        None
    }
    /// The value that a cell of the component has in a state, for `s is paid`.
    fn cell_in(&self, m: &mut Machine<'_>, state: Time, cell: CellId) -> Option<Value> {
        None
    }
    /// Whether two states, or two turns, are the same.
    fn is_same_time(&self, m: &mut Machine<'_>, a: Time, b: Time) -> Option<Formula> {
        None
    }
    /// `s.reaches(…)`. What has to be reached is written as a condition about `s`, such as `s is paid`. It is meant for a later state.
    fn reaches(
        &self,
        m: &mut Machine<'_>,
        state: Time,
        later: &Expr,
        frame: &mut Frame,
    ) -> Option<Formula> {
        None
    }
    /// `forall` and `exists` over states or turns.
    fn quantifier(
        &self,
        m: &mut Machine<'_>,
        q: &Quantifier,
        domain: Time,
        frame: &mut Frame,
    ) -> Option<Formula> {
        None
    }
}

/// The items that a quantifier goes through.
#[derive(Default)]
struct Members {
    /// Each with when it is one.
    ones: Vec<(Formula, Value)>,
    /// Those that are only known as a whole: when there are any, and what each of them is like.
    groups: Vec<(Formula, Vec<(Formula, Value)>)>,
    /// Lists of values that aren't known, with when it is this list.
    lists: Vec<(Formula, Rc<crate::value::UnknownList>)>,
}

/// The most items that a statement can talk about at once.
pub const MOST_AT_ONCE: usize = 3;

impl Machine<'_> {
    /// Evaluates a statement that has to hold. The second result is how many items of a list it talks about at once: if that is more than
    /// [`crate::scene::Scene::singled_out`], the answer means nothing and the view has to be made again.
    pub fn judge(
        &mut self,
        slack: &Rational,
        f: impl FnOnce(&mut Self) -> Value,
    ) -> (Formula, usize) {
        self.judge_as(false, slack, f)
    }

    /// Evaluates a condition on inputs. What it gives holds for all inputs that meet the condition, and perhaps for others.
    pub fn judge_given(&mut self, slack: &Rational, f: impl FnOnce(&mut Self) -> Value) -> Formula {
        self.judge_as(true, slack, f).0
    }

    fn judge_as(
        &mut self,
        is_given: bool,
        slack: &Rational,
        f: impl FnOnce(&mut Self) -> Value,
    ) -> (Formula, usize) {
        let judging = Judging {
            side: Some(!is_given),
            slack: slack.clone(),
            is_given,
            needs: 0,
        };
        let before = self.judging.replace(judging);
        let value = f(self);
        let holds = self.truth(&value);
        let judging = std::mem::replace(&mut self.judging, before);
        (holds, judging.map_or(0, |j| j.needs))
    }

    /// Whether the program compares these two exactly as they are: one is a size that the window gives, and so is the other, or it is a
    /// number that floats have.
    fn is_exact(&self, a: &Term, b: &Term) -> bool {
        let g = &self.g;
        let given = [&g.given_width, &g.given_height, &g.window.0, &g.window.1];
        let is_given = |t: &Term| given.contains(&t);
        let is_plain = |t: &Term| {
            let value = t.as_constant().map(|v| v * &Rational::from(64));
            value.is_some_and(|v| v.is_integer())
        };
        (is_given(a) && (is_given(b) || is_plain(b))) || (is_given(b) && is_plain(a))
    }

    pub(crate) fn side(&self) -> Option<bool> {
        self.judging.as_ref().and_then(|j| j.side)
    }

    pub(crate) fn set_side(&mut self, side: Option<bool>) {
        if let Some(judging) = &mut self.judging {
            judging.side = side;
        }
    }

    /// Runs `f` for a part of an assertion that is on another side.
    pub(crate) fn on_side<T>(&mut self, side: Option<bool>, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.side();
        self.set_side(side);
        let result = f(self);
        self.set_side(before);
        result
    }

    pub(crate) fn needs(&self) -> usize {
        self.judging.as_ref().map_or(0, |j| j.needs)
    }

    pub(crate) fn set_needs(&mut self, needs: usize) {
        if let Some(judging) = &mut self.judging {
            judging.needs = needs;
        }
    }

    /// How many items a statement talks about whose parts talk about `a` and `b`. `both` if it takes both to make it wrong.
    pub(crate) fn needs_of(&mut self, both: bool, a: usize, b: usize) {
        self.set_needs(if both { a + b } else { a.max(b) });
    }

    /// Compares lengths in an assertion. `None` if this isn't that.
    pub(crate) fn judged_comparison(
        &mut self,
        op: BinaryOp,
        ty: TyId,
        a: &Value,
        b: &Value,
    ) -> Option<Formula> {
        use BinaryOp::*;
        let judging = self.judging.clone()?;
        if *self.base(ty) != Ty::Dim(Dim::Px) {
            return None;
        }
        let (a, b) = (self.num(a), self.num(b));
        let mut slack = &judging.slack;
        let mut side = judging.side;
        let none = Rational::ZERO;
        // What always lies this far apart by the rules of the layout isn't equal. In an example, everything is a number, and the engine has
        // rounded it.
        let is_known = judging.slack <= slack_to_prove() && (&a - &b).as_constant().is_some();
        if is_known || self.is_exact(&a, &b) {
            slack = &none;
        }
        if judging.is_given {
            side = side.map(|side| !side);
        }
        // Only what may be equal gets a tolerance. Otherwise something would be smaller than itself, and a statement and its opposite would
        // both be true.
        let is_strict = match side {
            Some(true) => matches!(op, Lt | Gt),
            Some(false) => matches!(op, Le | Ge),
            None => false,
        };
        if is_strict && !judging.is_given {
            slack = &none;
        }
        let (op, a, b) = match op {
            Gt => (Lt, b, a),
            Ge => (Le, b, a),
            other => (other, a, b),
        };
        let cx = &self.g.cx;
        Some(match (side, op) {
            (Some(true), Lt) if slack.is_zero() => cx.lt(&a, &b),
            (Some(true), Lt | Le) => cx.le(&a, &(&b + slack)),
            (Some(true), Eq) => cx.le(&a, &(&b + slack)) & cx.le(&b, &(&a + slack)),
            (Some(false), Lt) => cx.lt(&a, &(&b - slack)),
            (Some(false), Le) => cx.le(&a, &(&b - slack)),
            (Some(false), Ne) => cx.lt(&a, &(&b - slack)) | cx.lt(&b, &(&a - slack)),
            (Some(true), Ne) => !cx.eq(&a, &b),
            (Some(false), Eq) => cx.eq(&a, &b),
            (None, Lt) if slack.is_zero() => cx.lt(&a, &b),
            (None, Lt | Le) => self.about(&a, &b, slack),
            (None, Eq | Ne) => {
                let same = self.about(&a, &b, slack) & self.about(&b, &a, slack);
                if op == Eq { same } else { !same }
            }
            _ => return None,
        })
    }

    /// `a <= b`, where either answer is possible if they are about the same.
    fn about(&mut self, a: &Term, b: &Term, slack: &Rational) -> Formula {
        if slack.is_zero() {
            return self.g.cx.le(a, b);
        }
        let surely = self.g.cx.le(&(a + slack), b);
        let surely_not = self.g.cx.lt(&(b + slack), a);
        if is_true(&surely) || is_true(&surely_not) {
            return surely;
        }
        let why = self.g.cx.note("a condition that compares lengths");
        let holds = self.g.cx.loose_truth(why);
        self.g.cx.fact(surely.implies(holds.clone()));
        self.g.cx.fact(holds.clone().implies(!surely_not));
        holds
    }

    fn members(&mut self, list: &Value, when: &Formula, out: &mut Members) {
        if is_false(when) {
            return;
        }
        match self.settle(list) {
            Value::Void => {}
            Value::List(List::Known(items)) => {
                out.ones
                    .extend(items.iter().map(|item| (when.clone(), item.clone())));
            }
            Value::List(List::Unknown(list)) => out.lists.push((when.clone(), list)),
            Value::Nodes(nodes) => {
                for (there, id) in &nodes.ones {
                    out.ones.push((when.clone() & there, Value::Node(*id)));
                }
                for group in &nodes.groups {
                    let like = group
                        .like
                        .iter()
                        .map(|(when, id)| (when.clone(), Value::Node(*id)))
                        .collect();
                    out.groups.push((when.clone() & &group.some, like));
                }
            }
            Value::Either(both) => {
                self.members(&both.then, &(when.clone() & &both.when), out);
                self.members(&both.otherwise, &(when.clone() & !&both.when), out);
            }
            _ => {
                let what = "going through something that isn't a known kind of list";
                self.outside_if(when.clone(), what);
            }
        }
    }

    /// `forall` and `exists`
    pub(crate) fn quantifier(&mut self, q: &Quantifier, frame: &mut Frame) -> Formula {
        let side = self.side();
        let domain = self.on_side(None, |m| m.expr(&q.domain, frame));
        if let Value::Time(time) = domain {
            let more = self.more_facts.clone();
            let holds = more.and_then(|more| more.quantifier(self, q, time, frame));
            return holds.unwrap_or_else(|| {
                let what = "a statement about states inside of another one";
                self.outside_if(Formula::TRUE, what);
                let why = self.g.cx.note(what);
                self.g.cx.loose_truth(why)
            });
        }
        let mut members = Members::default();
        self.members(&domain, &Formula::TRUE, &mut members);
        // Whether it is enough to look at the items that can be any item.
        let any_items = side == Some(!q.exists);
        let in_groups = !members.groups.is_empty();
        if !any_items
            && let ([], [], [(when, list)]) =
                (&members.ones[..], &members.groups[..], &members.lists[..])
            && is_true(when)
            && q.names.len() == 1
        {
            self.set_needs(0);
            let why = self.g.cx.note("a statement about every item of a list");
            let value = self.g.cx.loose_truth(why);
            // Nothing is wrong with the items of an empty list.
            let none = self.g.cx.le(&list.count, &0.into());
            self.g
                .cx
                .fact(none.implies(if q.exists { !&value } else { value.clone() }));
            self.follow_quantifier(q, list, &value, frame);
            return value;
        }
        let mut unseen = Vec::new();
        for (when, list) in std::mem::take(&mut members.lists) {
            if any_items {
                // Any item, for each name.
                members.lists.push((when, list));
                continue;
            }
            unseen.push(when.clone() & self.g.cx.le(&1.into(), &list.count));
            let known: Vec<_> = list.items.borrow().clone();
            for (at, item) in known {
                let inside = when.clone() & at.ge(0) & at.lt(&list.count);
                members.ones.push((inside, item));
            }
        }
        let mut each = Vec::new();
        for name in &q.names {
            let mut items = members.ones.clone();
            for (when, list) in &members.lists {
                let at = self.g.cx.int("the position of any item", Range::from(0));
                let there = when.clone() & self.g.cx.lt(&at, &list.count);
                items.push((there, self.item_of(list, &at)));
            }
            each.push((*name, items));
        }
        let mut found = Vec::new();
        let mut needs = 0;
        self.tuples(
            q,
            &each,
            &Formula::TRUE,
            frame,
            side,
            &mut needs,
            &mut found,
        );
        let ones = if q.exists {
            Formula::or(found)
        } else {
            Formula::and(found)
        };
        if any_items {
            let own = if in_groups { q.names.len() } else { 0 };
            self.set_needs(own + needs);
            return ones;
        }
        self.set_needs(0);
        unseen.extend(members.groups.iter().map(|(some, _)| some.clone()));
        if unseen.iter().all(is_false) {
            return ones;
        }
        let why = self
            .g
            .cx
            .note("a statement about items of a list that aren't looked at one by one");
        // Whether the statement is true about the others: all of them, or one of them.
        let others = self.g.cx.loose_truth(why);
        let unseen = Formula::or(unseen);
        if q.exists {
            self.g.cx.fact(others.clone().implies(unseen));
        } else {
            self.g.cx.fact((!unseen).implies(others.clone()));
        }
        if let [name] = q.names[..] {
            for (some, like) in &members.groups {
                let each = [(name, like.clone())];
                let mut found = Vec::new();
                self.tuples(q, &each, some, frame, None, &mut 0, &mut found);
                for one in found {
                    self.g.cx.fact(if q.exists {
                        one.implies(others.clone())
                    } else {
                        others.clone().implies(one)
                    });
                }
            }
        }
        if q.exists {
            ones | others
        } else {
            ones & others
        }
    }

    /// The statement for each choice of items for the names.
    #[allow(clippy::too_many_arguments)]
    fn tuples(
        &mut self,
        q: &Quantifier,
        names: &[(mosaic_ir::LocalId, Vec<(Formula, Value)>)],
        when: &Formula,
        frame: &mut Frame,
        side: Option<bool>,
        needs: &mut usize,
        out: &mut Vec<Formula>,
    ) {
        let Some(((name, items), rest)) = names.split_first() else {
            // The filter is on the left of an implication.
            let of_filter = if q.exists { side } else { side.map(|s| !s) };
            let holds = self.under(when, |m| {
                let mut reached = Formula::TRUE;
                let mut own = 0;
                if let Some(filter) = &q.filter {
                    reached = m.on_side(of_filter, |m| m.condition(filter, frame));
                    own = m.needs();
                }
                let body = m.under(&reached, |m| {
                    m.set_needs(0);
                    m.on_side(side, |m| m.condition(&q.body, frame))
                });
                *needs = (*needs).max(own + m.needs());
                if q.exists {
                    reached & body
                } else {
                    reached.implies(body)
                }
            });
            out.push(if q.exists {
                when.clone() & holds
            } else {
                when.clone().implies(holds)
            });
            return;
        };
        for (there, item) in items {
            let when = when.clone() & there;
            if is_false(&when) {
                continue;
            }
            frame.set(*name, item.clone());
            let before = out.len();
            self.tuples(q, rest, &when, frame, side, needs, out);
            if let Value::Node(id) = item {
                let own = out[before..].iter().map(|holds| (*id, holds.clone()));
                self.asked_of.extend(own);
            }
        }
    }

    /// `self`: the root view of the component.
    pub(crate) fn spec_self(&mut self, frame: &mut Frame) -> Value {
        let Some(scope) = frame.scope.clone() else {
            return self.any("`self` outside of a component", TypeTable::VIEW_REF);
        };
        let roots = self.roots(&scope);
        let mut result = Value::Void;
        for (there, id) in roots.into_iter().rev() {
            result = self.join(&there, Value::Node(id), result);
        }
        if matches!(result, Value::Void) {
            self.outside_if(Formula::TRUE, "`self` of a component that shows nothing");
        }
        result
    }

    /// `of.name`
    pub(crate) fn fact_of(&mut self, of: &Value, name: &str, ty: TyId) -> Value {
        let of = self.settle(of);
        match &of {
            Value::Void => return Value::Void,
            Value::Either(both) => {
                return self.either(
                    &both.when,
                    |m| m.fact_of(&both.then, name, ty),
                    |m| m.fact_of(&both.otherwise, name, ty),
                );
            }
            Value::Node(id) => {
                if let Some(value) = self.node_fact(*id, name, ty) {
                    return value;
                }
            }
            _ => {}
        }
        if let Some(more) = self.more_facts.clone()
            && let Some(value) = more.fact(self, &of, name, ty)
        {
            return value;
        }
        let what = format!("`{name}`, which can't be decided from the view");
        self.outside_if(Formula::TRUE, &what);
        self.any(&what, ty)
    }

    /// `of.name(args)`
    pub(crate) fn relation(&mut self, of: &Value, name: &str, args: &[Value], ty: TyId) -> Value {
        let of = self.settle(of);
        match &of {
            Value::Void => return Value::Void,
            Value::Either(both) => {
                return self.either(
                    &both.when,
                    |m| m.relation(&both.then, name, args, ty),
                    |m| m.relation(&both.otherwise, name, args, ty),
                );
            }
            Value::Node(id) => {
                let other = args.first().map(|a| self.settle(a));
                match other {
                    Some(Value::Either(both)) => {
                        let with = |a: &Value| {
                            let mut args = args.to_vec();
                            args[0] = a.clone();
                            args
                        };
                        return self.either(
                            &both.when,
                            |m| m.relation(&of, name, &with(&both.then), ty),
                            |m| m.relation(&of, name, &with(&both.otherwise), ty),
                        );
                    }
                    Some(other) => {
                        if let Some(holds) = self.node_relation(*id, name, &other) {
                            return Value::Bool(holds);
                        }
                    }
                    None => {}
                }
            }
            _ => {}
        }
        if let Some(more) = self.more_facts.clone()
            && let Some(value) = more.relation(self, &of, name, args, ty)
        {
            return value;
        }
        let what = format!("`{name}`, which can't be decided from the view");
        self.outside_if(Formula::TRUE, &what);
        self.any(&what, ty)
    }
}
