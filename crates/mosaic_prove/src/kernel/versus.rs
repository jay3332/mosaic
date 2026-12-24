//! Two functions on the same inputs: where they differ, and running both for one input.

use mosaic_ir::{FuncId, Program};

use super::answer::{Difference, Ran};
use super::cover::Condition;
use super::domain::Shape;
use super::graph::Graph;
use super::op::{Bits, Id, Op, Scalar};
use super::show;
use super::trace::{Gap, Limits, Traced, Tracer};
use super::value::{Unlike, Value};

/// Where two functions differ, as conditions on the inputs of a [`Shape`].
pub(crate) struct Versus {
    /// They differ if one of these holds, where `open` doesn't. Each is about one part of the results.
    pub parts: Vec<Condition>,
    /// For which inputs this isn't known.
    pub open: Id,
    pub gaps: Vec<Gap>,
}

/// Runs both functions for all inputs of a shape at once.
pub(crate) fn compare(shape: &mut Shape<'_>, funcs: [FuncId; 2]) -> Versus {
    let [a, b] = funcs.map(|func| shape.tracer.run(func, shape.args.clone()));
    let g = &mut shape.tracer.g;
    let mut gaps = a.gaps;
    gaps.extend(b.gaps);
    let mut open = g.or(a.open, b.open);
    let closed = g.not(open);
    let stops_differ = g.xor(a.stopped, b.stopped);
    let mut parts = vec![Condition {
        holds: g.and(closed, stops_differ),
        of: vec![a.stopped, b.stopped],
    }];
    if let (Some(a_value), Some(b_value)) = (&a.value, &b.value) {
        let runs = g.not(a.stopped);
        let runs = g.and(runs, closed);
        let mut differences = Vec::new();
        match differ(g, a_value, b_value, &mut differences) {
            Ok(()) => parts.extend(differences.into_iter().map(|part| Condition {
                holds: g.and(runs, part.holds),
                ..part
            })),
            Err(Unlike) => {
                open = g.truth(true);
                parts.clear();
                gaps.push(Gap {
                    span: shape.tracer.program.funcs[funcs[1]].span,
                    what: "whether the results are the same".into(),
                });
            }
        }
    }
    Versus { parts, open, gaps }
}

/// Conditions of which one holds if two values can be told apart. Parts that may come from different inputs get their own.
fn differ(g: &mut Graph, a: &Value, b: &Value, parts: &mut Vec<Condition>) -> Result<(), Unlike> {
    match (a, b) {
        (Value::Parts(a), Value::Parts(b)) if a.len() == b.len() => {
            for (a, b) in a.iter().zip(b.iter()) {
                differ(g, a, b, parts)?;
            }
        }
        (Value::Num(a), Value::Num(b)) if !g.is_real(*a) => {
            let may = g.may(*a) | g.may(*b);
            if may > 0xff && may <= u128::from(u64::MAX) {
                for byte in 0..8 {
                    if may >> (8 * byte) & 0xff == 0 {
                        continue;
                    }
                    let [a, b] = [a, b].map(|id| {
                        let by = g.int(8 * byte);
                        let moved = g.push(Op::Shr(*id, by));
                        g.wrap(moved, Bits::unsigned(8))
                    });
                    parts.push(Condition {
                        holds: g.ne(a, b),
                        of: vec![a, b],
                    });
                }
            } else {
                parts.push(Condition {
                    holds: g.ne(*a, *b),
                    of: vec![*a, *b],
                });
            }
        }
        _ => {
            let same = a.is_same(g, b)?;
            let mut of = Vec::new();
            numbers(a, &mut of);
            numbers(b, &mut of);
            parts.push(Condition {
                holds: g.not(same),
                of,
            });
        }
    }
    Ok(())
}

/// All numbers that a value consists of.
fn numbers(value: &Value, all: &mut Vec<Id>) {
    match value {
        Value::Num(id) => all.push(*id),
        Value::Parts(parts) | Value::List(parts) => {
            parts.iter().for_each(|part| numbers(part, all));
        }
        Value::Case(case, parts) => {
            all.push(*case);
            let parts = parts.iter().flatten().flatten();
            parts.for_each(|part| numbers(part, all));
        }
        Value::Option(has, inner) => {
            all.push(*has);
            inner.iter().for_each(|inner| numbers(inner, all));
        }
        Value::Map(entries) => {
            for (key, value) in entries.iter() {
                numbers(key, all);
                numbers(value, all);
            }
        }
        Value::Void | Value::Str(_) | Value::Func(..) => {}
    }
}

/// Runs functions for one input at a time.
pub(crate) struct Runner<'p> {
    program: &'p Program,
    funcs: [FuncId; 2],
    pub tracer: Tracer<'p>,
    /// Expressions of all runs so far.
    pub steps: u64,
}

/// A graph of constants with more nodes than this is started over.
const NODES: usize = 100_000;

impl<'p> Runner<'p> {
    pub fn new(program: &'p Program, funcs: [FuncId; 2]) -> Self {
        Self {
            program,
            funcs,
            tracer: Tracer::new(program, Graph::default(), Limits::ONE),
            steps: 0,
        }
    }

    /// Forgets values that were made before.
    pub fn refresh(&mut self) {
        if self.tracer.g.len() > NODES {
            self.tracer = Tracer::new(self.program, Graph::default(), Limits::ONE);
        }
    }

    /// Runs both functions. `Ok(None)` if they do the same, and `Err` if a run can't be followed.
    pub fn run(&mut self, args: &[Value]) -> Result<Option<Difference>, Vec<Gap>> {
        let mut all = Vec::with_capacity(2);
        for func in self.funcs {
            let traced = self.tracer.run(func, args.to_vec());
            self.steps += self.tracer.steps();
            if !self.tracer.g.is_false(traced.open) {
                return Err(traced.gaps);
            }
            all.push(traced);
        }
        let g = &mut self.tracer.g;
        let stops = |g: &Graph, traced: &Traced| !g.is_false(traced.stopped);
        let is_same = match (stops(g, &all[0]), stops(g, &all[1])) {
            (true, true) => true,
            (false, false) => match (&all[0].value, &all[1].value) {
                (Some(a), Some(b)) => match a.is_same(g, b) {
                    Ok(same) => g.is_true(same),
                    Err(Unlike) => return Err(Vec::new()),
                },
                _ => return Err(Vec::new()),
            },
            _ => false,
        };
        if is_same {
            return Ok(None);
        }
        let [expected, found] = [0, 1].map(|i| self.ran(&all[i], self.funcs[i]));
        let program = self.program;
        let func = &program.funcs[self.funcs[0]];
        let params = func.locals.raw.iter().skip(func.captures as usize);
        let inputs = params
            .zip(args)
            .map(|(local, value)| {
                let shown = show::value(program, &self.tracer.g, local.ty, value);
                (local.name.to_string(), shown)
            })
            .collect();
        Ok(Some(Difference {
            inputs,
            expected,
            found,
        }))
    }

    fn ran(&self, traced: &Traced, func: FuncId) -> Ran {
        let g = &self.tracer.g;
        match (traced.stops.first(), &traced.value) {
            (Some(stop), _) => Ran::Stops {
                why: stop.why.clone(),
                span: stop.span,
            },
            (None, Some(value)) => Ran::Gives(show::value(
                self.program,
                g,
                self.program.funcs[func].ret,
                value,
            )),
            (None, None) => Ran::Gives(String::new()),
        }
    }

    /// Whether a condition holds for a value.
    pub fn holds(&mut self, condition: FuncId, value: &Value) -> Option<bool> {
        let traced = self.tracer.run(condition, vec![value.clone()]);
        let g = &self.tracer.g;
        match traced.value {
            _ if !g.is_false(traced.open) => None,
            _ if !g.is_false(traced.stopped) => Some(false),
            Some(Value::Num(holds)) => Some(g.is_true(holds)),
            _ => None,
        }
    }

    /// Runs both functions for an input of a shape.
    pub fn input(
        &mut self,
        shape: &Shape<'_>,
        input: &[Scalar],
    ) -> Result<Option<Difference>, Vec<Gap>> {
        self.refresh();
        let args = shape.args(&mut self.tracer.g, input);
        self.run(&args)
    }
}
