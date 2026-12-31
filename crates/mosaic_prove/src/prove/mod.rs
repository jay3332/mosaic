//! Decides statements: asks the solver, and looks for an example where the answer is no.

mod example;
mod question;
mod samples;
mod search;

use std::ops::Range;
use std::rc::Rc;

use mosaic_ir::{Code, CompId, Program};
use mosaic_solver::{Formula, Outcome, Rational, Term};

use crate::answer::{Answer, Reason, Stats, Verdict, Why};
use crate::boxes::{Geometry, NodeId};
use crate::exec::{
    Issue, IssueKind, Leaves, Limits, Machine, WorkedOut, all_languages, text_sizes,
};
use crate::math::Cx;
use crate::replay::{Example, Replay};
use crate::scene::Names;
use crate::scope::Scope;
use crate::spec::{MOST_AT_ONCE, MoreFacts};
use crate::states::{Explored, is_about_states};
use crate::value::same_formula;
pub use question::Question;
pub(crate) use samples::widths_of;
pub use samples::{Measure, UsedFont, UsualFont};

/// How far off a length may be for a statement to count as proved, in px: twice what the engine may be off.
pub(crate) fn slack_to_prove() -> Rational {
    Rational::new(1, 32)
}

/// How far off a length has to be for a statement to count as wrong, in px.
pub(crate) fn slack_to_refute() -> Rational {
    Rational::new(1, 16)
}

/// How precisely an example has to meet the conditions of a `spec`, in px. They are about inputs, which no layout has rounded.
pub(crate) fn slack_of_givens() -> Rational {
    Rational::ZERO
}

/// The most reasons that an unknown answer names.
const MOST_REASONS: usize = 4;

/// The most views that it names because a question about them is too hard.
const MOST_TOO_HARD: usize = 2;

/// The most parts into which a statement is taken apart.
const MOST_PARTS: usize = 200;

/// How many facts may be read in the round in which every part of a statement is asked with a few of them. In a view with ten thousands of facts,
/// a few are thousands, and to read them for each part takes much longer than to think about them.
const FIRST_ROUND: u64 = 300_000;

/// All parts of a statement together that need more facts may take as many steps as this many that are too hard.
const HARD_PARTS: u64 = 4;

/// A component with more facts than this for all sizes of text isn't made again for each of them, since that takes longer than its questions and
/// didn't help any. Of those that are proved for single sizes, in one to three seconds, `RadioGroup` has 370 facts, `TimeField` 1,906 and
/// `FromAndTo` 3,306. `MenuBar` has 10,664, `Calendar` 36,097 and `Table` 41,449: they stay unknown, and took two to four seconds longer.
const MOST_FACTS_APART: usize = 8_000;

/// How often a component is made again because its conditions say more about what it gets: first how many items a list has, and then which.
const MOST_ROUNDS: u32 = 2;

/// How hard to try, and what else is known.
#[derive(Clone)]
pub struct Options {
    /// Steps that the solver may take for one question. The same number always gives the same answer.
    pub steps: u64,
    /// Whatever else is known, for all statements that aren't about time.
    pub more: Option<Rc<dyn MoreFacts>>,
    /// Says how wide the strings of examples are. An example is right whatever this says: it decides which string is shown.
    pub measure: Rc<dyn Measure>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            steps: 2_000_000,
            more: None,
            measure: Rc::new(UsualFont),
        }
    }
}

/// Decides statements about the components and functions of a program.
pub struct Prover<'p> {
    /// The program, after [`mosaic_ir::mono`].
    pub program: &'p Program,
    /// How hard to try.
    pub options: Options,
    pub(crate) names: Rc<Names>,
    worked_out: Rc<WorkedOut>,
    /// What an answer may take for granted.
    pub(crate) assumed: Assumed,
    /// Whoever asks only wants to know whether something is proved, so no run to a later state is looked for in which it is wrong.
    pub(crate) only_proofs: bool,
    /// The languages that answers are about, by their places in the program.
    languages: Range<usize>,
    /// The sizes of text that they are about, steps of [`mosaic_abi::TEXT_SIZES`].
    sizes: Range<u8>,
}

/// How many languages are looked at together. With more of them, the solver gives up on questions that are easy in each.
const MOST_LANGUAGES: usize = 4;

/// Restrictions of the runs that an answer is about.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Assumed {
    /// What a component gets as `children` fits where the component puts it, leaves the views beside it their room, stays there, and has a
    /// height of its own: a `Scroll` or something that fills the height could make the component as high as the window, however low that is.
    /// The component itself is as high as it asks to be, unless it scrolls or fills the height.
    pub used_well: bool,
    /// The window is one that somebody reads in, and the component gets a width that is usual there: see [`Assumed::window_is_usual`].
    pub usual_window: bool,
    /// Texts of the program are as wide as in a usual font, and words from outside aren't longer than usual. A proof means little then: it
    /// is for finding examples that a person takes seriously.
    pub usual_texts: bool,
}

/// The least and the greatest width in px that a component gets if nobody says otherwise. The least one, and [`LEAST_HEIGHT`], are 1280 by
/// 1024 at a zoom of 400%, as WCAG 2 asks for in 1.4.10.
pub(crate) const WIDTHS: [i64; 2] = [320, 7680];

/// The least height of a window in px in which people read.
const LEAST_HEIGHT: i64 = 256;

impl Assumed {
    /// Whether what the component gets is as wide as [`WIDTHS`] says and at least [`LEAST_HEIGHT`] high, and the window is at least as large.
    /// This is about the room for the component. Its root can have a width of its own.
    fn window_is_usual(window: [&Term; 2], given: [&Term; 2]) -> Formula {
        let [least, most] = WIDTHS;
        // What follows from the others is said as well: `Solver::prove_near` doesn't look for facts about what came later.
        Formula::and([
            given[0].ge(least),
            given[0].le(most),
            window[0].ge(given[0]),
            window[0].ge(least),
            window[1].ge(given[1]),
            window[1].ge(LEAST_HEIGHT),
            given[1].ge(LEAST_HEIGHT),
        ])
    }
}

/// The answers to a `spec`.
#[derive(Clone, Debug)]
pub enum SpecAnswer {
    /// One answer for each statement.
    Answers(Vec<Answer>),
    /// No input meets its `given`s, so its statements say nothing.
    Contradiction,
    /// The `given`s are too hard to look at.
    Unknown(Vec<Reason>),
}

/// A component with everything that can go into it, and the conditions of a `spec` on that.
pub struct Case<'p> {
    /// The constraints.
    pub machine: Machine<'p>,
    /// The instance.
    pub scope: Scope,
}

/// What was worked out about a component, for some conditions on its inputs, since the next statement may need it too.
#[derive(Default)]
pub(crate) struct Shared<'s, 'p> {
    /// All statements that matter.
    statements: Vec<&'s Code>,
    /// The component in a few languages at a time, see [`Prover::by_language`].
    groups: Vec<Group<'p>>,
}

/// A component in some of the languages.
#[derive(Default)]
struct Group<'p> {
    /// The component, by how many items of a list can be talked about at once.
    cases: Vec<Option<Case<'p>>>,
    /// What the component can do, as far as the statements care.
    explored: Option<Explored<'p>>,
    /// Whether some input meets the conditions, once somebody has asked.
    met: Option<Met>,
}

impl Group<'_> {
    /// Whether anything of the component depends on the language, as far as it was looked at. If not, the answer is the same in all others.
    fn speaks(&self) -> bool {
        let mut cases = self.cases.iter().flatten();
        cases.any(|case| case.machine.speaks())
            || self.explored.as_ref().is_some_and(Explored::speaks)
    }

    /// Whether anything of the component depends on the size of text, as far as it was looked at.
    fn grows(&self) -> bool {
        let mut cases = self.cases.iter().flatten();
        cases.any(|case| case.machine.environment.grows.get())
    }

    fn is_large(&self) -> bool {
        let mut cases = self.cases.iter().flatten();
        cases.any(|case| case.machine.g.cx.solver.facts().len() > MOST_FACTS_APART)
    }
}

/// Whether some input meets the conditions of a `spec`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Met {
    Yes,
    No,
    /// It takes too long to find out.
    TooHard,
}

impl<'s> Shared<'s, '_> {
    /// For these statements, and others that look at the same things. Other ones may be *unknown* although they needn't be.
    pub fn new(statements: impl IntoIterator<Item = &'s Code>) -> Self {
        Self {
            statements: statements.into_iter().collect(),
            ..Self::default()
        }
    }
}

/// A statement as a question to the solver.
pub(crate) struct Asked {
    /// It holds, and its code doesn't stop.
    pub holds: Formula,
    /// Its code does something that the model doesn't follow.
    outside: Vec<Issue>,
    /// How many items of a list it is about.
    pub needs: usize,
    /// What it says about single views.
    of: Vec<(NodeId, Formula)>,
}

impl<'p> Prover<'p> {
    /// Looks at a program, which must have been through [`mosaic_ir::mono`].
    pub fn new(program: &'p Program) -> Self {
        Self {
            program,
            options: Options::default(),
            names: Rc::new(Names::new(program)),
            worked_out: Rc::default(),
            assumed: Assumed::default(),
            only_proofs: false,
            languages: all_languages(program),
            sizes: text_sizes(program),
        }
    }

    /// The same, about fewer runs.
    pub(crate) fn assuming(&self, assumed: Assumed) -> Self {
        Self {
            program: self.program,
            options: self.options.clone(),
            names: self.names.clone(),
            worked_out: self.worked_out.clone(),
            assumed,
            only_proofs: self.only_proofs,
            languages: self.languages.clone(),
            sizes: self.sizes.clone(),
        }
    }

    /// The same for a few languages at a time, the program's own first.
    fn by_language(&self) -> Vec<Self> {
        let all = self.languages.clone().step_by(MOST_LANGUAGES);
        all.map(|start| Self {
            languages: start..self.languages.end.min(start + MOST_LANGUAGES),
            ..self.assuming(self.assumed)
        })
        .collect()
    }

    /// A machine that knows nothing yet but what themes are made of.
    fn machine(&self) -> Machine<'p> {
        let mut machine = Machine::new(self.program, Geometry::new(Cx::new()));
        machine.worked_out = self.worked_out.clone();
        machine.environment.text_sizes = self.sizes.clone();
        machine
    }

    /// Runs an example. Hundreds of them are tried for some answers, and each asks for the same tokens of the same themes.
    pub(crate) fn replay(
        &self,
        comp: CompId,
        example: Example,
        more: Option<Rc<dyn MoreFacts>>,
    ) -> Result<Replay<'p>, String> {
        Replay::on(&|| self.machine(), comp, example, more, &self.names)
    }

    /// What the views of the program are called.
    pub(crate) fn names(&self) -> &Names {
        &self.names
    }

    /// Decides every statement of every `spec` of a component.
    pub fn component(&self, comp: CompId) -> Vec<SpecAnswer> {
        let specs = 0..self.program.comps[comp].specs.len();
        specs.map(|index| self.spec(comp, index)).collect()
    }

    /// Decides the statements of a `spec`.
    pub fn spec(&self, comp: CompId, index: usize) -> SpecAnswer {
        let spec = &self.program.comps[comp].specs[index];
        let mut shared = Shared::new(&spec.asserts);
        match self.met(comp, &spec.givens, &mut shared) {
            Met::Yes => {}
            Met::No => return SpecAnswer::Contradiction,
            Met::TooHard => {
                return SpecAnswer::Unknown(vec![Reason {
                    span: spec.span,
                    why: Why::TooHard,
                }]);
            }
        }
        let statements = spec.asserts.iter().enumerate();
        let answers = statements.map(|(at, statement)| Answer {
            comp,
            spec: index,
            index: at,
            span: statement.expr.span,
            verdict: self.decide(comp, &spec.givens, statement, &mut shared),
        });
        SpecAnswer::Answers(answers.collect())
    }

    /// Whether some input meets the conditions, in some language.
    pub(crate) fn met(&self, comp: CompId, givens: &[Code], shared: &mut Shared<'_, 'p>) -> Met {
        let mut met = Met::No;
        let provers = self.by_language();
        shared.groups.resize_with(provers.len(), Group::default);
        for (prover, group) in provers.iter().zip(&mut shared.groups) {
            match prover.met_in(comp, givens, group) {
                Met::Yes => return Met::Yes,
                Met::TooHard => met = Met::TooHard,
                Met::No => {}
            }
            if !group.speaks() {
                break;
            }
        }
        met
    }

    fn met_in(&self, comp: CompId, givens: &[Code], group: &mut Group<'p>) -> Met {
        if let Some(met) = group.met {
            return met;
        }
        group.cases.resize_with(MOST_AT_ONCE + 1, || None);
        let first = group.cases[1].get_or_insert_with(|| self.case(comp, givens, 1));
        let cx = &mut first.machine.g.cx;
        let met = match cx.solver.check() {
            // For products it knows only limits, and proofs look at them more closely.
            Outcome::Sat(_)
                if !givens.is_empty()
                    && matches!(cx.prove_with_all(&Formula::FALSE), Outcome::Unsat(_)) =>
            {
                Met::No
            }
            Outcome::Sat(_) => Met::Yes,
            Outcome::Unsat(_) => Met::No,
            Outcome::Unknown(_) => Met::TooHard,
        };
        let is_circular = met == Met::No && first.machine.scene.has_circle;
        *group
            .met
            .insert(if is_circular { Met::TooHard } else { met })
    }

    /// Decides one statement about a component, for inputs that meet some conditions. The statement needn't be in a `spec` of the program:
    /// tools ask their own ones here.
    pub fn statement(&self, comp: CompId, givens: &[Code], statement: &Code) -> Verdict {
        let mut shared = Shared::new([statement]);
        self.decide(comp, givens, statement, &mut shared)
    }

    /// Whether a statement is proved, without looking for an example if it isn't.
    pub(crate) fn proves(&self, comp: CompId, givens: &[Code], statement: &Code) -> bool {
        for prover in self.by_language() {
            let mut speaks = true;
            if !prover.proves_in(comp, givens, statement, &mut speaks) {
                return false;
            }
            if !speaks {
                break;
            }
        }
        true
    }

    /// The same in the languages of this prover. `speaks` says afterwards whether they matter.
    fn proves_in(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        speaks: &mut bool,
    ) -> bool {
        let mut prover = self.assuming(self.assumed);
        prover.only_proofs = true;
        let mut at_once = 1;
        while !is_about_states(self.program, &statement.expr) {
            let mut case = self.case(comp, givens, at_once);
            let asked = case.ask(statement, &slack_to_prove());
            if asked.needs > MOST_AT_ONCE {
                return false;
            }
            if asked.needs > at_once {
                at_once = asked.needs;
                continue;
            }
            if prover.prove(&mut case, &asked).is_ok() && !case.machine.scene.has_circle {
                *speaks = case.machine.speaks();
                return true;
            }
            if case.machine.changing.is_empty() && !case.machine.scene.has_circle {
                return false;
            }
            break;
        }
        prover.statement(comp, givens, statement).is_proved()
    }

    /// Makes a component with inputs that meet the conditions. `at_once` is how many items of a list can be talked about at the same time.
    pub fn case(&self, comp: CompId, givens: &[Code], at_once: usize) -> Case<'p> {
        self.case_within(comp, givens, at_once, Limits::default())
    }

    fn case_within(
        &self,
        comp: CompId,
        givens: &[Code],
        at_once: usize,
        limits: Limits,
    ) -> Case<'p> {
        self.case_with(comp, givens, at_once, limits, None)
    }

    /// Makes a component for the state graph. `may_stop` says that code of its view may stop, which usually only counts in states where it
    /// doesn't.
    pub(crate) fn case_that(&self, comp: CompId, givens: &[Code], may_stop: bool) -> Case<'p> {
        self.case_with(comp, givens, 1, Limits::default(), Some(may_stop))
    }

    fn case_with(
        &self,
        comp: CompId,
        givens: &[Code],
        at_once: usize,
        limits: Limits,
        over_time: Option<bool>,
    ) -> Case<'p> {
        let mut stated = Leaves::new();
        let mut rounds = 0;
        loop {
            let known = stated.clone();
            let (mut case, met) = self.case_where(comp, givens, at_once, limits, over_time, known);
            if givens.is_empty() || rounds == MOST_ROUNDS {
                return case;
            }
            let new = case.machine.decided_inputs(&met);
            if new.is_empty() {
                return case;
            }
            stated.extend(new);
            rounds += 1;
        }
    }

    /// The same, where the conditions say that these inputs are constant. Also gives what the conditions are.
    fn case_where(
        &self,
        comp: CompId,
        givens: &[Code],
        at_once: usize,
        limits: Limits,
        over_time: Option<bool>,
        stated: Leaves,
    ) -> (Case<'p>, Formula) {
        let mut machine = self.machine();
        machine.spoken = self.languages.clone();
        machine.scene.may_stop = over_time == Some(true);
        machine.names_answers = over_time.is_none();
        machine.limits = limits;
        machine.limit_solver(self.options.steps);
        machine.more_facts.clone_from(&self.options.more);
        machine.scene.names = self.names.clone();
        machine.scene.singled_out = at_once;
        machine.scene.passed_is_plain = self.assumed.used_well;
        if self.assumed.usual_texts {
            machine.texts.usual = Some(self.options.measure.clone());
        }
        machine.has_cells = !self.assumed.usual_window;
        machine.fix_inputs(comp, givens);
        machine.stated.extend(stated);
        let scope = machine.show(comp);
        if self.assumed.usual_window {
            let g = &mut machine.g;
            let window = [&g.window.0, &g.window.1];
            let fact = Assumed::window_is_usual(window, [&g.given_width, &g.given_height]);
            g.cx.fact(fact);
        }
        if self.assumed.used_well {
            let used_well = machine.is_used_well();
            machine.g.cx.fact(used_well);
        }
        if let Some(more) = &self.options.more {
            let always = more.always(&mut machine, &scope);
            machine.g.cx.fact(always);
        }
        let mut met = Formula::TRUE;
        for given in givens {
            machine.reset_steps();
            let (holds, issues) = machine
                .isolated(|m| m.judge_given(&slack_of_givens(), |m| m.code(given, Some(&scope))));
            let (stops, outside): (Vec<_>, Vec<_>) = issues
                .into_iter()
                .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
            machine.scene.outside.extend(outside);
            for issue in stops {
                // A condition that stops isn't met.
                let fact = machine.doesnt_stop(&issue.when, &[]);
                machine.g.cx.fact(fact);
            }
            // Where a condition isn't followed, it may be met in other cases.
            let outside = Formula::or(machine.scene.outside.iter().map(|issue| issue.when.clone()));
            met = met & &holds;
            machine.g.cx.fact(holds | outside);
        }
        machine.texts.tie(&mut machine.g.cx);
        (Case { machine, scope }, met)
    }

    /// Decides one of several statements about the same component and with the same conditions.
    pub(crate) fn decide(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        shared: &mut Shared<'_, 'p>,
    ) -> Verdict {
        let together = self.decide_together(comp, givens, statement, shared);
        // Where only limits are known, a case can mix what holds at one size with what holds at another.
        let is_easier_apart = |reason: &Reason| matches!(reason.why, Why::TooHard | Why::Loose(_));
        let Verdict::Unknown(reasons) = &together else {
            return together;
        };
        let may_be = |reason: &Reason| matches!(reason.why, Why::MaybeUnreachable(_));
        // If nobody wrote the statement, it isn't worth the time.
        if self.sizes.len() > 1 && !self.assumed.usual_window && reasons.iter().any(may_be) {
            let usual = self.refute_at_usual_size(comp, givens, statement, shared);
            return usual.unwrap_or(together);
        }
        if !reasons.iter().any(is_easier_apart)
            || self.sizes.len() == 1
            // A proof means little then.
            || self.assumed.usual_texts
            || is_about_states(self.program, &statement.expr)
            || !shared.groups.iter().any(Group::grows)
            || shared.groups.iter().any(Group::is_large)
        {
            return together;
        }
        let apart = self.decide_by_size(comp, givens, statement, shared);
        apart.unwrap_or(together)
    }

    /// An example at the usual size of text, for a statement that is wrong in a state to which no way was found. With one size there are far fewer
    /// facts to read for each step, so the search gets further with the same work.
    fn refute_at_usual_size(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        shared: &Shared<'_, 'p>,
    ) -> Option<Verdict> {
        let usual = self.sizes.start;
        let prover = Self {
            sizes: usual..usual + 1,
            ..self.assuming(self.assumed)
        };
        let mut alone = Shared::new(shared.statements.iter().copied());
        let found = prover.decide_together(comp, givens, statement, &mut alone);
        matches!(found, Verdict::Refuted(_)).then_some(found)
    }

    /// The same for one size of text after the other, where it isn't known for all of them in one question. Each has a machine of its own, and
    /// only one is there at a time. The largest comes first: it is the one that most likely has an example, or isn't known either, which is
    /// `None`.
    fn decide_by_size(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        shared: &Shared<'_, 'p>,
    ) -> Option<Verdict> {
        let mut all = Verdict::Proved(Stats::default());
        for size in self.sizes.clone().rev() {
            let prover = Self {
                sizes: size..size + 1,
                ..self.assuming(self.assumed)
            };
            let mut alone = Shared::new(shared.statements.iter().copied());
            let next = prover.decide_together(comp, givens, statement, &mut alone);
            match next {
                Verdict::Proved(_) => all = all.and(next),
                Verdict::Refuted(_) => return Some(next),
                Verdict::Unknown(_) => return None,
            }
        }
        Some(all)
    }

    /// Decides it for all languages and sizes of text of this prover.
    fn decide_together(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        shared: &mut Shared<'_, 'p>,
    ) -> Verdict {
        let provers = self.by_language();
        let Shared { statements, groups } = shared;
        groups.resize_with(provers.len(), Group::default);
        let mut all: Option<Verdict> = None;
        for (prover, group) in provers.iter().zip(groups) {
            // A condition can be about the language.
            if provers.len() > 1 && !givens.is_empty() {
                let is_met = prover.met_in(comp, givens, group) != Met::No;
                if !is_met && group.speaks() {
                    continue;
                }
            }
            let next = prover.decide_in(comp, givens, statement, statements, group);
            let is_wrong = matches!(next, Verdict::Refuted(_));
            all = Some(match all {
                None => next,
                Some(before) => before.and(next),
            });
            if is_wrong || !group.speaks() {
                break;
            }
        }
        all.unwrap_or_else(|| Verdict::Proved(Stats::default()))
    }

    /// The same in the languages of this prover.
    fn decide_in(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        statements: &[&Code],
        group: &mut Group<'p>,
    ) -> Verdict {
        let Group {
            cases, explored, ..
        } = group;
        let explore = || self.explore(comp, givens, statements);
        if is_about_states(self.program, &statement.expr) {
            return self.over_time(comp, statement, explored.get_or_insert_with(explore));
        }
        let answer = self.decide_as_it_is(comp, givens, statement, cases);
        let has_states = |case: &Case<'_>| !case.machine.changing.is_empty();
        let Verdict::Unknown(reasons) = &answer else {
            return answer;
        };
        if !cases.iter().flatten().any(has_states) {
            return answer;
        }
        // If nobody asked for it, one good reason for looking is needed: a state in which it is wrong.
        let may_be = |reason: &Reason| matches!(reason.why, Why::MaybeUnreachable(_));
        if self.assumed.usual_window && !reasons.iter().any(may_be) {
            return answer;
        }
        // Does it hold in the states that the component gets into?
        let explored = explored.get_or_insert_with(explore);
        let later = self.in_later_states(comp, givens, statement, explored);
        later.unwrap_or(answer)
    }

    /// Decides a statement about any state, whether the component gets into it or not.
    fn decide_as_it_is(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        cases: &mut Vec<Option<Case<'p>>>,
    ) -> Verdict {
        let mut at_once = 1;
        loop {
            while cases.len() <= at_once {
                cases.push(None);
            }
            let case = cases[at_once].get_or_insert_with(|| self.case(comp, givens, at_once));
            let asked = case.ask(statement, &slack_to_prove());
            if asked.needs > at_once {
                if asked.needs > MOST_AT_ONCE {
                    return Verdict::Unknown(vec![Reason {
                        span: statement.expr.span,
                        why: Why::TooManyAtOnce(asked.needs),
                    }]);
                }
                at_once = asked.needs;
                continue;
            }
            return match self.prove(case, &asked) {
                Ok(_) if case.machine.scene.has_circle => {
                    let wrong = self.wrong_in_circles(comp, givens, statement, at_once);
                    wrong.unwrap_or_else(|| Verdict::Proved(Stats::default()))
                }
                Ok(stats) => Verdict::Proved(stats),
                Err(Some(reasons)) => {
                    let is_too_hard =
                        !self.only_proofs && reasons.iter().all(|r| matches!(r.why, Why::TooHard));
                    let found =
                        is_too_hard.then(|| self.refute_near(comp, givens, statement, case));
                    let refuted = found.flatten();
                    refuted.unwrap_or_else(|| {
                        let mut reasons = reasons;
                        if is_too_hard {
                            // To know more about these could make it easy.
                            reasons.extend(case.only_limits(&asked));
                            reasons.truncate(MOST_REASONS);
                        }
                        Verdict::Unknown(reasons)
                    })
                }
                Err(None) => self.refute(comp, givens, statement, case, &asked),
            };
        }
    }

    /// Whether a statement always holds. `Err(None)` if there is a case where it doesn't.
    pub(crate) fn prove(
        &self,
        case: &mut Case<'p>,
        asked: &Asked,
    ) -> Result<Stats, Option<Vec<Reason>>> {
        let cx = &mut case.machine.g.cx;
        let outside = asked.outside.iter().chain(&case.machine.scene.outside);
        let outside: Vec<_> = outside.collect();
        let any = Formula::or(outside.iter().map(|issue| issue.when.clone()));
        let goal = asked.holds.clone() & !&any;
        let mut steps = 0;
        let mut too_hard = Vec::new();
        let mut wrong = None;
        // Many small questions are easier than a large one. Each is asked with few facts first, and with all only if that isn't enough. Both
        // have their own time, and when that is over, nothing is asked about the parts that are left.
        let most = self.options.steps.saturating_mul(HARD_PARTS);
        let (mut read, mut taken) = (0, 0);
        for part in parts_of(cx, &goal) {
            if read < FIRST_ROUND {
                let before = cx.solver.facts_read();
                let proof = cx.prove_near(&part);
                read += cx.solver.facts_read() - before;
                if let Some(proof) = proof {
                    steps += proof.len();
                    continue;
                }
            }
            if taken >= most {
                too_hard.push(part);
                break;
            }
            let before = cx.solver.steps_taken();
            if let Some(proof) = cx.prove_beside(&part) {
                steps += proof.len();
            } else {
                match cx.prove_with_all(&part) {
                    Outcome::Unsat(proof) => steps += proof.len(),
                    Outcome::Unknown(_) => too_hard.push(part),
                    Outcome::Sat(model) => {
                        wrong = Some(model);
                        break;
                    }
                }
            }
            taken += cx.solver.steps_taken() - before;
            // Another part may still have an example, but there is no proof any more.
            if !too_hard.is_empty() && self.only_proofs {
                break;
            }
        }
        let Some(model) = wrong else {
            return if too_hard.is_empty() {
                Ok(stats(cx, steps))
            } else {
                Err(Some(case.too_hard(asked, &too_hard)))
            };
        };
        let is_in_the_way = |issue: &&&Issue| model.holds(&issue.when);
        let in_the_way: Vec<_> = outside.iter().filter(is_in_the_way).collect();
        if in_the_way.is_empty() {
            return Err(None);
        }
        // Is it only wrong where the model doesn't follow the program?
        match cx.solver.prove(&(asked.holds.clone() | any)) {
            Outcome::Unsat(_) => {}
            Outcome::Sat(_) => return Err(None),
            Outcome::Unknown(_) => return Err(Some(case.too_hard(asked, &[]))),
        }
        let reasons = in_the_way.into_iter().take(MOST_REASONS);
        Err(Some(reasons.map(|issue| reason_of(issue)).collect()))
    }
}

/// Conditions that all hold if and only if this one does. A name is taken apart as well: a fact says that it is the same as what it means.
fn parts_of(cx: &Cx, goal: &Formula) -> Vec<Formula> {
    let mut parts = Vec::new();
    let mut left = vec![(Formula::FALSE, goal.clone())];
    // `other | …` is what is left to look at, the first one last.
    while let Some((other, goal)) = left.pop() {
        let is_enough = parts.len() + left.len() >= MOST_PARTS;
        if let Some(meant) = cx.meaning(&goal)
            && !is_enough
        {
            left.push((other, meant.clone()));
            continue;
        }
        match &goal {
            Formula::And(all) if !is_enough => {
                let all = all.iter().rev();
                left.extend(all.map(|part| (other.clone(), part.clone())));
            }
            Formula::Not(inner) if !is_enough && matches!(**inner, Formula::Or(_)) => {
                let Formula::Or(all) = &**inner else {
                    unreachable!("it was looked at")
                };
                left.extend(all.iter().rev().map(|part| (other.clone(), !part)));
            }
            Formula::Or(any) if !is_enough => {
                let is_split = |part: &Formula| match part {
                    Formula::Bool(_) => matches!(cx.meaning(part), Some(Formula::And(_))),
                    Formula::And(_) => true,
                    Formula::Not(inner) => matches!(**inner, Formula::Or(_)),
                    _ => false,
                };
                // If there is more than one, the number of parts would be a product.
                let mut large = any.iter().filter(|part| is_split(part));
                match (large.next(), large.next()) {
                    (Some(one), None) => {
                        let rest = any.iter().filter(|part| !is_split(part)).cloned();
                        left.push((Formula::or(rest.chain([other])), one.clone()));
                    }
                    _ => parts.push(other | goal),
                }
            }
            _ => parts.push(other | goal),
        }
    }
    parts
}

pub(crate) fn stats(cx: &Cx, steps: usize) -> Stats {
    let vars = cx.solver.vars();
    Stats {
        variables: vars.numbers().len() + vars.bools().len(),
        facts: cx.solver.facts().len(),
        steps,
    }
}

/// Where to point at when a statement as a whole is too hard.
fn case_span(asked: &Asked) -> mosaic_base::Span {
    asked.outside.first().map(|i| i.span).unwrap_or_default()
}

fn reason_of(issue: &Issue) -> Reason {
    let (IssueKind::Outside(what) | IssueKind::Stop(what)) = &issue.kind;
    Reason {
        span: issue.span,
        why: Why::Outside(what.clone()),
    }
}

impl Case<'_> {
    /// Names the views of which these parts of a statement say something that is too hard to decide.
    fn too_hard(&self, asked: &Asked, parts: &[Formula]) -> Vec<Reason> {
        let cx = &self.machine.g.cx;
        let any_of = |formula: &Formula| match formula {
            Formula::Or(any) => any.to_vec(),
            one => vec![one.clone()],
        };
        let parts: Vec<_> = parts.iter().map(any_of).collect();
        let is_in = |own: &Formula| {
            let own = any_of(own);
            let mut parts = parts.iter();
            parts.any(|part| {
                let has = |one: &Formula| part.iter().any(|other| same_formula(one, other));
                own.iter().all(has)
            })
        };
        let mut reasons: Vec<Reason> = Vec::new();
        for (id, holds) in &asked.of {
            let span = self.machine.scene.nodes[id.0 as usize].span;
            if reasons.len() < MOST_TOO_HARD
                && reasons.iter().all(|reason| reason.span != span)
                && parts_of(cx, holds).iter().any(is_in)
            {
                reasons.push(Reason {
                    span,
                    why: Why::TooHard,
                });
            }
        }
        if reasons.is_empty() {
            reasons.push(Reason {
                span: case_span(asked),
                why: Why::TooHard,
            });
        }
        reasons
    }

    /// Turns a statement into a formula.
    pub(crate) fn ask(&mut self, statement: &Code, slack: &Rational) -> Asked {
        let scope = self.scope.clone();
        let m = &mut self.machine;
        m.reset_steps();
        m.asked_of.clear();
        let ((holds, needs), issues) =
            m.isolated(|m| m.judge(slack, |m| m.code(statement, Some(&scope))));
        m.texts.tie(&mut m.g.cx);
        let (stops, outside): (Vec<_>, Vec<_>) = issues
            .into_iter()
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        let stops = Formula::or(stops.into_iter().map(|issue| issue.when));
        Asked {
            holds: holds & !stops,
            outside,
            needs,
            of: std::mem::take(&mut m.asked_of),
        }
    }
}
