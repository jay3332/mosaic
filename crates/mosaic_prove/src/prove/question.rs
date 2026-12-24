//! Questions about code that has nothing to do with views: conditions of types, and whether two functions do the same.

use mosaic_base::IndexVec;
use mosaic_ir::{Expr, FuncBody, FuncId, Local, LocalId, Stmt};
use mosaic_solver::{Formula, Minimum, Outcome, Term};

use super::example::leaves_in;
use super::{MOST_REASONS, Prover, reason_of, stats};
use crate::answer::{Fact, Input, Part, Reason, Refutation, Verdict, Why};
use crate::boxes::Geometry;
use crate::exec::{Frame, Issue, IssueKind, Leaves, Machine, Origin};
use crate::math::{Cx, is_true};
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
            reached.push(!stops);
            let when = Formula::and(reached);
            let holds = m.under(&when, |m| m.condition(q.goal, &mut frame));
            let (stops, more) = sorted(std::mem::take(&mut m.issues));
            outside.extend(more);
            Parts {
                reached: when,
                holds: holds & !stops,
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
            let reached = !stops;
            let value = m.under(&reached, |m| m.call(other, args, None));
            let equal = m.equal(&expected, &value);
            let (stops, more) = sorted(std::mem::take(&mut m.issues));
            outside.extend(more);
            Parts {
                reached,
                holds: equal & !stops,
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
                holds: holds & !stops,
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
        let mut m = Machine::new(self.program, Geometry::new(Cx::new()));
        m.limit_solver(self.options.steps);
        let parts = ask(&mut m);
        let any = Formula::or(parts.outside.iter().map(|issue| issue.when.clone()));
        let goal = parts.reached.clone().implies(parts.holds.clone() & !&any);
        let too_hard = || {
            Verdict::Unknown(vec![Reason {
                span,
                why: Why::TooHard,
            }])
        };
        match m.g.cx.prove(&goal) {
            Outcome::Unsat(proof) => return Verdict::Proved(stats(&m.g.cx, &proof)),
            Outcome::Unknown(_) => return too_hard(),
            Outcome::Sat(_) => {}
        }
        // The smallest values for which it is wrong.
        let size = size_of_values(&mut m);
        let goal = parts.reached.clone().implies(parts.holds.clone() | any);
        for _ in 0..MOST_ROUNDS {
            let model = match m.g.cx.solver.prove_or_minimize(&goal, &[size.clone()]) {
                Outcome::Sat(Minimum { model, .. }) => model,
                Outcome::Unsat(_) => break,
                Outcome::Unknown(_) => match m.g.cx.solver.prove(&goal) {
                    Outcome::Sat(model) => model,
                    Outcome::Unknown(_) => return too_hard(),
                    Outcome::Unsat(_) => break,
                },
            };
            let leaves = leaves_in(&m, &model, &|term| model.eval(term));
            if let Some(refutation) = self.check(span, leaves, &ask) {
                return Verdict::Refuted(Box::new(refutation));
            }
            let facts = m.g.cx.corrections(&model);
            if facts.is_empty() {
                break;
            }
            facts.into_iter().for_each(|fact| m.g.cx.fact(fact));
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
            return too_hard();
        }
        Verdict::Unknown(reasons)
    }

    /// Runs the code on constants. `None` if the goal holds, or isn't reached.
    fn check(
        &self,
        span: mosaic_base::Span,
        leaves: Leaves,
        ask: &impl Fn(&mut Machine<'p>) -> Parts,
    ) -> Option<Refutation> {
        let mut m = Machine::new(self.program, Geometry::new(Cx::new()));
        m.origin = Origin::Example(leaves.clone().into());
        let parts = ask(&mut m);
        let is_wrong = matches!(parts.holds, Formula::Const(false))
            && is_true(&parts.reached)
            && parts.outside.is_empty()
            && !m.g.cx.is_impossible;
        if !is_wrong {
            return None;
        }
        let mut inputs = Vec::new();
        for later in m.seen.clone() {
            let value = later.value.get().expect("it was looked at").clone();
            if matches!(value, Value::Parts(_)) {
                continue;
            }
            let value = m.shown(&value, later.ty);
            inputs.push(Input {
                path: later.path.to_string(),
                value,
            });
        }
        Some(Refutation {
            example: Example {
                leaves,
                ..Example::default()
            },
            inputs,
            steps: Vec::new(),
            boxes: Vec::new(),
            parts: vec![Part {
                span,
                fact: Fact::Is(false),
            }],
        })
    }
}

/// When the code stopped, and what the model doesn't follow.
fn sorted(issues: Vec<Issue>) -> (Formula, Vec<Issue>) {
    let (stops, outside): (Vec<_>, Vec<_>) = issues
        .into_iter()
        .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
    (Formula::or(stops.into_iter().map(|i| i.when)), outside)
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
