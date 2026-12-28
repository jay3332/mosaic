//! Finds out whether a version of a kernel matches its `reference`, in the way that the kernel asks for.

use std::sync::Arc;

use mosaic_base::Span;
use mosaic_ir::{Dim, FuncId, Program, Ty, TyId, Verify};

use super::answer::{Difference, How, Outcome};
use super::blast::{Blasted, blast};
use super::columns::{self, Digit};
use super::cover::{self, Condition, Covered};
use super::domain::{Domain, Shape};
use super::floats;
use super::graph::Graph;
use super::normal::normalize;
use super::op::{Bits, Id, Op, Scalar};
use super::sample::{self, Random};
use super::show::is_single;
use super::simpler::{simpler, simpler_in, simplest};
use super::sweep::{Effort, Swept, sweep};
use super::trace::Gap;
use super::value::Value;
use super::values::Values;
use super::versus::{Runner, Versus, compare};
use crate::answer::{Reason, Why};

/// All of this many inputs are tried if a kernel asks for it. The language says that at least these have to be.
const ALL: u128 = 1 << 32;

/// So many are gone through to count those that a condition leaves, to see whether there are too many.
const FILTERED: u128 = 1 << 34;

/// So many operations are done to try inputs that nobody asked for, about a minute. A loop can make each input cost a million of them.
const TRIED: u128 = 1 << 36;

/// Trying this many inputs is faster than circuits.
const FEW: u128 = 1 << 24;

/// Inputs that are tried before anything else.
const FIRST: usize = 4096;

/// Inputs that are run on their own because the graph doesn't say what happens.
const ALONE: usize = 1 << 16;

/// Expressions that such runs evaluate together.
const STEPS: u64 = 20_000_000;

/// Numbers with more separate ranges are only looked at by trying them.
const GAPS: usize = 64;

/// Tries to find a simpler input.
const SIMPLER: usize = 4000;

/// Two functions to compare: the `reference` and another version.
pub(crate) struct Question<'p> {
    pub program: &'p Program,
    pub funcs: [FuncId; 2],
    pub verify: Verify,
}

/// What is known about a shape, or about an open part of it.
enum Part {
    /// The versions do the same.
    Same {
        inputs: Option<u128>,
        how: How,
    },
    Differs(Box<Difference>),
    /// More inputs would have to be tried than wanted.
    TooMany,
    Unknown(Vec<Reason>),
}

impl<'p> Question<'p> {
    /// The answer. `Outcome::Unknown` without reasons if the parameters aren't made of numbers.
    pub fn answer(&self) -> Outcome {
        let mut domain = Domain::new(self.program, self.params());
        let shapes = domain.shapes();
        match self.verify {
            Verify::Sampled(count) => match shapes {
                Ok(shapes) => self.sampled(shapes, count),
                Err(_) => self.sampled_values(count),
            },
            Verify::Exhaustive | Verify::Solver => {
                let is_solver = matches!(self.verify, Verify::Solver);
                match shapes {
                    Ok(shapes) if is_solver || shapes.iter().all(|s| s.count().is_some()) => {
                        self.proved(shapes, is_solver)
                    }
                    Ok(_) => Outcome::TooMany { inputs: None },
                    Err(_) if !is_solver => Outcome::TooMany { inputs: None },
                    Err(_) => match self.sampled_values(FIRST as u64) {
                        Outcome::Refuted(difference) => Outcome::Refuted(difference),
                        _ => Outcome::Unknown(Vec::new()),
                    },
                }
            }
        }
    }

    fn params(&self) -> Vec<TyId> {
        let func = &self.program.funcs[self.funcs[0]];
        let params = func.locals.raw.iter().skip(func.captures as usize);
        params.take(func.params as usize).map(|p| p.ty).collect()
    }

    fn span(&self) -> Span {
        self.program.funcs[self.funcs[1]].span
    }

    fn proved(&self, mut shapes: Vec<Shape<'p>>, is_solver: bool) -> Outcome {
        let mut count = Some(0u128);
        let mut how = How::Form;
        for shape in &mut shapes {
            match self.shape(shape, is_solver) {
                Part::Same {
                    inputs,
                    how: this_how,
                } => {
                    count = count.zip(inputs).and_then(|(a, b)| a.checked_add(b));
                    how = match (how, this_how) {
                        (How::Tried { runs: a }, How::Tried { runs: b }) => How::Tried {
                            runs: a.saturating_add(b),
                        },
                        (How::Form, other) | (other, How::Form) => other,
                        (How::Circuits, _) | (_, How::Circuits) => How::Circuits,
                        (How::Arithmetic, _) | (_, How::Arithmetic) => How::Arithmetic,
                    };
                }
                Part::Differs(difference) => return Outcome::Refuted(difference),
                Part::Unknown(reasons) => return Outcome::Unknown(reasons),
                Part::TooMany => {
                    let counts = shapes.iter().map(Shape::count);
                    let inputs = counts.sum::<Option<u128>>().filter(|n| *n < u128::MAX);
                    return Outcome::TooMany { inputs };
                }
            }
        }
        Outcome::Proved { inputs: count, how }
    }

    fn shape(&self, shape: &mut Shape<'p>, is_solver: bool) -> Part {
        let count = shape.count();
        if count == Some(0) {
            return Part::Same {
                inputs: count,
                how: How::Form,
            };
        }
        let versus = compare(shape, self.funcs);
        let mut check = Check {
            question: self,
            shape,
            runner: Runner::new(self.program, self.funcs),
            versus,
        };
        if let Some(difference) = check.first_inputs() {
            return Part::Differs(difference.into());
        }
        let mut answer = check.parts(is_solver);
        if let Part::Same { inputs, .. } = &mut answer {
            if check.shape.tracer.g.is_true(check.shape.allowed) {
                *inputs = count;
            }
            match check.open(is_solver) {
                Part::Same { .. } => {}
                other => return other,
            }
        }
        answer
    }

    fn sampled(&self, mut shapes: Vec<Shape<'p>>, count: u64) -> Outcome {
        let wanted = count;
        let mut left = count;
        let shape_count = shapes.len() as u64;
        let mut random = Random::new(count);
        for (at, shape) in shapes.iter_mut().enumerate() {
            let own = (left.div_ceil(shape_count - at as u64)).min(left);
            if own == 0 {
                break;
            }
            let versus = compare(shape, self.funcs);
            let mut check = Check {
                question: self,
                shape,
                runner: Runner::new(self.program, self.funcs),
                versus,
            };
            match check.sampled(own, &mut random) {
                Ok(tried) => left -= tried.min(left),
                Err(Part::Differs(difference)) => return Outcome::Refuted(difference),
                Err(Part::Unknown(reasons)) => return Outcome::Unknown(reasons),
                Err(_) => return self.unknown(Why::TooHard),
            }
        }
        Outcome::Tested {
            inputs: wanted - left,
        }
    }

    fn unknown(&self, why: Why) -> Outcome {
        Outcome::Unknown(vec![Reason {
            span: self.span(),
            why,
        }])
    }

    /// Tries values of any type, one by one.
    fn sampled_values(&self, count: u64) -> Outcome {
        let params = self.params();
        let mut random = Random::new(count);
        let mut runner = Runner::new(self.program, self.funcs);
        let mut tried = 0;
        // Conditions of refinement types may rule out most values.
        for _ in 0..count.saturating_mul(16) {
            if tried == count || runner.steps > STEPS {
                break;
            }
            runner.refresh();
            let g = &mut runner.tracer.g;
            let args: Option<Vec<Value>> = params
                .iter()
                .map(|ty| sample::value(self.program, g, *ty, &mut random, 0))
                .collect();
            let Some(args) = args else {
                return self.unknown(Why::Outside("a parameter of this type".into()));
            };
            if !self.fits(&mut runner, &args) {
                continue;
            }
            tried += 1;
            match runner.run(&args) {
                Ok(None) => {}
                Ok(Some(difference)) => {
                    let difference = self.simpler_values(&mut runner, args, difference);
                    return Outcome::Refuted(difference.into());
                }
                Err(gaps) => return Outcome::Unknown(self.reasons(&gaps)),
            }
        }
        if tried == 0 && count > 0 {
            return self.unknown(Why::Outside(
                "a condition that hardly any value meets".into(),
            ));
        }
        Outcome::Tested { inputs: tried }
    }

    /// Whether arguments meet the conditions of their types.
    fn fits(&self, runner: &mut Runner<'p>, args: &[Value]) -> bool {
        let params = self.params();
        let mut all = params.iter().zip(args);
        all.all(|(ty, arg)| fits(self.program, runner, *ty, arg) == Some(true))
    }

    /// Leaves out items and characters as long as the difference stays.
    fn simpler_values(
        &self,
        runner: &mut Runner<'p>,
        mut args: Vec<Value>,
        mut difference: Difference,
    ) -> Difference {
        let mut tries = 0;
        'again: loop {
            for at in 0..args.len() {
                for simpler in simpler(&mut runner.tracer.g, &args[at]) {
                    tries += 1;
                    if tries > SIMPLER {
                        return difference;
                    }
                    let mut other = args.clone();
                    other[at] = simpler;
                    if self.fits(runner, &other)
                        && let Ok(Some(found)) = runner.run(&other)
                    {
                        (args, difference) = (other, found);
                        continue 'again;
                    }
                }
            }
            return difference;
        }
    }

    fn reasons(&self, gaps: &[Gap]) -> Vec<Reason> {
        let mut reasons: Vec<Reason> = Vec::new();
        for gap in gaps {
            let reason = Reason {
                span: gap.span,
                why: Why::Outside(gap.what.clone()),
            };
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        if reasons.is_empty() {
            reasons.push(Reason {
                span: self.span(),
                why: Why::TooHard,
            });
        }
        reasons
    }
}

/// Whether something is a value of a type: numbers are in its range, and conditions are met.
fn fits(program: &Program, runner: &mut Runner<'_>, ty: TyId, value: &Value) -> Option<bool> {
    let mut all = |parts: &mut dyn Iterator<Item = (TyId, &Value)>| {
        for (ty, value) in parts {
            if !fits(program, runner, ty, value)? {
                return Some(false);
            }
        }
        Some(true)
    };
    match (program.types.get(ty), value) {
        (Ty::Refined(id), value) => {
            let refined = &program.refined[*id];
            Some(
                all(&mut std::iter::once((refined.base, value)))?
                    && runner.holds(refined.condition, value)?,
            )
        }
        (Ty::Struct(id, _), Value::Parts(parts)) => {
            let fields = program.structs[*id].fields.iter();
            all(&mut fields.map(|f| f.ty).zip(parts.iter()))
        }
        (Ty::Tuple(types), Value::Parts(parts)) => {
            all(&mut types.iter().copied().zip(parts.iter()))
        }
        (Ty::Optional(ty), Value::Option(_, inner)) => {
            all(&mut inner.iter().map(|inner| (*ty, &**inner)))
        }
        (Ty::List(ty), Value::List(items)) => all(&mut items.iter().map(|item| (*ty, item))),
        (Ty::Enum(id, _), Value::Case(_, parts)) => {
            let cases = program.enums[*id].cases.iter().zip(parts.iter());
            all(&mut cases.flat_map(|(case, parts)| {
                let types = case.payload.iter().map(|(_, ty)| *ty);
                types.zip(parts.iter().flatten())
            }))
        }
        (ty, Value::Num(id)) => runner.tracer.g.constant(*id).map(|v| is_of(ty, v)),
        _ => Some(true),
    }
}

/// Whether a number is one of a type.
fn is_of(ty: &Ty, value: Scalar) -> bool {
    match (ty, value) {
        (Ty::Bool, Scalar::Int(value)) => matches!(value, 0 | 1),
        (Ty::Int(int), Scalar::Int(value)) => {
            let (least, most) = int.range();
            (least..=most).contains(&value)
        }
        (Ty::Char, Scalar::Int(value)) => {
            u32::try_from(value).is_ok_and(|ch| char::from_u32(ch).is_some())
        }
        (Ty::Color, Scalar::Int(value)) => u32::try_from(value).is_ok(),
        (Ty::Dim(Dim::Bytes), Scalar::Int(value)) => i64::try_from(value).is_ok(),
        (Ty::Float32, Scalar::Real(value)) => is_single(value),
        (Ty::Float | Ty::Dim(_), Scalar::Real(_)) => true,
        _ => false,
    }
}

/// Works on the inputs of one shape.
struct Check<'s, 'p> {
    question: &'s Question<'p>,
    shape: &'s mut Shape<'p>,
    runner: Runner<'p>,
    versus: Versus,
}

impl Check<'_, '_> {
    fn g(&mut self) -> &mut Graph {
        &mut self.shape.tracer.g
    }

    /// The parts that differ, as one condition.
    fn any(&mut self) -> Id {
        let parts: Vec<Id> = self.versus.parts.iter().map(|part| part.holds).collect();
        let g = self.g();
        let no = g.truth(false);
        parts.into_iter().fold(no, |any, part| g.or(any, part))
    }

    /// Tries a few inputs. Mistakes mostly show here.
    fn first_inputs(&mut self) -> Option<Difference> {
        let mut random = Random::new(FIRST as u64);
        let columns = sample::inputs(&self.shape.leaves, FIRST, &mut random);
        let input = self.found_in_rows(&columns).0?;
        self.difference(input)
    }

    /// Looks for a difference in some inputs, each a row of the columns, and counts the ones that are allowed.
    fn found_in_rows(&mut self, columns: &[Vec<Scalar>]) -> (Option<Vec<Scalar>>, u64) {
        let any = self.any();
        let allowed = self.shape.allowed;
        if columns.is_empty() {
            let holds = self.g().is_true(any);
            return (holds.then(Vec::new), 1);
        }
        let digits: Vec<Digit> = columns
            .iter()
            .enumerate()
            .map(|(i, column)| Digit {
                input: i as u32,
                values: Values::List(Arc::from(&column[..])),
            })
            .collect();
        let found = columns::find_in_rows(self.g(), &digits, allowed, any);
        (found.first, found.allowed)
    }

    /// Runs both versions for an input, and then for simpler ones as long as they differ.
    fn difference(&mut self, input: Vec<Scalar>) -> Option<Difference> {
        let mut known = self.runner.input(self.shape, &input).ok()??;
        let mut input = input;
        let mut tries = 0;
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            for at in 0..input.len() {
                'leaf: loop {
                    for value in simpler_in(&self.shape.leaves[at], input[at]) {
                        tries += 1;
                        if tries > SIMPLER {
                            return Some(known);
                        }
                        let mut other = input.clone();
                        other[at] = value;
                        if !self.is_allowed(&other) {
                            continue;
                        }
                        if let Ok(Some(found)) = self.runner.input(self.shape, &other) {
                            (input, known, goes_on) = (other, found, true);
                            continue 'leaf;
                        }
                    }
                    break;
                }
            }
        }
        Some(known)
    }

    fn is_allowed(&self, input: &[Scalar]) -> bool {
        let g = &self.shape.tracer.g;
        g.evaluate(&[self.shape.allowed], input)[0].int() != 0
    }

    /// Fills in values for numbers that don't matter.
    fn filled(&self, input: Vec<Option<Scalar>>) -> Vec<Scalar> {
        let leaves = self.shape.leaves.iter();
        leaves
            .zip(input)
            .map(|(leaf, value)| value.unwrap_or_else(|| simplest(leaf)))
            .collect()
    }

    /// Whether the versions differ for some input that isn't open.
    fn parts(&mut self, is_solver: bool) -> Part {
        if !is_solver && !self.can_try_all() {
            return Part::TooMany;
        }
        let same = |how| Part::Same { inputs: None, how };
        let allowed = self.shape.allowed;
        let any = self.any();
        if self.g().is_false(any) {
            return same(How::Form);
        }
        let (form, roots) = normalize(&self.shape.tracer.g, &[allowed, any]);
        if form.is_false(roots[0]) || form.is_false(roots[1]) {
            return same(How::Form);
        }
        // What the program asks for in the end is known not to depend on how the answer is found, so the faster way is taken.
        if let Some(answer) = self.tried(FEW) {
            return answer;
        }
        let why = match self.searched(form, roots) {
            Ok(answer) => return answer,
            Err(why) => why,
        };
        let most = if is_solver {
            ALL.min(TRIED / self.g().len().max(1) as u128)
        } else {
            u128::MAX
        };
        self.tried(most).unwrap_or_else(|| {
            Part::Unknown(vec![Reason {
                span: self.question.span(),
                why,
            }])
        })
    }

    /// Whether `verify exhaustive` accepts so many inputs. Parts of the results that depend on other parts of the input count on their own.
    fn can_try_all(&mut self) -> bool {
        if self.shape.count().is_some_and(|count| count <= ALL) {
            return true;
        }
        let (allowed, open) = (self.shape.allowed, self.versus.open);
        let mut parts = self.versus.parts.clone();
        parts.push(Condition {
            holds: open,
            of: Vec::new(),
        });
        let shape = &*self.shape;
        let plan = cover::plan(&shape.tracer.g, &shape.leaves, allowed, &parts);
        if plan.total <= ALL {
            return true;
        }
        // A condition on several numbers may leave few enough.
        if self.g().is_true(allowed) || plan.total > FILTERED {
            return false;
        }
        let nothing = [Condition {
            holds: self.g().truth(false),
            of: Vec::new(),
        }];
        let shape = &mut *self.shape;
        let g = &mut shape.tracer.g;
        let plan = cover::plan(g, &shape.leaves, allowed, &nothing);
        let covered = cover::cover(g, &shape.leaves, allowed, &plan);
        matches!(covered, Covered::Never { allowed: Some(count) } if count <= ALL)
    }

    /// Tries all inputs, unless there are more than `most`.
    fn tried(&mut self, most: u128) -> Option<Part> {
        let parts: Vec<Condition> = (self.versus.parts.iter())
            .filter(|part| !self.shape.tracer.g.is_false(part.holds))
            .map(|part| Condition {
                holds: part.holds,
                of: Vec::new(),
            })
            .collect();
        let allowed = self.shape.allowed;
        let shape = &mut *self.shape;
        let g = &mut shape.tracer.g;
        let plan = cover::plan(g, &shape.leaves, allowed, &parts);
        // The greatest total also stands for infinitely many.
        if plan.total > most || plan.total == u128::MAX {
            return None;
        }
        Some(match cover::cover(g, &shape.leaves, allowed, &plan) {
            Covered::Never { allowed } => Part::Same {
                inputs: allowed,
                how: How::Tried { runs: plan.total },
            },
            Covered::Holds(input) => {
                let input = self.filled(input);
                self.confirmed(input)
            }
        })
    }

    /// An input for which the graph says that there is a difference.
    fn confirmed(&mut self, input: Vec<Scalar>) -> Part {
        match self.difference(input) {
            Some(difference) => Part::Differs(difference.into()),
            // The graph and a run disagree, which can't be if both are right.
            None => Part::Unknown(vec![Reason {
                span: self.question.span(),
                why: Why::NotReplayed("running both versions gives the same".into()),
            }]),
        }
    }

    /// Asks circuits, which may not know.
    fn searched(&mut self, mut form: Graph, roots: Vec<Id>) -> Result<Part, Why> {
        let mut root = form.and(roots[0], roots[1]);
        for (at, leaf) in self.shape.leaves.iter().enumerate() {
            if let Some(Values::Spans(spans)) = &leaf.values
                && (2..=GAPS).contains(&spans.len())
            {
                let input = form.push(Op::Input(at as u32));
                let mut inside = form.truth(false);
                for (least, most, _) in spans.iter() {
                    let (least, most) = (form.int(*least), form.int(*most));
                    let (from, to) = (form.le(least, input), form.le(input, most));
                    let here = form.and(from, to);
                    inside = form.or(inside, here);
                }
                root = form.and(root, inside);
            }
        }
        let blasted = blast(&form, root).ok_or(Why::TooHard)?;
        // Something may stand for any number there where the program computes a certain one.
        let unsure = || match blasted.is_loose {
            true => floats::unknown(),
            false => Why::TooHard,
        };
        match sweep(blasted.circuit.clone(), blasted.root, Effort::default()) {
            Swept::Never => Ok(Part::Same {
                inputs: None,
                how: How::Circuits,
            }),
            Swept::Holds(bits) => {
                let input = self.input_of(&blasted, &bits).ok_or_else(unsure)?;
                match self.difference(input.clone()) {
                    Some(difference) => Ok(Part::Differs(difference.into())),
                    None if blasted.is_loose => Err(unsure()),
                    None => Ok(self.confirmed(input)),
                }
            }
            Swept::Open => Err(Why::TooHard),
        }
    }

    /// The numbers that bits of a circuit stand for. `None` if they aren't allowed.
    fn input_of(&self, blasted: &Blasted, bits: &[bool]) -> Option<Vec<Scalar>> {
        let mut input = vec![None; self.shape.leaves.len()];
        for (at, word) in &blasted.inputs {
            let mut number = 0u128;
            for (place, lit) in word.iter().enumerate() {
                let value = match blasted.circuit.gates[lit.gate()] {
                    super::circuit::Gate::Input(i) => bits[i as usize],
                    _ => false,
                };
                if value != lit.is_opposite() {
                    number |= 1 << place;
                }
            }
            let leaf = &self.shape.leaves[*at as usize];
            let is_real = matches!(leaf.values, None | Some(Values::Singles));
            let value = if is_real {
                Scalar::Real(f64::from_bits(number as u64))
            } else {
                let bits = Bits {
                    count: word.len() as u8,
                    is_signed: true,
                };
                Scalar::Int(bits.wrap(number as i128))
            };
            if leaf.values.as_ref().is_some_and(|v| !v.contains(value)) {
                return None;
            }
            input[*at as usize] = Some(value);
        }
        let input = self.filled(input);
        self.is_allowed(&input).then_some(input)
    }

    /// Looks at the inputs for which the graph doesn't say what happens.
    fn open(&mut self, is_solver: bool) -> Part {
        let (open, allowed) = (self.versus.open, self.shape.allowed);
        let open = self.g().and(allowed, open);
        let same = Part::Same {
            inputs: None,
            how: How::Form,
        };
        if self.g().is_false(open) {
            return same;
        }
        let gaps = self.question.reasons(&self.versus.gaps);
        let shape = &*self.shape;
        let all = cover::all_inputs(&shape.tracer.g, &shape.leaves, open, ALL, ALONE);
        let Some(all) = all else {
            // Maybe there are none after all.
            let (form, roots) = normalize(&self.shape.tracer.g, &[open]);
            if form.is_false(roots[0]) {
                return same;
            }
            let swept = blast(&form, roots[0])
                .map(|blasted| sweep(blasted.circuit, blasted.root, Effort::default()));
            let is_infinite = self.shape.count().is_none_or(|count| count > ALL);
            return match swept {
                Some(Swept::Never) => same,
                _ if !is_solver && is_infinite => Part::TooMany,
                _ => Part::Unknown(gaps),
            };
        };
        for input in all {
            match self.runner.input(self.shape, &input) {
                Ok(None) => {}
                Ok(Some(_)) => return self.confirmed(input),
                Err(gaps) => return Part::Unknown(self.question.reasons(&gaps)),
            }
            if self.runner.steps > STEPS {
                return Part::Unknown(gaps);
            }
        }
        same
    }

    /// Tries some inputs, and gives how many that were.
    fn sampled(&mut self, wanted: u64, random: &mut Random) -> Result<u64, Part> {
        let (mut tried, mut made) = (0, 0);
        let open = self.versus.open;
        // Conditions may rule out most of them.
        while tried < wanted && made < wanted.saturating_mul(16) {
            let most = (wanted - tried).min(1 << 20) as usize;
            let columns = sample::inputs(&self.shape.leaves, most, random);
            let rows = columns.first().map_or(1, Vec::len);
            let (found, count) = self.found_in_rows(&columns);
            if let Some(input) = found {
                return Err(self.confirmed(input));
            }
            tried += count;
            made += rows as u64;
            if !self.g().is_false(open) {
                for row in 0..rows {
                    let input: Vec<Scalar> = columns.iter().map(|column| column[row]).collect();
                    let is_open = self.shape.tracer.g.evaluate(&[open], &input)[0].int() != 0;
                    if !is_open || !self.is_allowed(&input) {
                        continue;
                    }
                    match self.runner.input(self.shape, &input) {
                        Ok(None) => {}
                        Ok(Some(_)) => return Err(self.confirmed(input)),
                        Err(gaps) => return Err(Part::Unknown(self.question.reasons(&gaps))),
                    }
                    if self.runner.steps > STEPS {
                        return Err(Part::Unknown(self.question.reasons(&self.versus.gaps)));
                    }
                }
            }
            // These were all of them.
            if rows < most || columns.is_empty() {
                break;
            }
        }
        Ok(tried)
    }
}
