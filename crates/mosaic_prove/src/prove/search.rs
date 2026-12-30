//! Looks for a run in which a statement doesn't hold.
//!
//! The solver knows cases in which it doesn't. Some of them are only possible because the model says less than the program does. So the search
//! asks for simple ones, in a state in which the component starts, turns them into examples, and runs these. Only a run counts.

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_abi::Interaction;
use mosaic_ir::{CellKind, Code, CompId, ExprKind};
use mosaic_solver::{Formula, Minimum, Model, Outcome, Rational, Term};

use super::example::{Round, positions_in};
use super::{
    Asked, Assumed, Case, MOST_REASONS, Prover, parts_of, slack_of_givens, slack_to_prove,
    slack_to_refute,
};
use crate::answer::{Reason, Refutation, Verdict, Why};
use crate::boxes::{Content, Lines, NodeId};
use crate::exec::{IssueKind, Limits};
use crate::math::{is_false, is_true};
use crate::replay::{Example, Replay};
use crate::text::Kind;
use crate::value::{Later, List, Value};

/// The most views of which it matters that only one can be pointed at.
const MOST_POINTED_AT: usize = 48;

/// Widths that a person would try first, in px.
const USUAL_WIDTHS: [i64; 3] = [320, 768, 1280];

/// A usual height of a window, in px.
pub(super) const USUAL_HEIGHT: i64 = 800;

/// How often the solver is told what was wrong with the case that it found.
const MOST_ROUNDS: usize = 5;

/// How many steps the solver may take to make an example simpler.
const STEPS_TO_SIMPLIFY: u64 = 300_000;

/// How many steps the solver may take for all cases of one statement. There is no proof any more, and a person waits for the answer.
const STEPS_TO_SEARCH: u64 = 8_000_000;

/// How many cases of the solver are tried for one statement.
const MOST_CASES: usize = 24;

/// How many items a list has at most in such a case.
const MOST_ITEMS_NEAR: i64 = 3;

/// How many parts of a statement that is too hard are looked at for an example.
const MOST_NEAR: usize = 4;

/// How many steps the solver may take for the cases of one part.
const STEPS_NEAR: u64 = 100_000;

/// With more facts than this, no such case is looked for. Reading them all for each case would take longer than the steps.
const MOST_FACTS_NEAR: usize = 4_000;

/// How many examples that can't be run are enough to give up.
const MOST_NOT_RUN: usize = 6;

/// How many items of a list an example has that nothing but a condition on inputs is about.
const MOST_ITEMS: i64 = 2;

/// How many rounds loops have in an example, if the model says nothing about single rounds.
pub(super) const ROUNDS_OF_AN_EXAMPLE: u32 = 3;

/// How many expressions code may take then. Nested loops with all their rounds soon are too much for the solver.
const STEPS_OF_AN_EXAMPLE: u64 = 50_000;

/// Tries a case that the solver found.
type Run<'a, 'p> = &'a mut dyn FnMut(&Case<'p>, &Model, &mut Tried) -> Option<Replay<'p>>;

/// What an example should have little of, most important first.
struct Goals {
    all: Vec<Term>,
}

/// What came out of trying examples.
#[derive(Default)]
struct Tried {
    /// Why the first one couldn't be run.
    problem: Option<String>,
    /// The solver gave up.
    is_too_hard: bool,
    /// How many couldn't be run.
    not_run: usize,
    /// How many there were.
    cases: usize,
    /// How many steps the solver took for them.
    steps: u64,
}

impl<'p> Prover<'p> {
    /// Finds an example in which a statement doesn't hold, or says why that isn't known.
    pub(super) fn refute(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        case: &mut Case<'p>,
        asked: &Asked,
    ) -> Verdict {
        let mut tried = Tried::default();
        if let Some(found) = self.refute_in(comp, givens, statement, case, &mut tried) {
            return found;
        }
        let reasons = case.reasons(statement, asked, tried);
        if case.machine.skips_rounds {
            // Nothing is known about single rounds of a loop. A loop with a few rounds may do.
            let limits = Limits {
                few_rounds: Some(ROUNDS_OF_AN_EXAMPLE),
                steps: STEPS_OF_AN_EXAMPLE,
                ..Limits::default()
            };
            let at_once = case.machine.scene.singled_out;
            let mut short = self.case_within(comp, givens, at_once, limits);
            let tried = &mut Tried::default();
            if let Some(found) = self.refute_in(comp, givens, statement, &mut short, tried) {
                return found;
            }
        }
        Verdict::Unknown(reasons)
    }

    /// Why a statement isn't proved after all for a component with sizes that depend on each other in a circle. Where no sizes fit, the facts
    /// about them contradict each other, so that everything follows. `None` if there is a proof without them, or if no input was found for
    /// which the layout never comes to rest.
    pub(super) fn wrong_in_circles(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        at_once: usize,
    ) -> Option<Verdict> {
        let limits = Limits {
            cuts_circles: true,
            ..Limits::default()
        };
        let mut case = self.case_within(comp, givens, at_once, limits);
        let asked = case.ask(statement, &slack_to_prove());
        if self.prove(&mut case, &asked).is_ok() {
            return None;
        }
        let mut tried = Tried::default();
        if let Some(found) = self.refute_in(comp, givens, statement, &mut case, &mut tried) {
            return Some(found);
        }
        let reason = Reason {
            span: statement.expr.span,
            why: Why::NotReplayed(tried.problem?),
        };
        Some(Verdict::Unknown(vec![reason]))
    }

    fn refute_in(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        case: &mut Case<'p>,
        tried: &mut Tried,
    ) -> Option<Verdict> {
        case.look_at_items();
        let start = case.start();
        let person = case.one_person() & case.same_answers();
        let has_states = !case.machine.changing.is_empty();
        for from_start in [true, false] {
            if !from_start && !has_states {
                break;
            }
            for slack in [Rational::ONE, Rational::new(1, 8)] {
                let strict = case.ask(statement, &slack);
                let goals = case.goals();
                let issues = strict.outside.iter().chain(&case.machine.scene.outside);
                let outside = Formula::or(issues.map(|issue| issue.when.clone()));
                let mut known = vec![person.clone(), !outside];
                let still = case.machine.g.scroll_offsets().iter().map(|s| s.eq(0));
                known.extend(still);
                if from_start {
                    known.push(start.clone());
                }
                let mut run = |case: &Case<'p>, model: &Model, tried: &mut Tried| {
                    self.run(comp, givens, statement, case, model, tried)
                };
                if let Some(replay) = case.search(&strict.holds, &known, &goals, tried, &mut run) {
                    let refutation = self.refutation(comp, givens, statement, replay, None);
                    if from_start {
                        return Some(Verdict::Refuted(Box::new(refutation)));
                    }
                    return Some(Verdict::Unknown(vec![Reason {
                        span: statement.expr.span,
                        why: Why::MaybeUnreachable(refutation.inputs),
                    }]));
                }
            }
        }
        None
    }

    /// Finds an example for a statement that is too hard to decide. The solver can't say then whether all facts can hold while a part of the
    /// statement doesn't. So it looks for a case that meets those near the part and as many others as it gets to, and that is run. It is an
    /// example only if the statement is wrong in the run.
    pub(super) fn refute_near(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        case: &mut Case<'p>,
    ) -> Option<Verdict> {
        if case.machine.g.cx.solver.facts().len() > MOST_FACTS_NEAR {
            return None;
        }
        case.look_at_items();
        let mut known = vec![case.start(), case.one_person(), case.same_answers()];
        let g = &case.machine.g;
        known.extend(g.scroll_offsets().iter().map(|s| s.eq(0)));
        // Nothing asks for the simplest case here, and each item is laid out.
        let lists = case.machine.lists.iter();
        known.extend(lists.map(|list| list.count.le(MOST_ITEMS_NEAR)));
        if self.assumed.usual_window {
            let window = [&g.window.0, &g.window.1];
            let given = [&g.given_width, &g.given_height];
            known.push(Assumed::window_is_usual(window, given));
        }
        let strict = case.ask(statement, &Rational::ONE);
        let issues = strict.outside.iter().chain(&case.machine.scene.outside);
        known.push(!Formula::or(issues.map(|issue| issue.when.clone())));
        let cx = &case.machine.g.cx;
        let parts = parts_of(cx, &strict.holds);
        let mut tried = 0;
        for part in parts {
            if tried == MOST_NEAR {
                break;
            }
            let cx = &mut case.machine.g.cx;
            if cx.prove_near(&part).is_some() {
                continue;
            }
            tried += 1;
            let models = cx.solver.cases_near(&part, &known, STEPS_NEAR);
            // The last one is most like a run, and the first one is the simplest.
            for model in models.iter().rev() {
                let mut ignored = Tried::default();
                if let Some(replay) = self.run(comp, givens, statement, case, model, &mut ignored) {
                    let refutation = self.refutation(comp, givens, statement, replay, None);
                    return Some(Verdict::Refuted(Box::new(refutation)));
                }
            }
        }
        None
    }

    /// Finds an example in which a statement doesn't hold in a state that a run got to. `state` has its values, and `known` says the same to
    /// the solver. If there is none, the error can say why.
    pub(crate) fn refute_in_state(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        case: &mut Case<'p>,
        state: &Example,
        known: &[Formula],
    ) -> Result<Refutation, Option<String>> {
        case.look_at_items();
        let mut tried = Tried::default();
        for slack in [Rational::ONE, Rational::new(1, 8)] {
            let strict = case.ask(statement, &slack);
            let goals = case.goals();
            let issues = strict.outside.iter().chain(&case.machine.scene.outside);
            let outside = Formula::or(issues.map(|issue| issue.when.clone()));
            let mut known = known.to_vec();
            known.extend([case.one_person(), case.same_answers(), !outside]);
            known.extend(case.machine.g.scroll_offsets().iter().map(|s| s.eq(0)));
            let mut run = |case: &Case<'p>, model: &Model, tried: &mut Tried| {
                let mut example = case.example(model, Round::Not);
                example.leaves.extend(state.leaves.clone());
                example.window.clone_from(&state.window);
                example.given.clone_from(&state.given);
                let replay = match self.fails(comp, givens, statement, example) {
                    Ok(replay) => replay,
                    Err(problem) => {
                        tried.problem = tried.problem.take().or(problem);
                        return None;
                    }
                };
                let missing = replay.missing_cell(&state.leaves);
                if let Some(cell) = missing {
                    let problem = format!("the value of `{cell}` isn't known in that state");
                    tried.problem.get_or_insert(problem);
                    return None;
                }
                Some(replay)
            };
            if let Some(replay) = case.search(&strict.holds, &known, &goals, &mut tried, &mut run) {
                return Ok(self.refutation(comp, givens, statement, replay, Some(&state.leaves)));
            }
        }
        Err(tried.problem)
    }

    /// Runs what the solver found, with whole numbers if that works.
    fn run(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        case: &Case<'p>,
        model: &Model,
        tried: &mut Tried,
    ) -> Option<Replay<'p>> {
        let mut runs = false;
        for round in [Round::Near, Round::Down, Round::Not] {
            let example = case.example(model, round);
            match self.fails(comp, givens, statement, example) {
                Ok(replay) => return Some(replay),
                Err(Some(problem)) => {
                    tried.problem.get_or_insert(problem);
                }
                Err(None) => runs = true,
            }
        }
        tried.not_run += usize::from(!runs);
        None
    }

    /// Runs an example. `Ok` if the statement doesn't hold in it, `Err(None)` if it does, and otherwise why there is no such run.
    pub(super) fn fails(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        example: Example,
    ) -> Result<Replay<'p>, Option<String>> {
        let mut replay = self.runs(comp, givens, example)?;
        if replay.holds(statement, &slack_to_refute(), false)? {
            return Err(None);
        }
        Ok(replay)
    }

    /// Runs an example that meets some conditions. `Err(None)` if it doesn't meet them.
    pub(super) fn runs(
        &self,
        comp: CompId,
        givens: &[Code],
        example: Example,
    ) -> Result<Replay<'p>, Option<String>> {
        let sizes = |all: &[Rational; 2]| all.each_ref().map(|size| Term::from(size.clone()));
        let (window, given) = (sizes(&example.window), sizes(&example.given));
        if self.assumed.usual_window
            && !is_true(&Assumed::window_is_usual(
                window.each_ref(),
                given.each_ref(),
            ))
        {
            return Err(None);
        }
        let more = self.options.more.clone();
        let mut replay = self.replay(comp, example, more)?;
        if self.assumed.used_well && !is_true(&replay.machine.is_used_well()) {
            return Err(None);
        }
        for given in givens {
            if !replay.holds(given, &slack_of_givens(), true)? {
                return Err(None);
            }
        }
        Ok(replay)
    }
}

impl<'p> Case<'p> {
    /// A condition on inputs can be about every item of a list, also those that nothing else asks for.
    fn look_at_items(&mut self) {
        let m = &mut self.machine;
        for list in m.lists.clone() {
            if list.laws.borrow().is_empty() {
                continue;
            }
            for index in 0..MOST_ITEMS {
                m.item_of(&list, &index.into());
            }
        }
    }

    /// Every cell that code changes has the value that it starts with.
    fn start(&mut self) -> Formula {
        let m = &mut self.machine;
        let mut all = Vec::new();
        let mut index = 0;
        // Looking at a first value can bring up other cells.
        while let Some((home, id)) = m.changing.get(index).cloned() {
            index += 1;
            let cell = &m.program.comps[home.instance().comp].cells[id];
            let value = m.cell(&home, id);
            match &cell.kind {
                CellKind::State(code) => {
                    m.reset_steps();
                    let (first, issues) = m.isolated(|m| m.code(code, Some(&home)));
                    all.push(m.equal(&value, &first));
                    all.extend(issues.into_iter().map(|issue| !issue.when));
                }
                CellKind::Async { call, .. } => {
                    // A service can answer whatever it wants. What other code makes of that isn't known here.
                    let mut call = &call.expr;
                    while let ExprKind::Await(inner) = &call.kind {
                        call = inner;
                    }
                    if !matches!(call.kind, ExprKind::CallService(..)) {
                        all.push(m.case_of(&value, 0).0);
                    }
                }
                _ => all.push(m.case_of(&value, 0).0),
            }
        }
        Formula::and(all)
    }

    /// There is one pointer and one focus.
    fn one_person(&mut self) -> Formula {
        let m = &self.machine;
        let mut all = Vec::new();
        for what in [
            Interaction::Hovered,
            Interaction::Pressed,
            Interaction::Focused,
            Interaction::FocusVisible,
        ] {
            let mut who: Vec<(NodeId, Formula)> = Vec::new();
            for (index, seen) in m.scene.nodes.iter().enumerate() {
                let does = seen.interactions.iter().find(|(w, _)| *w == what);
                if let Some((_, does)) = does {
                    let id = NodeId(index as u32);
                    who.push((id, does.clone() & m.g.there(id)));
                    // The pointer can be over what is disabled.
                    let is_free = match what {
                        Interaction::Hovered => !&seen.inert,
                        _ => !seen.is_off(),
                    };
                    all.push(does.clone().implies(is_free));
                }
            }
            if who.len() > MOST_POINTED_AT {
                continue;
            }
            for (i, (a, first)) in who.iter().enumerate() {
                for (b, second) in &who[i + 1..] {
                    // Parents come first.
                    let mut around = std::iter::successors(Some(*b), |n| m.g.node(*n).parent);
                    all.push(if around.any(|n| n == *a) {
                        second.clone().implies(first.clone())
                    } else {
                        !(first.clone() & second)
                    });
                }
            }
        }
        Formula::and(all)
    }

    /// In an example, an item of a list has one value, and a function from outside always gives the same answer. The model has another one for
    /// each place that asks: an item at any position isn't the first one there, even if that position is 0. To say the same about two items at
    /// any positions makes many searches too hard.
    fn same_answers(&mut self) -> Formula {
        let m = &mut self.machine;
        let mut known: HashMap<String, Vec<(Vec<Term>, Rc<Later>)>> = HashMap::new();
        let mut all = Vec::new();
        for later in m.seen.clone() {
            if later.loose.is_some() {
                continue;
            }
            let (path, at) = positions_in(m, &later.path);
            if at.is_empty() && !path.contains("()") {
                continue;
            }
            let known = known.entry(path).or_default();
            for (other, before) in known.iter() {
                let mut pairs = other.iter().zip(&at);
                if !pairs
                    .all(|(a, b)| a == b || a.as_constant().is_some() != b.as_constant().is_some())
                {
                    continue;
                }
                let (Some(a), Some(b)) = (before.value.get(), later.value.get()) else {
                    continue;
                };
                let same = match (a, b) {
                    (Value::Bool(a), Value::Bool(b)) => {
                        a.clone().implies(b.clone()) & b.clone().implies(a.clone())
                    }
                    (Value::Num(a), Value::Num(b)) => a.eq(b),
                    (Value::Str(a), Value::Str(b)) => m.texts.look_alike(&mut m.g.cx, a, b),
                    (Value::Cases(a), Value::Cases(b)) => Formula::and(a.iter().map(|case| {
                        let other = b.iter().find(|other| other.tag == case.tag);
                        let other = other.map_or(Formula::FALSE, |other| other.when.clone());
                        case.when.clone().implies(other)
                    })),
                    (Value::List(List::Unknown(a)), Value::List(List::Unknown(b))) => {
                        a.count.eq(&b.count)
                    }
                    _ => continue,
                };
                let is_one = Formula::and(other.iter().zip(&at).map(|(a, b)| a.eq(b)));
                all.push((is_one & &before.exists & &later.exists).implies(same));
            }
            if known.iter().all(|(other, _)| *other != at) {
                known.push((at, later));
            }
        }
        Formula::and(all)
    }

    fn goals(&mut self) -> Goals {
        let m = &mut self.machine;
        let mut items = Term::zero();
        for list in m.lists.clone() {
            items += m.g.cx.only_if(&list.exists, list.count.clone());
        }
        let mut special = Vec::new();
        for seen in &m.scene.nodes {
            special.extend(seen.interactions.iter().map(|(_, does)| does.clone()));
        }
        let mut sizes = Vec::new();
        for later in m.seen.clone() {
            match later.value.get() {
                Some(Value::Bool(holds)) => special.push(holds.clone()),
                Some(Value::Cases(cases)) => special.extend(
                    cases
                        .iter()
                        .filter(|case| case.tag != 0)
                        .map(|case| case.when.clone()),
                ),
                Some(Value::Num(number)) => sizes.push(number.clone()),
                // The program's own language is the simplest.
                Some(Value::Str(tag)) if m.is_tag(&later.path) => {
                    let mut rest = tag;
                    while let Kind::Either(when, _, otherwise, _) = rest.kind() {
                        special.push(when.clone());
                        rest = otherwise;
                    }
                }
                _ => {}
            }
        }
        special.sort_by_key(|f| format!("{f:?}"));
        special.dedup_by_key(|f| format!("{f:?}"));
        let mut specials = Term::zero();
        for holds in special {
            specials += m.g.cx.only_if(&holds, 1.into());
        }
        let g = &m.g;
        let [width, height] = [g.given_width.clone(), g.given_height.clone()];
        let window = g.window.clone();
        let cx = &mut m.g.cx;
        let off_width = USUAL_WIDTHS.map(|usual| cx.abs(&width - usual));
        let off_height = cx.abs(&height - USUAL_HEIGHT);
        let off = cx.min(off_width) + off_height;
        let apart = cx.abs(&window.0 - &width) + cx.abs(&window.1 - &height);
        let mut content: Term = m.texts.counts().cloned().sum();
        for (_, _, _, widths) in m.texts.measured() {
            content += widths.natural.clone() * 4 + &widths.least;
        }
        for size in sizes {
            content += m.g.cx.abs(size);
        }
        for (index, seen) in m.scene.nodes.iter().enumerate() {
            if seen.foreign != crate::scene::Foreign::No {
                let id = NodeId(index as u32);
                for metric in [crate::boxes::Metric::Width, crate::boxes::Metric::Height] {
                    content += m.g.known(id, metric).unwrap_or_default();
                }
            }
        }
        Goals {
            all: vec![items, specials, apart + off, content],
        }
    }

    /// Goes through cases in which a condition doesn't hold, the simplest first, until one of them runs that way.
    fn search(
        &mut self,
        condition: &Formula,
        known: &[Formula],
        goals: &Goals,
        tried: &mut Tried,
        run: Run<'_, 'p>,
    ) -> Option<Replay<'p>> {
        let mut usual = self.machine.g.cx.usual.clone();
        usual.extend(self.machine.g.plain_boxes());
        let solver = |case: &mut Self, facts: Vec<Formula>| {
            let solver = &mut case.machine.g.cx.solver;
            solver.push();
            for fact in facts {
                solver.assert(fact);
            }
        };
        solver(self, known.to_vec());
        let mut found = None;
        for is_usual in [true, false] {
            if is_usual && usual.is_empty() {
                continue;
            }
            solver(self, if is_usual { usual.clone() } else { Vec::new() });
            found = self.closer(condition, goals, is_usual, tried, run);
            self.machine.g.cx.solver.pop();
            if found.is_some() {
                break;
            }
        }
        self.machine.g.cx.solver.pop();
        found
    }

    /// Cases that are more and more like runs.
    fn closer(
        &mut self,
        condition: &Formula,
        goals: &Goals,
        alike: bool,
        tried: &mut Tried,
        run: Run<'_, 'p>,
    ) -> Option<Replay<'p>> {
        for _ in 0..MOST_ROUNDS {
            if tried.not_run >= MOST_NOT_RUN || tried.cases >= MOST_CASES {
                return None;
            }
            tried.cases += 1;
            let model = self.simplest(condition, &goals.all, tried)?;
            if let Some(replay) = run(self, &model, tried) {
                return Some(replay);
            }
            let lines = self.lines_as_run(&model);
            if !lines.is_empty() {
                let solver = &mut self.machine.g.cx.solver;
                solver.push();
                for fact in lines {
                    solver.assert(fact);
                }
                let last = &goals.all[goals.all.len() - 1..];
                let steps = tried.steps;
                let mut other = Tried {
                    steps,
                    ..Tried::default()
                };
                let better = self.simplest(condition, last, &mut other);
                tried.steps = other.steps;
                self.machine.g.cx.solver.pop();
                if let Some(better) = better
                    && let Some(replay) = run(self, &better, tried)
                {
                    return Some(replay);
                }
            }
            let cx = &mut self.machine.g.cx;
            let mut facts = cx.corrections(&model);
            if alike {
                facts.extend(cx.corrections_if_alike(&model));
            }
            if facts.is_empty() {
                return None;
            }
            for fact in facts {
                cx.solver.assert(fact);
            }
        }
        None
    }

    /// The simplest case in which a condition doesn't hold.
    fn simplest(
        &mut self,
        condition: &Formula,
        goals: &[Term],
        tried: &mut Tried,
    ) -> Option<Model> {
        if tried.steps >= STEPS_TO_SEARCH {
            tried.is_too_hard = true;
            return None;
        }
        let solver = &mut self.machine.g.cx.solver;
        let before = solver.steps_taken();
        // Whoever reads an example wants a simple one, but not to wait for the simplest of all.
        solver.set_minimize_limit(STEPS_TO_SIMPLIFY);
        let outcome = solver.prove_or_minimize(condition, goals);
        tried.steps += solver.steps_taken() - before;
        match outcome {
            Outcome::Sat(Minimum { model, .. }) => Some(model),
            Outcome::Unsat(_) => None,
            Outcome::Unknown(_) => {
                tried.is_too_hard = true;
                None
            }
        }
    }

    /// Texts break as they do when an example runs. The solver can't say that in general, since it is about a width divided by another
    /// one, but it can for the widths that texts have in a case that it found.
    fn lines_as_run(&self, model: &Model) -> Vec<Formula> {
        let mut all = Vec::new();
        for node in &self.machine.g.nodes {
            let Content::Text(text) = &node.content else {
                continue;
            };
            let Lines::Wrap { hard, .. } = &text.lines else {
                continue;
            };
            for (width, count) in text.wrapped() {
                let room = model.eval(&width);
                if !room.is_positive() {
                    continue;
                }
                let more = &count - hard;
                let from = more.clone() * room.clone();
                // Many small pieces, or a single one.
                let breaks = text.natural.gt(from.clone())
                    & text.natural.le(from + &room)
                    & text.least.le(0);
                let one = text.natural.eq(&text.least) & count.eq(hard);
                all.push(width.eq(room));
                all.push(text.natural.le(&width) | breaks | one);
            }
        }
        all
    }

    /// What the model only knows limits of, as far as a statement is about it.
    pub(super) fn only_limits(&self, asked: &Asked) -> Vec<Reason> {
        let cx = &self.machine.g.cx;
        let ids = cx.loose_in(std::slice::from_ref(&asked.holds));
        let reasons = ids.into_iter().take(MOST_REASONS).map(|id| {
            let loose = &cx.loose[id.0 as usize];
            Reason {
                span: loose.span,
                why: Why::Loose(loose.what.clone()),
            }
        });
        reasons.collect()
    }

    /// Why no example was found.
    fn reasons(&self, statement: &Code, asked: &Asked, tried: Tried) -> Vec<Reason> {
        let span = statement.expr.span;
        let mut reasons = self.only_limits(asked);
        let issues = asked.outside.iter().chain(&self.machine.scene.outside);
        for issue in issues {
            if let IssueKind::Outside(what) = &issue.kind
                && reasons.len() < MOST_REASONS
                && !is_false(&issue.when)
            {
                reasons.push(Reason {
                    span: issue.span,
                    why: Why::Outside(what.clone()),
                });
            }
        }
        if let Some(problem) = tried.problem
            && reasons.len() < MOST_REASONS
        {
            reasons.push(Reason {
                span,
                why: Why::NotReplayed(problem),
            });
        }
        if tried.is_too_hard && reasons.len() < MOST_REASONS {
            reasons.push(Reason {
                span,
                why: Why::TooHard,
            });
        }
        if reasons.is_empty() {
            // The difference is too small to be sure of, or the example that the solver found only just isn't one.
            reasons.push(Reason {
                span,
                why: Why::Loose("a difference of less than 1/16 px".into()),
            });
        }
        reasons
    }
}
