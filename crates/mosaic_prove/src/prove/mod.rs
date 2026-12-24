//! Decides statements: asks the solver, and looks for an example where the answer is no.

mod example;
mod question;
mod search;

use std::rc::Rc;

use mosaic_ir::{Code, CompId, Program};
use mosaic_solver::{Formula, Outcome, Rational};

use crate::answer::{Answer, Reason, Stats, Verdict, Why};
use crate::boxes::Geometry;
use crate::exec::{Issue, IssueKind, Machine};
use crate::math::{Cx, is_false};
use crate::scene::Names;
use crate::scope::Scope;
use crate::spec::{MOST_AT_ONCE, MoreFacts};
pub use question::Question;

/// How far off a length may be for a statement to count as proved, in px: twice what the engine may be off.
fn slack_to_prove() -> Rational {
    Rational::new(1, 32)
}

/// How far off a length has to be for a statement to count as wrong, in px.
fn slack_to_refute() -> Rational {
    Rational::new(1, 16)
}

/// How precisely an example has to meet the conditions of a `spec`, in px.
fn slack_of_givens() -> Rational {
    Rational::new(1, 64)
}

/// How often the solver is told more about the products that it got wrong.
const MOST_CORRECTIONS: usize = 6;

/// The most reasons that an unknown answer names.
const MOST_REASONS: usize = 4;

/// How hard to try, and what else is known.
#[derive(Clone)]
pub struct Options {
    /// Steps that the solver may take for one question. The same number always gives the same answer.
    pub steps: u64,
    /// The state graph, or whatever else knows more than the view says.
    pub more: Option<Rc<dyn MoreFacts>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            steps: 2_000_000,
            more: None,
        }
    }
}

/// Decides statements about the components and functions of a program.
pub struct Prover<'p> {
    /// The program, after [`mosaic_ir::mono`].
    pub program: &'p Program,
    /// How hard to try.
    pub options: Options,
    names: Rc<Names>,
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

/// A statement as a question to the solver.
struct Asked {
    /// It holds, and its code doesn't stop.
    holds: Formula,
    /// Its code does something that the model doesn't follow.
    outside: Vec<Issue>,
    /// How many items of a list it is about.
    needs: usize,
}

impl<'p> Prover<'p> {
    /// Looks at a program, which must have been through [`mosaic_ir::mono`].
    pub fn new(program: &'p Program) -> Self {
        Self {
            program,
            options: Options::default(),
            names: Rc::new(Names::new(program)),
        }
    }

    /// Decides every statement of every `spec` of a component.
    pub fn component(&self, comp: CompId) -> Vec<SpecAnswer> {
        let specs = 0..self.program.comps[comp].specs.len();
        specs.map(|index| self.spec(comp, index)).collect()
    }

    /// Decides the statements of a `spec`.
    pub fn spec(&self, comp: CompId, index: usize) -> SpecAnswer {
        let spec = &self.program.comps[comp].specs[index];
        let mut cases: Vec<Option<Case<'p>>> = Vec::new();
        cases.resize_with(MOST_AT_ONCE + 1, || None);
        let first = cases[1].insert(self.case(comp, &spec.givens, 1));
        match first.machine.g.cx.solver.check() {
            Outcome::Sat(_) => {}
            Outcome::Unsat(_) => return SpecAnswer::Contradiction,
            Outcome::Unknown(_) => {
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
            verdict: self.decide(comp, &spec.givens, statement, &mut cases),
        });
        SpecAnswer::Answers(answers.collect())
    }

    /// Decides one statement about a component, for inputs that meet some conditions. The statement needn't be in a `spec` of the program:
    /// tools ask their own ones here.
    pub fn statement(&self, comp: CompId, givens: &[Code], statement: &Code) -> Verdict {
        self.decide(comp, givens, statement, &mut Vec::new())
    }

    /// Makes a component with inputs that meet the conditions. `at_once` is how many items of a list can be talked about at the same time.
    pub fn case(&self, comp: CompId, givens: &[Code], at_once: usize) -> Case<'p> {
        let mut machine = Machine::new(self.program, Geometry::new(Cx::new()));
        machine.limit_solver(self.options.steps);
        machine.more_facts.clone_from(&self.options.more);
        machine.scene.names = self.names.clone();
        machine.scene.singled_out = at_once;
        let scope = machine.show(comp);
        if let Some(more) = &self.options.more {
            let always = more.always(&mut machine, &scope);
            machine.g.cx.fact(always);
        }
        for given in givens {
            machine.reset_steps();
            let (holds, issues) = machine
                .isolated(|m| m.judge_given(&slack_of_givens(), |m| m.code(given, Some(&scope))));
            for issue in issues {
                match issue.kind {
                    // A condition that stops isn't met.
                    IssueKind::Stop(_) => machine.g.cx.fact(!issue.when),
                    IssueKind::Outside(_) => machine.scene.outside.push(issue),
                }
            }
            machine.g.cx.fact(holds);
        }
        Case { machine, scope }
    }

    fn decide(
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
                Ok(stats) => Verdict::Proved(stats),
                Err(Some(reasons)) => Verdict::Unknown(reasons),
                Err(None) => self.refute(comp, givens, statement, case, &asked),
            };
        }
    }

    /// Whether a statement always holds. `Err(None)` if there is a case where it doesn't.
    fn prove(&self, case: &mut Case<'p>, asked: &Asked) -> Result<Stats, Option<Vec<Reason>>> {
        let too_hard = || {
            Some(vec![Reason {
                span: case_span(asked),
                why: Why::TooHard,
            }])
        };
        let cx = &mut case.machine.g.cx;
        let outside = asked.outside.iter().chain(&case.machine.scene.outside);
        let outside: Vec<_> = outside.collect();
        let any = Formula::or(outside.iter().map(|issue| issue.when.clone()));
        let goal = asked.holds.clone() & !&any;
        for round in 0..=MOST_CORRECTIONS {
            match cx.solver.prove(&goal) {
                Outcome::Unsat(proof) => {
                    let vars = cx.solver.vars();
                    return Ok(Stats {
                        variables: vars.numbers().len() + vars.bools().len(),
                        facts: cx.solver.facts().len(),
                        steps: proof.len(),
                    });
                }
                Outcome::Unknown(_) => return Err(too_hard()),
                Outcome::Sat(model) => {
                    // It may only be wrong because the solver knows too little about products.
                    let facts = cx.corrections(&model);
                    if facts.is_empty() || round == MOST_CORRECTIONS {
                        break;
                    }
                    facts.into_iter().for_each(|fact| cx.fact(fact));
                }
            }
        }
        if is_false(&any) {
            return Err(None);
        }
        // Is it only wrong where the model doesn't follow the program?
        match cx.solver.prove(&(asked.holds.clone() | any)) {
            Outcome::Unsat(_) => {}
            Outcome::Sat(_) => return Err(None),
            Outcome::Unknown(_) => return Err(too_hard()),
        }
        let mut reasons = Vec::new();
        for issue in outside {
            if reasons.len() == MOST_REASONS {
                break;
            }
            if !matches!(cx.solver.prove(&!&issue.when), Outcome::Unsat(_)) {
                reasons.push(reason_of(issue));
            }
        }
        Err(Some(reasons))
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
    /// Turns a statement into a formula.
    fn ask(&mut self, statement: &Code, slack: &Rational) -> Asked {
        let scope = self.scope.clone();
        let m = &mut self.machine;
        m.reset_steps();
        let ((holds, needs), issues) =
            m.isolated(|m| m.judge(slack, |m| m.code(statement, Some(&scope))));
        let (stops, outside): (Vec<_>, Vec<_>) = issues
            .into_iter()
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        let stops = Formula::or(stops.into_iter().map(|issue| issue.when));
        Asked {
            holds: holds & !stops,
            outside,
            needs,
        }
    }
}
