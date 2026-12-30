//! Blocks, `if`, `match`, and leaving the function.

use mosaic_ir::{Arm, Expr, ExprKind, Pattern, Ty, TyId, TypeTable};

use super::args::Want;
use super::flow::{AWAITS, BREAKS};
use super::pattern::{Bind, always, both};
use super::value::{Fx, Own, Val, prec};
use super::{Alive, Aside, Dest, Fun, Key};
use crate::items::Item;
use crate::types::layout::Repr;

/// Something that has to hold before a branch runs.
#[derive(Clone, Debug)]
pub(crate) enum Test<'p> {
    /// An expression.
    Plain(&'p Expr),
    /// `e is pattern`
    Is(&'p Expr, &'p Pattern),
    /// The same for a value that is there already.
    Known(Val, TyId, &'p Pattern),
}

/// A test that was translated: what has to be true, and the names that there are then.
struct Passed<'p> {
    cond: Val,
    names: Vec<Bind>,
    whole: Option<(Val, TyId, &'p Pattern)>,
}

type Then<'t, 'c, 'p> = Box<dyn FnOnce(&mut Fun<'c, 'p>) + 't>;

/// How the innermost branch ended.
struct Ended {
    alive: Alive,
    is_dead: bool,
    /// The variable that says that it ran, when others are needed around it.
    flag: Option<(String, Key)>,
}

/// Takes `a && b && c` apart.
pub(crate) fn tests_of<'p>(e: &'p Expr, out: &mut Vec<Test<'p>>) {
    match &e.kind {
        ExprKind::And(a, b) => {
            tests_of(a, out);
            tests_of(b, out);
        }
        ExprKind::Is(value, pattern) => out.push(Test::Is(value, pattern)),
        _ => out.push(Test::Plain(e)),
    }
}

/// Whether a value can be made without statements, as far as one can see. It is no mistake when it can't.
fn is_light(e: &Expr, depth: u32) -> bool {
    match &e.kind {
        ExprKind::If(c, a, Some(b)) => {
            depth > 0 && is_light(c, depth) && is_light(a, depth - 1) && is_light(b, depth - 1)
        }
        ExprKind::Block(stmts, Some(value)) => stmts.is_empty() && is_light(value, depth),
        ExprKind::If(..) | ExprKind::Block(..) | ExprKind::Match(..) => false,
        _ => true,
    }
}

impl<'c, 'p> Fun<'c, 'p> {
    /// The value of a block, an `if` or a `match`.
    pub(crate) fn branching(&mut self, e: &'p Expr) -> Val {
        match &e.kind {
            ExprKind::Block(stmts, value) => {
                self.enter();
                self.stmts(stmts);
                let val = match value {
                    Some(value) => self.expr(value),
                    None => Val::constant("0", Own::Plain),
                };
                return self.settle(val, e.ty);
            }
            ExprKind::If(cond, a, Some(b)) if self.is_choice(e, cond, 3) => {
                return self.either(cond, a, b, e.ty);
            }
            _ => {}
        }
        if self.cx.is_unit(e.ty) {
            self.eval_to(e, &Dest::None);
            return Val::constant("0", Own::Plain);
        }
        let (name, key) = self.temp();
        if self.flow.awaits(e) {
            self.learned.framed.insert(key);
        }
        let c_type = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let (place, head) = self.declare(&name, key, &c_type);
        if !head.is_empty() {
            self.line(&format!("{head}{place};"));
        }
        self.eval_to(e, &Dest::Init(place.clone()));
        let own = if self.cx.layouts.get(e.ty).counted {
            Own::Given
        } else {
            Own::Plain
        };
        Val::place(place, own, Fx::NONE)
    }

    /// Whether an `if` with two values could be written as `c ? a : b`.
    fn is_choice(&self, e: &'p Expr, cond: &'p Expr, weight: u32) -> bool {
        let mut tests = Vec::new();
        tests_of(cond, &mut tests);
        is_light(e, weight)
            && !self.cx.is_unit(e.ty)
            && !self.cx.is_never(e.ty)
            && tests.iter().all(|t| matches!(t, Test::Plain(_)))
    }

    /// `c ? a : b`, or an `if` with both values going to a variable.
    fn either(&mut self, cond: &'p Expr, a: &'p Expr, b: &'p Expr, ty: TyId) -> Val {
        let test = self.complete(TypeTable::BOOL, |f| f.wanted(cond, Want::Lent));
        if self.is_dead {
            return test;
        }
        let before = self.slots.len();
        let start = self.alive();
        let mut branch = |e: &'p Expr| {
            let (val, aside) = self.inside(|f| f.complete(ty, |f| f.expr(e)));
            let alive = self.alive();
            self.set_alive(&start);
            (val, aside, alive)
        };
        let (a_val, a_aside, a_alive) = branch(a);
        let (b_val, b_aside, b_alive) = branch(b);
        let is_bare = |aside: &Aside| aside.is_empty() && !aside.is_dead;
        let is_lent = |own: Own| matches!(own, Own::Lent | Own::Plain | Own::Static | Own::Slot(_));
        let is_owned = |own: Own| matches!(own, Own::Given | Own::Plain | Own::Static);
        let is_same =
            is_lent(a_val.own) && is_lent(b_val.own) || is_owned(a_val.own) && is_owned(b_val.own);
        if is_bare(&a_aside)
            && is_bare(&b_aside)
            && is_same
            && a_alive[..before] == start[..before]
            && b_alive[..before] == start[..before]
        {
            let own = match (a_val.own, b_val.own) {
                (Own::Slot(_) | Own::Lent, _) | (_, Own::Slot(_) | Own::Lent) => Own::Lent,
                (Own::Given, _) | (_, Own::Given) => Own::Given,
                (Own::Static, _) | (_, Own::Static) => Own::Static,
                _ => Own::Plain,
            };
            let layout = self.cx.layouts.get(ty);
            let fx = test.fx.and(a_val.fx).and(b_val.fx);
            if layout.by_pointer() && a_val.is_place && b_val.is_place && own != Own::Given {
                let (x, y) = (
                    crate::types::owners::address(&a_val.text),
                    crate::types::owners::address(&b_val.text),
                );
                return Val::place(format!("*({} ? {x} : {y})", test.at(prec::OR)), own, fx);
            }
            let text = format!(
                "{} ? {} : {}",
                test.at(prec::OR),
                a_val.at(prec::OR),
                b_val.at(prec::COND)
            );
            return Val::new(text, prec::COND, fx).owned_by(own);
        }
        // Statements are needed.
        let counted = self.cx.layouts.get(ty).counted;
        let (name, key) = self.temp();
        if self.flow.awaits(a) || self.flow.awaits(b) {
            self.learned.framed.insert(key);
        }
        let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
        let (place, head) = self.declare(&name, key, &c_type);
        if !head.is_empty() {
            self.line(&format!("{head}{place};"));
        }
        let mut finish = |val: Val, aside: Aside, alive: &Alive| {
            self.set_alive(alive);
            let ((), aside) = self.inside(|f| {
                f.put(&aside);
                f.deliver(val, ty, &Dest::Init(place.clone()));
            });
            let alive = self.alive();
            (aside, alive)
        };
        let first = finish(a_val, a_aside, &a_alive);
        let second = finish(b_val, b_aside, &b_alive);
        self.write_if(&test, before, first, second);
        Val::place(
            place,
            if counted { Own::Given } else { Own::Plain },
            Fx::NONE,
        )
    }

    /// Writes an `if` with two branches that were translated.
    fn write_if(&mut self, test: &Val, before: usize, a: (Aside, Alive), b: (Aside, Alive)) {
        let mut branches = [a, b];
        self.fx = self.fx.and(test.fx);
        self.join(before, &mut branches);
        let is_dead = std::mem::take(&mut self.is_dead);
        let [(a, _), (b, _)] = branches;
        if a.is_empty() && b.is_empty() {
            if test.fx.is_active() {
                self.stmt(&format!("(void){}", test.at(prec::UNARY)), test.fx);
            }
        } else if a.is_empty() {
            let not = self.not(test);
            self.braces(&format!("if ({})", not.text), &b);
        } else {
            self.braces(&format!("if ({})", test.text), &a);
            if !b.is_empty() {
                self.braces("else", &b);
            }
        }
        self.is_dead = is_dead;
    }

    /// `!a`
    pub(crate) fn not(&self, val: &Val) -> Val {
        if let Some(inner) = val.without_not() {
            return inner;
        }
        if val.prec == prec::EQUAL {
            // The last operator of such a text is the one that joins it.
            if let Some(pointer) = val.text.strip_suffix(" == NULL") {
                return Val::new(format!("{pointer} != NULL"), prec::EQUAL, val.fx);
            }
            let mut parts = val.text.split(" == ");
            if let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next())
                && !a.contains(['(', '"', '\''])
                && !b.contains(['(', '"', '\''])
            {
                return Val::new(format!("{a} != {b}"), prec::EQUAL, val.fx);
            }
        }
        Val::new(format!("!{}", val.at(prec::UNARY)), prec::UNARY, val.fx)
    }

    /// Translates an expression whose value goes to a place.
    pub(crate) fn eval_to(&mut self, e: &'p Expr, dest: &Dest) {
        if self.is_dead {
            return;
        }
        match &e.kind {
            ExprKind::Block(stmts, value) => {
                self.enter();
                self.stmts(stmts);
                match value {
                    Some(value) => self.eval_to(value, dest),
                    None => self.deliver_nothing(dest),
                }
                self.leave();
            }
            ExprKind::If(cond, a, b) => {
                if b.is_some() && !matches!(dest, Dest::None) && self.is_choice(e, cond, 1) {
                    return self.simply_into(e, dest);
                }
                let mut tests = Vec::new();
                tests_of(cond, &mut tests);
                let then: Then<'_, 'c, 'p> = Box::new(|f| f.eval_to(a, dest));
                let other: Option<Then<'_, 'c, 'p>> = match b {
                    Some(b) => Some(Box::new(|f| f.eval_to(b, dest))),
                    None if matches!(dest, Dest::Return) => {
                        Some(Box::new(|f| f.deliver_nothing(dest)))
                    }
                    None => None,
                };
                self.choose(tests, then, other);
            }
            ExprKind::Match(value, arms) => {
                self.enter();
                let val = self.scrutinee(value);
                if !self.is_dead && !self.switch(&val, value.ty, arms, dest) {
                    self.arms(&val, value.ty, arms, dest);
                }
                self.leave();
            }
            _ => self.simply_into(e, dest),
        }
    }

    fn simply_into(&mut self, e: &'p Expr, dest: &Dest) {
        self.enter();
        if matches!(dest, Dest::Return) && self.tail(e) {
            self.leave();
            return;
        }
        let val = self.expr(e);
        let is_unit = self.cx.is_unit(e.ty) || self.cx.is_never(e.ty);
        if is_unit && matches!(dest, Dest::Return) {
            self.deliver_nothing(dest);
        } else {
            self.deliver(val, e.ty, dest);
        }
        self.leave();
    }

    /// The end of a function that gives nothing, or of a block without a value.
    fn deliver_nothing(&mut self, dest: &Dest) {
        if self.is_dead {
            return;
        }
        match dest {
            Dest::Return => self.return_value(Val::constant("0", Own::Plain)),
            Dest::Init(place) => self.stmt(&format!("{place} = 0"), Fx::NONE),
            Dest::None | Dest::Slot(_) => {}
        }
    }

    // Tests --------------------------------------------------------------------------------------------------------------

    fn test(&mut self, test: &Test<'p>) -> Passed<'p> {
        let mut names = Vec::new();
        match test {
            Test::Plain(e) => {
                let cond = self.complete(TypeTable::BOOL, |f| f.wanted(e, Want::Lent));
                Passed {
                    cond,
                    names,
                    whole: None,
                }
            }
            Test::Is(value, pattern) => {
                let val = self.scrutinee(value);
                if self.is_dead {
                    return Passed {
                        cond: val,
                        names,
                        whole: None,
                    };
                }
                let cond = self.matches(&val, value.ty, pattern, &mut names);
                Passed {
                    cond,
                    names,
                    whole: Some((val, value.ty, pattern)),
                }
            }
            Test::Known(val, ty, pattern) => {
                let cond = self.matches(val, *ty, pattern, &mut names);
                Passed {
                    cond,
                    names,
                    whole: Some((val.clone(), *ty, pattern)),
                }
            }
        }
    }

    /// `a && x is p` as a value. `None` when there is no pattern in it.
    pub(crate) fn condition_value(&mut self, e: &'p Expr) -> Option<Val> {
        let mut tests = Vec::new();
        tests_of(e, &mut tests);
        if tests.iter().all(|t| matches!(t, Test::Plain(_))) {
            return None;
        }
        if let [Test::Is(value, pattern)] = tests.as_slice()
            && !super::pattern::binds(pattern)
        {
            let val = self.scrutinee(value);
            if self.is_dead {
                return Some(val);
            }
            return Some(self.matches(&val, value.ty, pattern, &mut Vec::new()));
        }
        let (name, key) = self.temp();
        let (place, head) = self.declare(&name, key, "bool");
        self.line(&format!("{head}{place} = false;"));
        let (found, born) = (place.clone(), self.waits);
        self.choose(
            tests,
            Box::new(move |f| f.stmt(&format!("{found} = true"), Fx::NONE)),
            None,
        );
        self.touch(key, born);
        Some(Val::place(place, Own::Plain, Fx::NONE))
    }

    /// Runs `then` when all tests hold, and `other` when one of them doesn't.
    pub(crate) fn choose(
        &mut self,
        tests: Vec<Test<'p>>,
        then: Then<'_, 'c, 'p>,
        other: Option<Then<'_, 'c, 'p>>,
    ) {
        let mut rest = tests.into_iter();
        let Some(first) = rest.next() else {
            return then(self);
        };
        self.enter();
        let passed = self.test(&first);
        if self.is_dead {
            self.leave();
            return;
        }
        if passed.cond.text == "true" && rest.len() == 0 {
            self.bind_all(
                passed.names,
                passed.whole.as_ref().map(|(v, t, p)| (v, *t, *p)),
            );
            then(self);
            self.leave();
            return;
        }
        if passed.cond.text == "false" && passed.cond.is_fixed() {
            self.leave();
            if let Some(other) = other {
                other(self);
            }
            return;
        }
        // When the only test looks for a value and there is none, nothing has to be dropped.
        let looked_at = match &passed.whole {
            Some((val, _, Pattern::Some(inside))) if rest.len() == 0 && always(inside) => val.own,
            _ => Own::Plain,
        };
        // Slots up to here are the business of this function, and those of further tests that of `deeper`.
        let start = self.alive();
        let mut then = Some(then);
        let born = self.waits;
        let (cond, body, ended) =
            self.level(passed, &mut rest, &mut then, 1, other.is_some(), &start);
        let flag = ended.flag.map(|(name, key)| {
            self.touch(key, born);
            let (place, head) = self.declare(&name, key, "bool");
            self.line(&format!("{head}{place} = false;"));
            place
        });
        self.fx = self.fx.and(cond.fx);
        self.set_alive(&start);
        if let Own::Slot(id) = looked_at
            && self.slots.get(id).is_some_and(|slot| slot.is_live)
            && (ended.is_dead || !ended.alive[id])
        {
            self.slots[id].is_live = false;
        }
        if ended.is_dead {
            // Whatever comes next only runs when a test failed.
            self.braces(&format!("if ({})", cond.text), &body);
            self.leave();
            if let Some(other) = other {
                other(self);
            }
            return;
        }
        let write_else = |f: &mut Self| {
            if let Some(other) = other {
                other(f);
            }
        };
        let ((), other) = if flag.is_none() {
            self.aside(write_else)
        } else {
            self.inside(write_else)
        };
        if let Some(flag) = flag {
            // `body` is also left when one of the later tests fails. What only the end of `then` has to drop comes behind it.
            let mut branches = [(Aside::default(), ended.alive), (other, self.alive())];
            self.join(start.len(), &mut branches);
            let [(end, _), (other, _)] = branches;
            self.braces(&format!("if ({})", cond.text), &body);
            match (end.is_empty(), other.is_empty()) {
                (true, true) => {}
                (true, false) => self.braces(&format!("if (!{flag})"), &other),
                (false, _) => {
                    self.braces(&format!("if ({flag})"), &end);
                    if !other.is_empty() {
                        self.braces("else", &other);
                    }
                }
            }
            self.leave();
            return;
        }
        let mut branches = [(body, ended.alive), (other, self.alive())];
        self.join(start.len(), &mut branches);
        let [(body, _), (mut other, _)] = branches;
        if body.is_empty() {
            if !other.is_empty() {
                other.text = indent(&other.text);
                let not = self.not(&cond);
                self.braces(&format!("if ({})", not.text), &other);
            } else if cond.fx.is_active() {
                self.stmt(&format!("(void){}", cond.at(prec::UNARY)), cond.fx);
            }
        } else {
            self.braces(&format!("if ({})", cond.text), &body);
            self.write_else(other);
        }
        self.leave();
    }

    /// `else { … }`, or `else if` when there is nothing else in it.
    fn write_else(&mut self, mut other: Aside) {
        if other.is_empty() {
            return;
        }
        if is_one_if(&other.text, self.indent) {
            let space = "  ".repeat(self.indent);
            let at = other.text.find(&format!("{space}if (")).unwrap_or(0);
            let (marks, rest) = other.text.split_at(at);
            self.out.push_str(marks);
            self.out.push_str(&space);
            self.out.push_str("else ");
            self.out.push_str(&rest[space.len()..]);
            self.fx = self.fx.and(other.fx);
            return;
        }
        other.text = indent(&other.text);
        self.braces("else", &other);
    }

    /// Goes on from a test that holds. Gives the condition, what stands in the braces, and how the innermost branch ended.
    fn level(
        &mut self,
        passed: Passed<'p>,
        rest: &mut std::vec::IntoIter<Test<'p>>,
        then: &mut Option<Then<'_, 'c, 'p>>,
        depth: u32,
        has_other: bool,
        start: &Alive,
    ) -> (Val, Aside, Ended) {
        let Passed {
            mut cond,
            mut names,
            mut whole,
        } = passed;
        // Tests that need no statements join the condition.
        while names.is_empty() || rest.len() == 0 {
            let Some(next) = rest.next() else {
                let (ended, body) = self.inside(|f| {
                    f.enter();
                    f.bind_all(names, whole.as_ref().map(|(v, t, p)| (v, *t, *p)));
                    if let Some(then) = then.take() {
                        then(f);
                    }
                    let is_dead = f.is_dead;
                    f.leave();
                    (f.alive()[..start.len()].to_vec(), is_dead)
                });
                let (alive, is_dead) = ended;
                let needs_flag = depth > 1 && !is_dead && (has_other || alive != *start);
                let mut body = body;
                let flag = needs_flag.then(|| {
                    let (flag, key) = self.temp();
                    let frame = if self.is_framed(key) { "f->" } else { "" };
                    let space = "  ".repeat(self.indent + 1);
                    body.text
                        .insert_str(0, &format!("{space}{frame}{flag} = true;\n"));
                    (flag, key)
                });
                return (
                    cond,
                    body,
                    Ended {
                        alive,
                        is_dead,
                        flag,
                    },
                );
            };
            self.enter();
            let (passed, aside) = self.inside(|f| f.later_test(&next, start));
            let is_bare = aside.is_empty()
                && !aside.is_dead
                && self.scopes.last().is_some_and(|s| s.ends.is_empty());
            if is_bare {
                self.scopes.pop();
                cond = both(cond, passed.cond);
                names = passed.names;
                whole = passed.whole;
                continue;
            }
            let (ended, body) = self.inside(|f| {
                f.put(&aside);
                f.deeper(passed, rest, then, depth, has_other, start)
            });
            return (cond, body, ended);
        }
        let Some(next) = rest.next() else {
            unreachable!("the loop above ends with the last test")
        };
        let (ended, body) = self.inside(|f| {
            f.enter();
            // When one of the next tests fails, the value is still needed where it is.
            for bind in &mut names {
                if let Own::Slot(_) = bind.val.own {
                    bind.val.own = Own::Lent;
                }
            }
            f.bind_all(names, None);
            f.enter();
            let passed = f.later_test(&next, start);
            let ended = f.deeper(passed, rest, then, depth, has_other, start);
            f.leave();
            ended
        });
        (cond, body, ended)
    }

    /// A test that only runs when those before it hold. What was there before the first one can't be given away in it: whoever comes when a
    /// test fails would not know whether it is still there. If that happens, it isn't given away in the next round of the translation.
    fn later_test(&mut self, test: &Test<'p>, start: &Alive) -> Passed<'p> {
        let before = self.alive();
        let passed = self.test(test);
        if !self.is_dead {
            for (slot, was_live) in self.slots.iter().zip(&before).take(start.len()) {
                if slot.is_live != *was_live
                    && let Key::Local(id) = slot.key
                {
                    self.learned.no_move.insert(id);
                }
            }
        }
        passed
    }

    /// The next `if` inside of one. Ends the innermost scope, which has what its test made.
    fn deeper(
        &mut self,
        passed: Passed<'p>,
        rest: &mut std::vec::IntoIter<Test<'p>>,
        then: &mut Option<Then<'_, 'c, 'p>>,
        depth: u32,
        has_other: bool,
        start: &Alive,
    ) -> Ended {
        if self.is_dead {
            self.leave();
            return Ended {
                alive: start.clone(),
                is_dead: true,
                flag: None,
            };
        }
        let state = self.alive();
        let (cond, body, ended) = self.level(passed, rest, then, depth + 1, has_other, start);
        let after = self.alive();
        let mut branches = [
            (
                Aside {
                    is_dead: ended.is_dead,
                    ..body
                },
                after,
            ),
            (Aside::default(), state.clone()),
        ];
        // Only what these tests made is ended here.
        for (_, alive) in &mut branches {
            alive.resize(self.slots.len(), false);
            alive[..start.len()].fill(false);
        }
        self.join(state.len(), &mut branches);
        self.is_dead = false;
        let [(body, _), (other, _)] = branches;
        self.braces(&format!("if ({})", cond.text), &body);
        if !other.is_empty() {
            self.braces("else", &other);
        }
        self.leave();
        for (slot, was) in self.slots.iter_mut().zip(start) {
            slot.is_live = *was;
        }
        ended
    }

    // `match` ------------------------------------------------------------------------------------------------------------

    /// Each arm as an `if`, one behind the other.
    fn arms(&mut self, val: &Val, ty: TyId, arms: &'p [Arm], dest: &Dest) {
        let Some((arm, rest)) = arms.split_first() else {
            return;
        };
        let mut tests = vec![Test::Known(val.clone(), ty, &arm.pattern)];
        if let Some(guard) = &arm.guard {
            tests_of(guard, &mut tests);
        }
        let is_last = rest.is_empty() || (arm.guard.is_none() && always(&arm.pattern));
        if is_last && arm.guard.is_none() {
            // The checker has shown that it matches.
            self.enter();
            let mut names = Vec::new();
            self.matches(val, ty, &arm.pattern, &mut names);
            self.bind_all(names, Some((val, ty, &arm.pattern)));
            self.eval_to(&arm.body, dest);
            self.leave();
            return;
        }
        let then: Then<'_, 'c, 'p> = Box::new(|f| f.eval_to(&arm.body, dest));
        let other: Then<'_, 'c, 'p> = Box::new(|f| f.arms(val, ty, rest, dest));
        self.choose(tests, then, Some(other));
    }

    /// A `switch`, when every arm is about one case or number. False when it isn't possible.
    fn switch(&mut self, val: &Val, ty: TyId, arms: &'p [Arm], dest: &Dest) -> bool {
        let layout = self.cx.layouts.get(ty);
        let is_enum = matches!(layout.repr, Repr::Enum(_) | Repr::Case { .. });
        let is_number = matches!(layout.repr, Repr::Int(_) | Repr::Char);
        if arms.len() < 3 || !(is_enum || is_number) || !val.is_place {
            return false;
        }
        let fits =
            |arm: &Arm| arm.guard.is_none() && self.flow.get(&arm.body) & (BREAKS | AWAITS) == 0;
        if !arms.iter().all(fits) {
            return false;
        }
        let mut labels: Vec<Vec<String>> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for (i, arm) in arms.iter().enumerate() {
            let mut own = Vec::new();
            let is_last = i + 1 == arms.len();
            if always(&arm.pattern) {
                labels.push(own);
                break;
            }
            if !self.labels(&arm.pattern, ty, &mut own) {
                return false;
            }
            // Of two arms for the same case, the first one counts.
            if own.iter().any(|label| seen.contains(label)) {
                return false;
            }
            seen.extend(own.iter().cloned());
            labels.push(if is_last { Vec::new() } else { own });
        }
        if let Ty::Enum(id, _) = self.cx.program.types.get(self.cx.layouts.base(ty)) {
            self.need(Item::Cases(*id));
        }
        let before = self.slots.len();
        let start = self.alive();
        let mut branches = Vec::new();
        self.indent += 1;
        for (arm, _) in arms.iter().zip(&labels) {
            self.set_alive(&start);
            let ((), aside) = self.inside(|f| {
                f.enter();
                let mut names = Vec::new();
                f.matches(val, ty, &arm.pattern, &mut names);
                f.bind_all(names, Some((val, ty, &arm.pattern)));
                f.eval_to(&arm.body, dest);
                f.leave();
            });
            branches.push((aside, self.alive()));
        }
        self.join(before, &mut branches);
        self.indent -= 1;
        let is_dead = std::mem::take(&mut self.is_dead);
        let what = if layout.is_aggregate() {
            val.member("tag")
        } else {
            val.text.clone()
        };
        self.line(&format!("switch ({what}) {{"));
        self.indent += 1;
        for (labels, (aside, _)) in labels.iter().zip(&branches) {
            let mut head: String = labels.iter().map(|l| format!("case {l}: ")).collect();
            if labels.is_empty() {
                head = "default: ".into();
            }
            if aside.declares {
                self.raw(&format!("{head}{{"));
                self.out.push_str(&aside.text);
            } else {
                match aside.text.lines().collect::<Vec<_>>().as_slice() {
                    [one] if one.len() + head.len() < 130 => {
                        let end = if aside.is_dead { "" } else { " break;" };
                        self.raw(&format!("{head}{}{end}", one.trim_start()));
                        self.fx = self.fx.and(aside.fx);
                        continue;
                    }
                    _ => {
                        self.raw(head.trim_end());
                        self.out.push_str(&aside.text);
                    }
                }
            }
            if !aside.is_dead {
                self.indent += 1;
                self.raw("break;");
                self.indent -= 1;
            }
            if aside.declares {
                self.raw("}");
            }
            self.fx = self.fx.and(aside.fx);
        }
        self.indent -= 1;
        self.raw("}");
        self.is_dead = is_dead;
        true
    }

    /// The labels of an arm. False when the pattern has more to test than one number.
    fn labels(&mut self, pattern: &Pattern, ty: TyId, out: &mut Vec<String>) -> bool {
        match pattern {
            Pattern::Const(value) => {
                let label = self.constant(ty, value).text;
                out.push(label);
                true
            }
            Pattern::Variant(case, parts) => {
                let Ty::Enum(id, _) = *self.cx.program.types.get(self.cx.layouts.base(ty)) else {
                    return false;
                };
                out.push(self.cx.layouts.case_name(id, *case).to_owned());
                parts.iter().all(always)
            }
            Pattern::Or(choices) => {
                !choices.iter().any(super::pattern::binds)
                    && choices.iter().all(|p| self.labels(p, ty, out))
            }
            _ => false,
        }
    }

    // Leaving ------------------------------------------------------------------------------------------------------------

    /// Gives the result of the function and leaves it.
    pub(crate) fn return_value(&mut self, val: Val) {
        if self.is_dead {
            return;
        }
        let ret = self.ret;
        let is_unit = self.cx.is_unit(ret);
        if self.task.is_some() {
            return self.finish_task(val, is_unit);
        }
        if is_unit {
            self.end_until(0);
            self.line("return;");
            self.is_dead = true;
            return;
        }
        let val = self.owned(val, ret);
        let val = if self.needs_end(0) && !self.survives(&val, 0) {
            self.spill(val, ret)
        } else {
            val
        };
        self.end_until(0);
        self.stmt(&format!("return {}", val.text), val.fx);
        self.is_dead = true;
    }

    /// A call of the function itself as the last thing it does. There is nothing special about it yet: compilers find it.
    #[expect(
        clippy::unused_self,
        reason = "the place where tail calls of async functions go"
    )]
    fn tail(&mut self, _e: &'p Expr) -> bool {
        false
    }
}

/// Whether the text is one `if` at this level, with or without an `else`.
fn is_one_if(text: &str, level: usize) -> bool {
    let space = "  ".repeat(level);
    let mut count = 0;
    for line in text.lines() {
        if line.starts_with('\u{1}') {
            continue;
        }
        let Some(rest) = line.strip_prefix(space.as_str()) else {
            return false;
        };
        if rest.starts_with([' ', '}']) || rest.starts_with("else") {
            continue;
        }
        if !rest.starts_with("if (") {
            return false;
        }
        count += 1;
    }
    count == 1
}

/// Moves every line one level in.
fn indent(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for line in text.split_inclusive('\n') {
        if !line.starts_with('\u{1}') {
            out.push_str("  ");
        }
        out.push_str(line);
    }
    out
}
