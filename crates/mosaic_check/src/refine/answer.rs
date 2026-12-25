//! The question and its answer.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt;

use mosaic_solver::{Best, Model, Outcome, Rational, Term as Sum};

use super::constant::Number;
use super::encode::Encoder;
use super::example;
use super::facts::Facts;
use super::interval::Bounds;
use super::question::Question;
use super::term::{Compare, Kind, Node, Refinement, Term, Terms};

/// Steps of the solver for a question. Ordinary ones take a few hundred.
const STEPS: u64 = 300_000;
/// Steps for each thing that only makes a message better.
const MESSAGE_STEPS: u64 = 50_000;

/// The numbers between two ends. Displayed as `0 to 100`, `at least 0`, `more than 0 and at most 1`, `any number`, ….
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Range {
    /// The least one. `None`: there is no limit but that of the type.
    pub low: Option<Number>,
    /// The greatest one.
    pub high: Option<Number>,
    /// `low` itself isn't included.
    pub above_low: bool,
    /// `high` itself isn't included.
    pub below_high: bool,
}

impl Range {
    /// Where these numbers leave others: `below 0`, `up to 101`. `None` if they don't, as far as the ends tell.
    pub fn outside(&self, allowed: &Range, unit: &str) -> Option<String> {
        let low = allowed.low.and_then(|end| match self.low {
            None if allowed.above_low => Some(format!("{end}{unit} or less")),
            None => Some(format!("below {end}{unit}")),
            Some(least) => match least.compare(&end)? {
                Ordering::Less => Some(format!("down to {least}{unit}")),
                Ordering::Equal if allowed.above_low && !self.above_low => {
                    Some(format!("{end}{unit}"))
                }
                _ => None,
            },
        });
        let high = allowed.high.and_then(|end| match self.high {
            None if allowed.below_high => Some(format!("{end}{unit} or more")),
            None => Some(format!("above {end}{unit}")),
            Some(most) => match most.compare(&end)? {
                Ordering::Greater => Some(format!("up to {most}{unit}")),
                Ordering::Equal if allowed.below_high && !self.below_high => {
                    Some(format!("{end}{unit}"))
                }
                _ => None,
            },
        });
        match (low, high) {
            (Some(_), Some(_)) if self.low.is_some() && self.high.is_some() => {
                Some(format!("{self}{unit}"))
            }
            (Some(low), Some(high)) => Some(format!("{low} or {high}")),
            (low, high) => low.or(high),
        }
    }
}

/// How far a value is from fitting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Some values that are possible as far as is known fit, and some don't.
    Sometimes,
    /// No possible value fits.
    Never,
    /// Neither was found out within the fixed effort.
    Undecided,
}

/// Something that makes the value fit, to be offered as a fix.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Repair {
    /// `clamp(value, low, high)`
    Clamp(Number, Number),
    /// `max(value, low)`
    AtLeast(Number),
    /// `min(value, high)`
    AtMost(Number),
    /// `T.from(value)`, which gives an optional.
    From,
}

/// Why a value doesn't fit a refinement type.
#[derive(Clone, PartialEq, Debug)]
pub struct Misfit {
    /// Whether it could fit.
    pub verdict: Verdict,
    /// The numbers that the value can be, as far as is known. `None` if it isn't a number.
    pub known: Option<Range>,
    /// The numbers that the type has, if these are all between two ends.
    pub allowed: Option<Range>,
    /// A value that is possible and doesn't fit.
    pub value: Option<Number>,
    /// What the unknown parts of the expression are in that case: names, fields, calls. [`Terms::show`] writes them.
    pub example: Vec<(Term, Number)>,
    /// Ways to make it fit, best first. Each one is certain to be accepted. Empty for a constant.
    pub repairs: Vec<Repair>,
}

/// Whether `value`, which was just evaluated, fits the refinement type `into`.
pub fn fits(
    terms: &mut Terms,
    facts: &Facts,
    value: Term,
    into: Refinement,
) -> Result<(), Box<Misfit>> {
    let goal = terms.condition(into, value);
    match decide(terms, facts, Some(value), goal) {
        Decision::Follows => Ok(()),
        Decision::Open(question, undecided) => Err(Box::new(explain(
            terms, facts, value, into, &question, undecided,
        ))),
    }
}

/// Whether `condition` is true, and doesn't stop, whenever a place with these facts is reached.
pub fn follows(terms: &mut Terms, facts: &Facts, condition: Term) -> bool {
    matches!(decide(terms, facts, None, condition), Decision::Follows)
}

enum Decision {
    Follows,
    /// With the question, and `true` if the answer wasn't found.
    Open(Question, bool),
}

fn decide(terms: &mut Terms, facts: &Facts, value: Option<Term>, goal: Term) -> Decision {
    if *terms.node(goal) == Node::Bool(true) {
        return Decision::Follows;
    }
    // Most questions are answered by the few facts about the same names.
    let about: Vec<Term> = value.into_iter().chain([goal]).collect();
    let near = facts.about(terms, &about);
    let question = Question::new(terms, &near, value, goal);
    let bounds = Bounds::new(terms, &question.facts);
    if bounds.is_impossible() || bounds.proves(question.goal, question.value) {
        return Decision::Follows;
    }
    let groups = Groups::new(terms, &question);
    let mut undecided = false;
    let mut encoder = groups.encoder(terms, &question, groups.own, STEPS);
    match encoder.solver.prove(&encoder.holds(question.goal)) {
        Outcome::Unsat(_) => return Decision::Follows,
        Outcome::Sat(_) => {}
        Outcome::Unknown(_) => undecided = true,
    }
    drop(encoder);
    // Facts that have nothing to do with the goal can still contradict each other. Then the place is never reached.
    let all = facts.all();
    let all = Question::new(terms, &all, value, goal);
    if Bounds::new(terms, &all.facts).is_impossible() {
        return Decision::Follows;
    }
    let groups = Groups::new(terms, &all);
    for group in groups.others() {
        match groups.encoder(terms, &all, group, STEPS).solver.check() {
            Outcome::Unsat(_) => return Decision::Follows,
            Outcome::Sat(_) => {}
            Outcome::Unknown(_) => undecided = true,
        }
    }
    Decision::Open(question, undecided)
}

/// Facts that share no unknown value have nothing to do with each other, so each group is a question of its own.
struct Groups {
    /// The group of each fact, and after those of each evaluated expression.
    of: Vec<usize>,
    /// The group of the goal.
    own: usize,
}

impl Groups {
    fn new(terms: &Terms, question: &Question) -> Self {
        let goal = [question.goal].into_iter().chain(question.value);
        let facts = question
            .facts
            .iter()
            .chain(&question.evaluated)
            .map(|fact| vec![*fact]);
        let roots: Vec<Vec<Term>> = facts.chain([goal.collect()]).collect();

        let mut parents: Vec<usize> = (0..roots.len()).collect();
        fn find(parents: &mut [usize], mut at: usize) -> usize {
            while parents[at] != at {
                parents[at] = parents[parents[at]];
                at = parents[at];
            }
            at
        }
        let mut first: HashMap<Term, usize> = HashMap::new();
        for (at, roots) in roots.iter().enumerate() {
            for unknown in unknowns(terms, roots) {
                let other = *first.entry(unknown).or_insert(at);
                let (a, b) = (find(&mut parents, at), find(&mut parents, other));
                parents[a.max(b)] = a.min(b);
            }
        }
        let of: Vec<usize> = (0..roots.len()).map(|at| find(&mut parents, at)).collect();
        let own = of[roots.len() - 1];
        Self { of, own }
    }

    fn others(&self) -> Vec<usize> {
        let mut others: Vec<usize> = self
            .of
            .iter()
            .copied()
            .filter(|of| *of != self.own)
            .collect();
        others.sort_unstable();
        others.dedup();
        others
    }

    /// A solver that knows the facts of a group, and has read the goal if it is that of the goal.
    fn encoder<'a>(
        &self,
        terms: &'a Terms,
        question: &Question,
        group: usize,
        steps: u64,
    ) -> Encoder<'a> {
        let (facts, evaluated) = self.of.split_at(question.facts.len());
        let chosen = |list: &[Term], of: &[usize]| -> Vec<Term> {
            let list = list.iter().zip(of).filter(|(_, of)| **of == group);
            list.map(|(term, _)| *term).collect()
        };
        let facts = chosen(&question.facts, facts);
        let evaluated = chosen(&question.evaluated, evaluated);
        let mut roots = [&*facts, &*evaluated].concat();
        if group == self.own {
            roots.push(question.goal);
            roots.extend(question.value);
        }
        let mut encoder = Encoder::new(terms, roots, steps);
        for fact in facts {
            encoder.assume(fact);
        }
        for term in evaluated {
            encoder.assume_evaluated(term);
        }
        if group == self.own
            && let Some(value) = question.value
        {
            encoder.assume_evaluated(value);
        }
        encoder
    }
}

/// Whether a term is a name, a call or a count, and not the result of an operation on others.
pub(super) fn is_leaf(terms: &Terms, term: Term) -> bool {
    matches!(
        terms.node(term),
        Node::Name(_) | Node::Unknown(..) | Node::Count(_)
    )
}

/// The values in some terms that arithmetic can't look into.
fn unknowns(terms: &Terms, roots: &[Term]) -> Vec<Term> {
    let mut seen = HashSet::new();
    let mut open = roots.to_vec();
    let mut found = Vec::new();
    while let Some(term) = open.pop() {
        if !seen.insert(term) {
            continue;
        }
        match terms.node(term) {
            _ if is_leaf(terms, term) => found.push(term),
            Node::Arith(..) | Node::Neg(_) | Node::Abs(_) | Node::Compare(..)
                if !terms.is_linear(term) =>
            {
                found.push(term);
                // That its operands didn't stop is still known.
                open.extend(terms.operands(term));
            }
            _ => open.extend(terms.operands(term)),
        }
    }
    found
}

/// Finds out more about a value that doesn't fit, for the message.
fn explain(
    terms: &mut Terms,
    facts: &Facts,
    value: Term,
    into: Refinement,
    question: &Question,
    undecided: bool,
) -> Misfit {
    let allowed = allowed(terms, into);
    let mut misfit = Misfit {
        verdict: if undecided {
            Verdict::Undecided
        } else {
            Verdict::Sometimes
        },
        known: None,
        allowed,
        value: None,
        example: Vec::new(),
        repairs: Vec::new(),
    };
    let asked = question.value.unwrap_or(value);
    let mut known = Vec::new();
    {
        let kind = terms.kind(asked);
        let groups = Groups::new(terms, question);
        let mut encoder = groups.encoder(terms, question, groups.own, MESSAGE_STEPS);
        let goal = encoder.holds(question.goal);
        if !undecided && encoder.solver.prove(&!&goal).is_unsat() {
            misfit.verdict = Verdict::Never;
        }
        if let Some(number) = encoder.number(asked).cloned() {
            misfit.known = Some(known_range(&mut encoder, &number, kind));
            encoder.solver.assert(!goal);
            if let Some(model) = telling_model(&mut encoder, &number, allowed, kind) {
                misfit.value = Some(encoder.to_number(&model.eval(&number), kind));
                let inside: HashSet<Term> = unknowns(terms, &[asked]).into_iter().collect();
                for (term, var) in encoder.unknown_numbers() {
                    if *term != asked && inside.contains(term) {
                        let number = encoder.to_number(model.number(*var), terms.kind(*term));
                        misfit.example.push((*term, number));
                    }
                }
                // The solver looks into sums of whole numbers, but not into every operation.
                let has_unknown_result = |term: &Term| !is_leaf(terms, *term);
                if inside.iter().any(has_unknown_result) {
                    encoder.solver.push();
                    let parts: Vec<(Term, Sum)> = encoder
                        .unknown_numbers()
                        .iter()
                        .filter(|(term, _)| inside.contains(term) && is_leaf(terms, *term))
                        .map(|(term, var)| (*term, (*var).into()))
                        .collect();
                    for (term, number) in parts {
                        known.push((term, known_range(&mut encoder, &number, terms.kind(term))));
                    }
                    encoder.solver.pop();
                }
            }
        }
    }
    if !known.is_empty() {
        example::confirm(terms, question, asked, &known, &mut misfit);
    }
    if question
        .value
        .is_some_and(|value| terms.number(value).is_none())
    {
        misfit.repairs = repairs(terms, facts, value, into, allowed);
    }
    misfit
}

/// A model in which the value is close to what is allowed, and simple.
fn telling_model(
    encoder: &mut Encoder<'_>,
    value: &Sum,
    allowed: Option<Range>,
    kind: Kind,
) -> Option<Model> {
    let ends = allowed.unwrap_or_default();
    let next = |end: Option<Number>, included: bool, step: i32| {
        end.map(|end| (end, if included { step } else { 0 }))
    };
    let wishes = [
        next(ends.high, !ends.below_high, 1),
        next(ends.low, !ends.above_low, -1),
    ];
    for (end, step) in wishes.into_iter().flatten() {
        let place = encoder.place(end) + Rational::from(step);
        encoder.solver.push();
        encoder.solver.assert(value.eq(place));
        let outcome = encoder.solver.check();
        encoder.solver.pop();
        if let Outcome::Sat(model) = outcome {
            return Some(model);
        }
    }
    // Otherwise the one that is closest to 0.
    let distance = encoder.solver.abs(value);
    let distance = if kind.is_float() {
        Vec::new()
    } else {
        vec![distance]
    };
    match encoder.solver.minimize(&distance) {
        Outcome::Sat(minimum) => Some(minimum.model),
        _ => None,
    }
}

/// Between which numbers the value is.
fn known_range(encoder: &mut Encoder<'_>, value: &Sum, kind: Kind) -> Range {
    let mut range = Range::default();
    encoder.solver.push();
    if kind.is_float() {
        let number = encoder.is_not_nan(value);
        encoder.solver.assert(number);
    }
    for (up, goal) in [(false, value.clone()), (true, -value)] {
        let Outcome::Sat(minimum) = encoder.solver.minimize(&[goal]) else {
            break;
        };
        let (place, open) = match &minimum.best[0] {
            Best::Reached(place) => (place.clone(), false),
            Best::Approached(place) => (place.clone(), true),
            Best::Unbounded | Best::AtMost(_) => continue,
        };
        let number = encoder.to_number(&if up { -place } else { place }, kind);
        let is_limit = match number {
            Number::Float(number) => number.is_infinite(),
            Number::Whole(number) => match kind.whole_range() {
                Some((low, high)) => number == if up { high } else { low },
                None => number == if up { i64::MAX.into() } else { i64::MIN.into() },
            },
        };
        if is_limit {
            continue;
        }
        if up {
            (range.high, range.below_high) = (Some(number), open);
        } else {
            (range.low, range.above_low) = (Some(number), open);
        }
    }
    encoder.solver.pop();
    range
}

/// The ends of a refinement type whose condition only compares `self` with constants.
fn allowed(terms: &mut Terms, of: Refinement) -> Option<Range> {
    let kind = terms.refinement_kind(of);
    if !kind.is_number() {
        return None;
    }
    let subject = terms.subject(kind);
    let condition = terms.condition(of, subject);
    let mut range = Range::default();
    let mut open = vec![condition];
    while let Some(part) = open.pop() {
        match *terms.node(part) {
            Node::Bool(true) => {}
            Node::And([a, b]) => open.extend([a, b]),
            Node::Compare(how, [a, b]) => {
                let (how, limit) = if a == subject {
                    (how, terms.number(b)?)
                } else if b == subject {
                    (how.flipped(), terms.number(a)?)
                } else {
                    return None;
                };
                range.narrow(how, limit)?;
            }
            _ => return None,
        }
    }
    (range != Range::default()).then_some(range)
}

impl Range {
    /// Leaves only what compares with `limit` like this. `None` if that isn't a range.
    fn narrow(&mut self, how: Compare, limit: Number) -> Option<()> {
        // Whole numbers have a next one, so ends can always be included.
        let next = |step: i128| match limit {
            Number::Whole(value) => (Number::Whole(value + step), false),
            Number::Float(_) => (limit, step != 0),
        };
        let (low, high) = match how {
            Compare::Eq => (Some(next(0)), Some(next(0))),
            Compare::Lt => (None, Some(next(-1))),
            Compare::Le => (None, Some(next(0))),
            Compare::Gt => (Some(next(1)), None),
            Compare::Ge => (Some(next(0)), None),
            Compare::Ne => return None,
        };
        if let Some((end, open)) = low
            && self.low.is_none_or(|known| match end.compare(&known) {
                Some(order) => order.is_gt() || order.is_eq() && open,
                None => false,
            })
        {
            (self.low, self.above_low) = (Some(end), open);
        }
        if let Some((end, open)) = high
            && self.high.is_none_or(|known| match end.compare(&known) {
                Some(order) => order.is_lt() || order.is_eq() && open,
                None => false,
            })
        {
            (self.high, self.below_high) = (Some(end), open);
        }
        Some(())
    }
}

/// What makes the value fit, tried out.
fn repairs(
    terms: &mut Terms,
    facts: &Facts,
    value: Term,
    into: Refinement,
    allowed: Option<Range>,
) -> Vec<Repair> {
    let mut repairs = Vec::new();
    if let Some(range) = allowed {
        let low = range.low.filter(|_| !range.above_low);
        let high = range.high.filter(|_| !range.below_high);
        let simple = match (range.low, low, range.high, high) {
            (Some(_), Some(low), Some(_), Some(high)) => Some(Repair::Clamp(low, high)),
            (Some(_), Some(low), None, _) => Some(Repair::AtLeast(low)),
            (None, _, Some(_), Some(high)) => Some(Repair::AtMost(high)),
            _ => None,
        };
        if let Some(repair) = simple {
            let kind = terms.kind(value);
            let mut end = |number| match number {
                Number::Whole(value) => terms.whole(value, kind),
                Number::Float(value) => terms.float(value),
            };
            let (low, high) = match repair {
                Repair::Clamp(low, high) => (Some(end(low)), Some(end(high))),
                Repair::AtLeast(low) => (Some(end(low)), None),
                Repair::AtMost(high) => (None, Some(end(high))),
                Repair::From => (None, None),
            };
            let mut fixed = value;
            if let Some(high) = high {
                fixed = terms.min(fixed, high);
            }
            if let Some(low) = low {
                fixed = terms.max(low, fixed);
            }
            let goal = terms.condition(into, fixed);
            if matches!(decide(terms, facts, Some(fixed), goal), Decision::Follows) {
                repairs.push(repair);
            }
        }
    }
    repairs.push(Repair::From);
    repairs
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole(value) => value.fmt(f),
            Self::Float(value) if value.is_infinite() => f.write_str(if *value > 0.0 {
                "Infinity"
            } else {
                "-Infinity"
            }),
            Self::Float(value) => value.fmt(f),
        }
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let low = |low| {
            let words = if self.above_low {
                "more than"
            } else {
                "at least"
            };
            format!("{words} {low}")
        };
        let high = |high| {
            let words = if self.below_high {
                "less than"
            } else {
                "at most"
            };
            format!("{words} {high}")
        };
        match (self.low, self.high) {
            (Some(a), Some(b)) if a == b => a.fmt(f),
            (Some(a), Some(b)) if !self.above_low && !self.below_high => write!(f, "{a} to {b}"),
            (Some(a), Some(b)) => write!(f, "{} and {}", low(a), high(b)),
            (Some(a), None) => f.write_str(&low(a)),
            (None, Some(b)) => f.write_str(&high(b)),
            (None, None) => f.write_str("any number"),
        }
    }
}
