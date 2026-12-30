//! Questions about code that has nothing to do with views: conditions of types, and whether two functions do the same.

use mosaic_base::IndexVec;
use mosaic_ir::{Expr, FuncBody, FuncId, Local, LocalId, Stmt};
use mosaic_solver::{Formula, Minimum, Outcome, Term};

use super::example::leaves_in;
use super::search::ROUNDS_OF_AN_EXAMPLE;
use super::{MOST_REASONS, Prover, reason_of, stats};
use crate::answer::{Fact, Input, Part, Reason, Refutation, Verdict, Why};
use crate::exec::{Frame, Issue, IssueKind, Leaves, Limits, Machine, Origin};
use crate::math::is_true;
use crate::replay::Example;
use crate::value::Value;

/// Whether something holds at a place in a function, for all values of the locals there that meet some conditions.
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    /// The locals. Each can be anything that its type allows.
    pub locals: &'a IndexVec<LocalId, Local>,
    /// What is known where the question is asked: conditions around it, limits of loops.
    pub given: &'a [Expr],
    /// Runs before the goal, and didn't stop.
    pub before: &'a [Stmt],
    /// What should hold.
    pub goal: &'a Expr,
}

/// How often an example is tried whose products come out differently in a run.
const MOST_ROUNDS: usize = 5;

/// A question with its parts as formulas.
struct Parts {
    /// The conditions hold and the code before didn't stop.
    reached: Formula,
    /// The goal holds, and its code didn't stop.
    holds: Formula,
    /// What stops the code of the goal.
    stops: Vec<Issue>,
    outside: Vec<Issue>,
}

impl<'p> Prover<'p> {
    /// Decides a [`Question`]. A refutation has the smallest values of the locals that matter.
    pub fn question(&self, q: &Question<'_>) -> Verdict {
        let name = |id: LocalId| local_name(q.locals, id);
        let ask = |m: &mut Machine<'p>| {
            let mut frame = Frame::new(q.locals, None);
            for (id, local) in q.locals.iter_enumerated() {
                let value = m.outside_value(&name(id), local.ty);
                frame.set(id, value);
            }
            let mut reached = Vec::new();
            for given in q.given {
                reached.push(m.condition(given, &mut frame));
            }
            let when = Formula::and(reached.iter().cloned());
            m.under(&when, |m| {
                for stmt in q.before {
                    m.stmt(stmt, &mut frame);
                }
            });
            let (stops, mut outside) = sorted(std::mem::take(&mut m.issues));
            reached.push(!any_of(&stops));
            let when = Formula::and(reached);
            let holds = m.under(&when, |m| m.condition(q.goal, &mut frame));
            let (stops, more) = sorted(std::mem::take(&mut m.issues));
            outside.extend(more);
            Parts {
                reached: when,
                holds: holds & !any_of(&stops),
                stops,
                outside,
            }
        };
        self.pure(q.goal.span, ask)
    }

    /// Whether a function that gives a `bool` gives `true` for all arguments.
    pub fn always(&self, func: FuncId) -> Verdict {
        self.calls(func, |m, args| {
            let value = m.call(func, args, None);
            m.truth(&value)
        })
    }

    /// Whether two functions with the same parameters give the same for all arguments with which the first one doesn't stop.
    pub fn same(&self, reference: FuncId, other: FuncId) -> Verdict {
        let span = self.program.funcs[other].span;
        self.pure(span, |m| {
            let args = self.arguments(m, reference);
            let expected = m.call(reference, args.clone(), None);
            let (stops, mut outside) = sorted(std::mem::take(&mut m.issues));
            let reached = !any_of(&stops);
            let value = m.under(&reached, |m| m.call(other, args, None));
            let equal = m.equal(&expected, &value);
            let (stops, more) = sorted(std::mem::take(&mut m.issues));
            outside.extend(more);
            Parts {
                reached,
                holds: equal & !any_of(&stops),
                stops,
                outside,
            }
        })
    }

    fn calls(
        &self,
        func: FuncId,
        ask: impl Fn(&mut Machine<'p>, Vec<Value>) -> Formula,
    ) -> Verdict {
        let span = match &self.program.funcs[func].body {
            FuncBody::Expr(body) => body.span,
            _ => self.program.funcs[func].span,
        };
        self.pure(span, |m| {
            let args = self.arguments(m, func);
            let holds = ask(m, args);
            let (stops, outside) = sorted(std::mem::take(&mut m.issues));
            Parts {
                reached: Formula::TRUE,
                holds: holds & !any_of(&stops),
                stops,
                outside,
            }
        })
    }

    fn arguments(&self, m: &mut Machine<'p>, func: FuncId) -> Vec<Value> {
        let func = &self.program.funcs[func];
        let params = (func.captures..func.captures + func.params).map(LocalId);
        params
            .map(|id| m.outside_value(&local_name(&func.locals, id), func.locals[id].ty))
            .collect()
    }

    /// Decides a question about code. The code runs twice: on values that can be anything, and on those of an example.
    fn pure(&self, span: mosaic_base::Span, ask: impl Fn(&mut Machine<'p>) -> Parts) -> Verdict {
        let mut all: Option<Verdict> = None;
        self.in_each(|prover, _| {
            let mut m = prover.machine_within(Limits::default());
            let next = prover.pure_in(span, &ask, &mut m);
            let is_last = matches!(next, Verdict::Refuted(_));
            all = Some(match all.take() {
                None => next,
                Some(before) => before.and(next),
            });
            (!is_last).then(|| m.depends())
        });
        all.expect("a program has a language")
    }

    /// The same in the languages of this prover, with a machine for them.
    fn pure_in(
        &self,
        span: mosaic_base::Span,
        ask: &impl Fn(&mut Machine<'p>) -> Parts,
        m: &mut Machine<'p>,
    ) -> Verdict {
        let parts = ask(m);
        let any = any_of(&parts.outside);
        let goal = parts.reached.clone().implies(parts.holds.clone() & !any);
        let too_hard = Reason {
            span,
            why: Why::TooHard,
        };
        match m.g.cx.prove(&goal) {
            Outcome::Unsat(proof) => return Verdict::Proved(stats(&m.g.cx, proof.len())),
            Outcome::Unknown(_) => return Verdict::Unknown(vec![too_hard]),
            Outcome::Sat(_) => {}
        }
        if let Some(refutation) = self.simplest(span, m, &parts, ask) {
            return Verdict::Refuted(Box::new(refutation));
        }
        if m.skips_rounds {
            // Nothing is known about single rounds of a loop. A loop with a few rounds may do.
            let mut short = self.machine_within(Limits {
                few_rounds: Some(ROUNDS_OF_AN_EXAMPLE),
                ..Limits::default()
            });
            let parts = ask(&mut short);
            if let Some(refutation) = self.simplest(span, &mut short, &parts, ask) {
                return Verdict::Refuted(Box::new(refutation));
            }
        }
        let mut reasons: Vec<Reason> = parts.outside.iter().map(reason_of).collect();
        let cx = &m.g.cx;
        for id in cx.loose_in(&[parts.holds]) {
            let loose = &cx.loose[id.0 as usize];
            reasons.push(Reason {
                span: loose.span,
                why: Why::Loose(loose.what.clone()),
            });
        }
        reasons.truncate(MOST_REASONS);
        if reasons.is_empty() {
            reasons.push(too_hard);
        }
        Verdict::Unknown(reasons)
    }

    fn machine_within(&self, limits: Limits) -> Machine<'p> {
        let mut m = self.machine();
        m.spoken = self.languages.clone();
        m.limits = limits;
        m.limit_solver(self.options.steps);
        m
    }

    /// The smallest values for which a goal is wrong in a run.
    fn simplest(
        &self,
        span: mosaic_base::Span,
        m: &mut Machine<'p>,
        parts: &Parts,
        ask: &impl Fn(&mut Machine<'p>) -> Parts,
    ) -> Option<Refutation> {
        let size = size_of_values(m);
        let any = any_of(&parts.outside);
        let goal = parts.reached.clone().implies(parts.holds.clone() | any);
        let usual = m.g.cx.usual.clone();
        for is_usual in [true, false] {
            if is_usual && usual.is_empty() {
                continue;
            }
            let solver = &mut m.g.cx.solver;
            solver.push();
            for fact in usual.iter().filter(|_| is_usual) {
                solver.assert(fact.clone());
            }
            let found = self.closer(span, m, &goal, &size, ask);
            m.g.cx.solver.pop();
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// Values that are more and more like those of a run.
    fn closer(
        &self,
        span: mosaic_base::Span,
        m: &mut Machine<'p>,
        goal: &Formula,
        size: &Term,
        ask: &impl Fn(&mut Machine<'p>) -> Parts,
    ) -> Option<Refutation> {
        for _ in 0..MOST_ROUNDS {
            let solver = &mut m.g.cx.solver;
            let model = match solver.prove_or_minimize(goal, std::slice::from_ref(size)) {
                Outcome::Sat(Minimum { model, .. }) => model,
                Outcome::Unsat(_) => return None,
                Outcome::Unknown(_) => match solver.prove(goal) {
                    Outcome::Sat(model) => model,
                    _ => return None,
                },
            };
            let leaves = leaves_in(m, &model, &|term| model.eval(term));
            if let Some(refutation) = self.check(span, leaves, ask) {
                return Some(refutation);
            }
            let facts = m.g.cx.corrections(&model);
            if facts.is_empty() {
                return None;
            }
            for fact in facts {
                m.g.cx.solver.assert(fact);
            }
        }
        None
    }

    /// Runs the code on constants. `None` if the goal holds, or isn't reached.
    fn check(
        &self,
        span: mosaic_base::Span,
        leaves: Leaves,
        ask: &impl Fn(&mut Machine<'p>) -> Parts,
    ) -> Option<Refutation> {
        let mut m = self.machine();
        m.origin = Origin::Example(leaves.clone().into());
        let parts = ask(&mut m);
        let is_wrong = matches!(parts.holds, Formula::Const(false))
            && is_true(&parts.reached)
            && parts.outside.is_empty()
            && !m.g.cx.is_impossible;
        if !is_wrong {
            return None;
        }
        let mut inputs: Vec<Input> = Input::text_size(self.sizes.start).into_iter().collect();
        for later in m.seen.clone() {
            let value = later.value.get().expect("it was looked at").clone();
            // The parts of a value that is there as a whole already aren't inputs of their own.
            let is_part = |of: &Input| {
                let rest = later.path.strip_prefix(of.path.as_str());
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['[', '.', '?']))
            };
            if matches!(value, Value::Parts(_)) || inputs.iter().any(is_part) {
                continue;
            }
            let value = m.shown(&value, later.ty);
            inputs.push(Input {
                path: later.path.to_string(),
                value,
            });
        }
        let stop = parts.stops.iter().find(|issue| is_true(&issue.when));
        let part = match stop.map(|issue| (issue.span, &issue.kind)) {
            Some((span, IssueKind::Stop(why))) => Part {
                span,
                fact: Fact::Stops(why.clone()),
            },
            _ => Part {
                span,
                fact: Fact::Is(false),
            },
        };
        Some(Refutation {
            example: Example {
                leaves,
                ..Example::default()
            },
            inputs,
            steps: Vec::new(),
            boxes: Vec::new(),
            parts: vec![part],
        })
    }
}

/// What stops the code, and what the model doesn't follow.
fn sorted(issues: Vec<Issue>) -> (Vec<Issue>, Vec<Issue>) {
    let stops = |issue: &Issue| matches!(issue.kind, IssueKind::Stop(_));
    issues.into_iter().partition(stops)
}

fn any_of(issues: &[Issue]) -> Formula {
    Formula::or(issues.iter().map(|issue| issue.when.clone()))
}

/// What a local is called: its name, and its number if that isn't enough.
fn local_name(locals: &IndexVec<LocalId, Local>, id: LocalId) -> String {
    let name = locals[id].name;
    let same = locals.iter().filter(|other| other.name == name).count();
    if name.is_empty() || same > 1 {
        format!("{name}.{}", id.0)
    } else {
        name.to_string()
    }
}

/// How far everything that was looked at is from 0, or from being empty.
fn size_of_values(m: &mut Machine<'_>) -> Term {
    let mut size = Term::zero();
    for later in m.seen.clone() {
        if let Some(Value::Num(number)) = later.value.get() {
            size += m.g.cx.abs(number.clone());
        }
    }
    for list in m.lists.clone() {
        size += list.count.clone();
    }
    for count in m.texts.counts() {
        size += count.clone();
    }
    size
}
