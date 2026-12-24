//! What a quantifier says about items of a list that nobody has looked at yet.
//!
//! `forall p in people { p.age >= 18 }` as a condition on inputs says something about each item. Which items matter is only known once
//! something else talks about them, so the list remembers the statement and applies it to each item that it gives out.

use std::rc::Rc;

use mosaic_ir::Quantifier;
use mosaic_solver::Formula;

use super::Judging;
use crate::exec::{Frame, Machine};
use crate::math::Range;
use crate::value::{UnknownList, Value};

/// A statement about every item of a list.
#[derive(Debug)]
pub(crate) struct Law {
    quantifier: Rc<Quantifier>,
    /// What the statement refers to.
    frame: Frame,
    judging: Option<Judging>,
    /// When it holds for each item.
    when: Formula,
    /// What it says about an item: that the quantifier's statement holds, or that it doesn't.
    holds: bool,
}

impl Machine<'_> {
    /// Connects the value of a quantifier that goes through one unknown list with what it says about the items. The value may only be used
    /// where the program evaluates it, on the current side.
    pub(super) fn follow_quantifier(
        &mut self,
        q: &Quantifier,
        list: &Rc<UnknownList>,
        value: &Formula,
        frame: &Frame,
    ) {
        let reached = self.path.clone();
        let side = self.side();
        let quantifier = Rc::new(q.clone());
        let law = |when: Formula, holds: bool, judging: &Option<Judging>| Law {
            quantifier: quantifier.clone(),
            frame: frame.clone(),
            judging: judging.clone(),
            when,
            holds,
        };
        // Which of the two values has to mean something depends on the side: the other one is only ever in favor of an assertion's opponent.
        let (matters_true, matters_false) = match side {
            Some(true) => (false, true),
            Some(false) => (true, false),
            None => (true, true),
        };
        let judging = self.judging.clone();
        for (matters, result) in [(matters_true, true), (matters_false, false)] {
            if !matters {
                continue;
            }
            let when = reached.clone() & if result { value.clone() } else { !value };
            // `forall` is true and `exists` is false because of every item, otherwise because of one.
            let law = law(when.clone(), result, &judging);
            if result != q.exists {
                let known = list.items.borrow().clone();
                let law = Rc::new(law);
                for (at, item) in known {
                    self.apply_law(&law, list, &at, &item);
                }
                list.laws.borrow_mut().push(law);
            } else {
                let at = self.g.cx.int("the position of an item", Range::from(0));
                self.g.cx.fact_when(&when, at.lt(&list.count));
                let item = self.item_of(list, &at);
                self.apply_law(&law, list, &at, &item);
            }
        }
    }

    /// Adds what is known about an item that was just made.
    pub(crate) fn obey_laws(&mut self, list: &UnknownList, at: &mosaic_solver::Term, item: &Value) {
        // Laws that make items of the same list would never end.
        if self.is_applying_laws {
            return;
        }
        let laws = list.laws.borrow().clone();
        for law in laws {
            self.apply_law(&law, list, at, item);
        }
    }

    fn apply_law(&mut self, law: &Law, list: &UnknownList, at: &mosaic_solver::Term, item: &Value) {
        let before = std::mem::replace(&mut self.is_applying_laws, true);
        let q = &*law.quantifier;
        let mut frame = law.frame.clone();
        frame.set(q.names[0], item.clone());
        let (holds, issues) = self.isolated(|m| {
            m.judging.clone_from(&law.judging);
            let filter = match &q.filter {
                Some(filter) => m.on_side(None, |m| m.condition(filter, &mut frame)),
                None => Formula::TRUE,
            };
            let body = m.under(&filter, |m| m.condition(&q.body, &mut frame));
            match (q.exists, law.holds) {
                (false, true) => filter.implies(body),
                (false, false) => filter & !body,
                (true, true) => filter & body,
                (true, false) => filter.implies(!body),
            }
        });
        // What isn't followed isn't known, and neither is what comes after code that stops.
        let unsure = Formula::or(issues.into_iter().map(|issue| issue.when));
        let inside = at.ge(0) & at.lt(&list.count);
        let when = law.when.clone() & inside & !unsure;
        self.g.cx.fact_when(&when, holds);
        self.is_applying_laws = before;
    }
}
