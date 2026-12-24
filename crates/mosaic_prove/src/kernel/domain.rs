//! What a kernel can be called with.
//!
//! A value is taken apart into its numbers. Which case an enum is and whether an optional holds something isn't one of them if that says which
//! other numbers there are: instead, each combination of cases is looked at on its own, as a [`Shape`].

use std::collections::HashMap;

use mosaic_ir::{Dim, FuncId, IntTy, Program, RefinedId, Ty, TyId};

use super::columns::{self, Digit};
use super::graph::{Graph, Range};
use super::op::{Id, Op, Scalar};
use super::trace::{Limits, Tracer};
use super::value::Value;
use super::values::Values;

/// A number that is part of the input.
#[derive(Clone, Debug)]
pub(crate) struct Leaf {
    /// Of `Bool`, integers, `Char`, `Color`, floats and quantities, and of an enum whose cases have no parts.
    pub ty: TyId,
    /// `None` for infinitely many values, as those of `float`.
    pub values: Option<Values>,
}

/// All inputs with the same cases.
pub(crate) struct Shape<'p> {
    /// Has the inputs, and can run code on them.
    pub tracer: Tracer<'p>,
    pub leaves: Vec<Leaf>,
    /// The arguments in terms of the inputs.
    pub args: Vec<Value>,
    /// For which inputs the conditions of refinement types hold that `leaves` doesn't show.
    pub allowed: Id,
}

/// Why there are no shapes.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Limitless {
    /// A type has infinitely many values, or some that aren't made of numbers.
    Infinite(TyId),
    /// Too many combinations of cases.
    Cases,
    /// It isn't known for which values a condition holds.
    Condition(RefinedId),
}

/// Combinations of cases looked at.
const SHAPES: usize = 1024;

/// So many values are tried to find out for which ones a condition holds.
const TRIED: u64 = 1 << 24;

/// So many separate ranges are kept.
const SPANS: usize = 1 << 16;

/// Goes through all combinations of choices.
#[derive(Default)]
struct Choices {
    chosen: Vec<(usize, usize)>,
    at: usize,
}

/// Makes the inputs for calls of functions with some parameters.
pub(crate) struct Domain<'p> {
    program: &'p Program,
    params: Vec<TyId>,
    conditions: HashMap<(RefinedId, Option<(i128, i128)>), Known>,
}

/// What is known about the numbers for which a condition holds.
#[derive(Clone, Debug)]
struct Known {
    /// Contains all of them.
    values: Values,
    /// There are no others in `values`.
    is_exact: bool,
}

impl<'p> Domain<'p> {
    pub fn new(program: &'p Program, params: Vec<TyId>) -> Self {
        Self {
            program,
            params,
            conditions: HashMap::new(),
        }
    }

    pub fn shapes(&mut self) -> Result<Vec<Shape<'p>>, Limitless> {
        let mut choices = Choices::default();
        let mut shapes = Vec::new();
        loop {
            choices.at = 0;
            let mut g = Graph::default();
            let allowed = g.truth(true);
            let mut shape = Shape {
                tracer: Tracer::new(self.program, g, Limits::ALL),
                leaves: Vec::new(),
                args: Vec::new(),
                allowed,
            };
            for ty in self.params.clone() {
                let arg = self.value(&mut shape, ty, &mut choices, &mut Vec::new())?;
                shape.args.push(arg);
            }
            shapes.push(shape);
            if !choices.next() {
                return Ok(shapes);
            }
            if shapes.len() == SHAPES {
                return Err(Limitless::Cases);
            }
        }
    }

    fn value(
        &mut self,
        shape: &mut Shape<'p>,
        ty: TyId,
        choices: &mut Choices,
        inside: &mut Vec<TyId>,
    ) -> Result<Value, Limitless> {
        let program = self.program;
        if inside.contains(&ty) {
            return Err(Limitless::Infinite(ty));
        }
        let whole = |least, most| (Range::Int(least, most), Some(Values::span(least, most)));
        let (range, values) = match program.types.get(ty) {
            Ty::Bool => whole(0, 1),
            Ty::Int(int) => whole(int.range().0, int.range().1),
            Ty::Dim(Dim::Bytes) => whole(IntTy::I64.range().0, IntTy::I64.range().1),
            Ty::Color => whole(0, u32::MAX.into()),
            Ty::Char => (
                Range::Int(0, 0x10_ffff),
                Values::spans([(0, 0xd7ff), (0xe000, 0x10_ffff)]),
            ),
            Ty::Float32 => (Range::Real, Some(Values::Singles)),
            Ty::Float | Ty::Dim(_) => (Range::Real, None),
            Ty::Enum(id, _) if is_plain(program, ty) && !program.enums[*id].cases.is_empty() => {
                whole(0, program.enums[*id].cases.len() as i128 - 1)
            }
            Ty::Void => return Ok(Value::Void),
            Ty::Refined(id) => return self.refined(shape, *id, choices, inside),
            Ty::Struct(id, _) => {
                inside.push(ty);
                let fields = program.structs[*id].fields.iter();
                let parts: Result<Vec<_>, _> = fields
                    .map(|f| self.value(shape, f.ty, choices, inside))
                    .collect();
                inside.pop();
                return Ok(Value::parts(parts?));
            }
            Ty::Tuple(types) => {
                let parts: Result<Vec<_>, _> = types
                    .iter()
                    .map(|ty| self.value(shape, *ty, choices, inside))
                    .collect();
                return Ok(Value::parts(parts?));
            }
            Ty::Optional(inner) => {
                return Ok(if choices.choose(2) == 0 {
                    Value::none(&mut shape.tracer.g)
                } else {
                    let value = self.value(shape, *inner, choices, inside)?;
                    Value::some(&mut shape.tracer.g, value)
                });
            }
            Ty::Enum(id, _) if !program.enums[*id].cases.is_empty() => {
                let cases = &program.enums[*id].cases;
                let case = choices.choose(cases.len());
                inside.push(ty);
                let parts: Result<Vec<_>, _> = cases[case]
                    .payload
                    .iter()
                    .map(|(_, ty)| self.value(shape, *ty, choices, inside))
                    .collect();
                inside.pop();
                return Ok(Value::case(
                    &mut shape.tracer.g,
                    cases.len(),
                    case as u32,
                    parts?,
                ));
            }
            _ => return Err(Limitless::Infinite(ty)),
        };
        let id = shape.tracer.g.input(range);
        shape.leaves.push(Leaf { ty, values });
        Ok(number(program, ty, id))
    }

    fn refined(
        &mut self,
        shape: &mut Shape<'p>,
        id: RefinedId,
        choices: &mut Choices,
        inside: &mut Vec<TyId>,
    ) -> Result<Value, Limitless> {
        let program = self.program;
        let refined = &program.refined[id];
        let before = shape.leaves.len();
        let value = self.value(shape, refined.base, choices, inside)?;
        if let Value::Num(input) = value
            && shape.leaves.len() == before + 1
            && let Some(values) = shape.leaves[before].values.clone()
        {
            let known = self.known(id, refined.condition, shape.leaves[before].ty, values)?;
            if let Some((least, most)) = known.values.bounds() {
                shape.tracer.g.narrow_input(input, (least, most));
            }
            shape.leaves[before].values = Some(known.values);
            if known.is_exact {
                return Ok(value);
            }
        }
        let holds = holds(&mut shape.tracer, refined.condition, value.clone())
            .ok_or(Limitless::Condition(id))?;
        shape.allowed = shape.tracer.g.and(shape.allowed, holds);
        Ok(value)
    }

    /// For which numbers a condition holds.
    fn known(
        &mut self,
        id: RefinedId,
        condition: FuncId,
        ty: TyId,
        values: Values,
    ) -> Result<Known, Limitless> {
        let key = (id, values.bounds());
        if let Some(known) = self.conditions.get(&key) {
            return Ok(known.clone());
        }
        let known =
            find_known(self.program, condition, ty, values).ok_or(Limitless::Condition(id))?;
        self.conditions.insert(key, known.clone());
        Ok(known)
    }
}

impl Choices {
    fn choose(&mut self, count: usize) -> usize {
        if self.at == self.chosen.len() {
            self.chosen.push((0, count));
        }
        self.at += 1;
        self.chosen[self.at - 1].0
    }

    /// The next combination, if there is one.
    fn next(&mut self) -> bool {
        self.chosen.truncate(self.at);
        while let Some((at, count)) = self.chosen.pop() {
            if at + 1 < count {
                self.chosen.push((at + 1, count));
                return true;
            }
        }
        false
    }
}

/// Whether none of the cases of an enum has parts.
fn is_plain(program: &Program, ty: TyId) -> bool {
    match program.types.get(ty) {
        Ty::Enum(id, _) => program.enums[*id]
            .cases
            .iter()
            .all(|c| c.payload.is_empty()),
        _ => false,
    }
}

/// The value that a number stands for.
fn number(program: &Program, ty: TyId, id: Id) -> Value {
    match program.types.get(ty) {
        Ty::Enum(of, _) => {
            let count = program.enums[*of].cases.len();
            Value::Case(id, vec![Some(Vec::new()); count].into())
        }
        _ => Value::Num(id),
    }
}

/// When a condition holds for a value. `None` if that isn't known for some.
fn holds(tracer: &mut Tracer<'_>, condition: FuncId, value: Value) -> Option<Id> {
    let traced = tracer.run(condition, vec![value]);
    if !tracer.g.is_false(traced.open) {
        return None;
    }
    let Some(Value::Num(holds)) = traced.value else {
        return Some(tracer.g.truth(false));
    };
    // A value for which the condition stops the program never gets the type.
    let runs = tracer.g.not(traced.stopped);
    Some(tracer.g.and(runs, holds))
}

fn find_known(program: &Program, condition: FuncId, ty: TyId, values: Values) -> Option<Known> {
    let trace = |bounds: Option<(i128, i128)>| {
        let mut g = Graph::default();
        let input = g.input(bounds.map_or(Range::Real, |(least, most)| Range::Int(least, most)));
        let value = number(program, ty, input);
        let mut tracer = Tracer::new(program, g, Limits::ALL);
        let holds = holds(&mut tracer, condition, value)?;
        Some((tracer.g, input, holds))
    };
    let Some(mut bounds) = values.bounds() else {
        return Some(Known {
            values,
            is_exact: false,
        });
    };
    // A narrower range can show that the condition holds for all of it, or narrow it further.
    let (mut g, mut input, mut holds) = trace(Some(bounds))?;
    for _ in 0..4 {
        let narrowed = narrow(&g, holds, input, bounds, true);
        if narrowed == bounds || narrowed.0 > narrowed.1 {
            break;
        }
        bounds = narrowed;
        (g, input, holds) = trace(Some(bounds))?;
    }
    let inside = |(least, most): (i128, i128)| match &values {
        Values::Spans(spans) => {
            let parts = spans
                .iter()
                .map(|(a, b, _)| (*a.max(&least), *b.min(&most)));
            Values::spans(parts.filter(|(a, b)| a <= b))
        }
        _ => None,
    };
    let values = inside(bounds)?;
    if g.is_true(holds) {
        return Some(Known {
            values,
            is_exact: true,
        });
    }
    if g.is_false(holds) {
        return Some(Known {
            values: Values::spans([])?,
            is_exact: true,
        });
    }
    if values.exact_count() <= TRIED.into() {
        let digit = Digit {
            input: 0,
            values: values.clone(),
        };
        if let Some(all) = columns::collect(&g, &[digit], holds, SPANS) {
            let mut spans: Vec<(i128, i128)> = Vec::new();
            for value in all {
                let value = value[0].int();
                match spans.last_mut() {
                    Some(last) if last.1 + 1 == value => last.1 = value,
                    _ => spans.push((value, value)),
                }
            }
            return Some(Known {
                values: Values::spans(spans)?,
                is_exact: true,
            });
        }
    }
    Some(Known {
        values,
        is_exact: false,
    })
}

/// A range outside of which `condition` isn't `wanted`, from the comparisons that it consists of.
fn narrow(g: &Graph, condition: Id, input: Id, bounds: (i128, i128), wanted: bool) -> (i128, i128) {
    let both = |a: (i128, i128), b: (i128, i128)| (a.0.max(b.0), a.1.min(b.1));
    let either = |a: (i128, i128), b: (i128, i128)| {
        if a.0 > a.1 {
            b
        } else if b.0 > b.1 {
            a
        } else {
            (a.0.min(b.0), a.1.max(b.1))
        }
    };
    let inner = |id, wanted| narrow(g, id, input, bounds, wanted);
    match g.op(condition) {
        Op::BitAnd(a, b) if g.is_truth(a) && g.is_truth(b) => {
            let (a, b) = (inner(a, wanted), inner(b, wanted));
            if wanted { both(a, b) } else { either(a, b) }
        }
        Op::BitOr(a, b) if g.is_truth(a) && g.is_truth(b) => {
            let (a, b) = (inner(a, wanted), inner(b, wanted));
            if wanted { either(a, b) } else { both(a, b) }
        }
        Op::BitXor(a, b) if g.is_true(a) && g.is_truth(b) => inner(b, !wanted),
        Op::BitXor(a, b) if g.is_true(b) && g.is_truth(a) => inner(a, !wanted),
        Op::Lt(a, b) if a == input => match wanted {
            true => both(bounds, (i128::MIN, g.bounds(b).1 - 1)),
            false => both(bounds, (g.bounds(b).0, i128::MAX)),
        },
        Op::Lt(a, b) if b == input => match wanted {
            true => both(bounds, (g.bounds(a).0 + 1, i128::MAX)),
            false => both(bounds, (i128::MIN, g.bounds(a).1)),
        },
        Op::Eq(a, b) if wanted && a == input => both(bounds, g.bounds(b)),
        Op::Eq(a, b) if wanted && b == input => both(bounds, g.bounds(a)),
        Op::Int(value) if (value != 0) != wanted => (1, 0),
        _ => bounds,
    }
}

impl Shape<'_> {
    /// How many inputs there are at most, or `None` for infinitely many.
    pub fn count(&self) -> Option<u128> {
        self.leaves.iter().try_fold(1u128, |all, leaf| {
            Some(all.saturating_mul(leaf.values.as_ref()?.exact_count()))
        })
    }

    /// The arguments for known numbers.
    pub fn args(&self, g: &mut Graph, inputs: &[Scalar]) -> Vec<Value> {
        let mut known = HashMap::new();
        for (i, value) in inputs.iter().enumerate() {
            known.insert(i as u32, g.scalar(*value));
        }
        let args = self.args.iter();
        args.map(|arg| replaced(&self.tracer.g, g, arg, &known))
            .collect()
    }
}

/// A value whose numbers are inputs or constants, in another graph.
fn replaced(from: &Graph, to: &mut Graph, value: &Value, inputs: &HashMap<u32, Id>) -> Value {
    let id = |to: &mut Graph, id: Id| match from.op(id) {
        Op::Input(input) => inputs[&input],
        other => to.push(other),
    };
    let all = |to: &mut Graph, parts: &[Value]| -> Vec<Value> {
        let parts = parts.iter();
        parts.map(|part| replaced(from, to, part, inputs)).collect()
    };
    match value {
        Value::Num(a) => Value::Num(id(to, *a)),
        Value::Parts(parts) => Value::parts(all(to, parts)),
        Value::Case(case, parts) => {
            let parts: Vec<_> = parts
                .iter()
                .map(|parts| parts.as_ref().map(|parts| all(to, parts)))
                .collect();
            Value::Case(id(to, *case), parts.into())
        }
        Value::Option(has, inner) => {
            let inner = inner.as_ref();
            let inner = inner.map(|inner| replaced(from, to, inner, inputs).into());
            Value::Option(id(to, *has), inner)
        }
        other => other.clone(),
    }
}
