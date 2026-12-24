//! From facts and a goal to conditions about unknown values: names are replaced by what they stand for, and the
//! conditions of refinement types are written out.

use std::collections::{HashMap, HashSet};

use mosaic_solver::Outcome;

use super::encode::Encoder;
use super::facts::Known;
use super::term::{Node, Refinement, Term, Terms};

/// Refinement types whose conditions mention values of refinement types again, and so on, are followed this far. Only a
/// condition with a function that gives a value of the same type goes on forever.
const NESTING: usize = 8;
/// Steps of the solver to find out whether a type has values.
const STEPS: u64 = 100_000;

/// A question in which every name and unknown value stands for itself.
pub(super) struct Question {
    /// The value that is asked about, if there is one. It was evaluated without stopping.
    pub value: Option<Term>,
    /// What should follow.
    pub goal: Term,
    /// Conditions that were evaluated and are true.
    pub facts: Vec<Term>,
    /// Other expressions that were evaluated without stopping.
    pub evaluated: Vec<Term>,
}

impl Question {
    /// Puts together what `facts` say about `goal`.
    pub fn new(terms: &mut Terms, facts: &[Known], value: Option<Term>, goal: Term) -> Self {
        let mut conditions = Vec::new();
        let mut same = Vec::new();
        for known in facts {
            match *known {
                Known::True(condition) => conditions.push(condition),
                Known::Same(place, value) => same.push((place, value)),
            }
        }

        let mut roots: Vec<Term> = conditions.clone();
        roots.extend(same.iter().flat_map(|(place, value)| [*place, *value]));
        roots.extend(value);
        roots.push(goal);
        conditions.extend(conditions_of_types(terms, roots));

        // Paths such as `x.rows[i]` are compared after `i` has been replaced.
        let is_name = |terms: &Terms, term| matches!(terms.node(term), Node::Name(_));
        let mut standing: HashMap<Term, Term> = HashMap::new();
        for (place, value) in &same {
            if is_name(terms, *place) {
                let value = terms.convert(*value, terms.kind(*place));
                standing.insert(*place, value);
            }
        }
        let paths: Vec<_> = same
            .iter()
            .filter(|(place, _)| !is_name(terms, *place))
            .copied()
            .collect();
        if !paths.is_empty() {
            let places: Vec<Term> = paths.iter().map(|(place, _)| *place).collect();
            let places = terms.replace(&places, &standing);
            for (place, (_, value)) in places.into_iter().zip(paths) {
                let value = terms.convert(value, terms.kind(place));
                standing.insert(place, value);
            }
        }

        let mut all = conditions;
        let facts = all.len();
        all.extend(same.iter().map(|(_, value)| *value));
        let evaluated = all.len();
        all.push(goal);
        all.extend(value);
        let mut all = terms.replace(&all, &standing);
        let value = if value.is_some() { all.pop() } else { None };
        let goal = all.pop().unwrap_or(goal);
        debug_assert_eq!(all.len(), evaluated);
        let evaluated = all.split_off(facts);
        Self {
            value,
            goal,
            facts: all,
            evaluated,
        }
    }
}

/// The conditions of all values of refinement types that occur in some terms.
fn conditions_of_types(terms: &mut Terms, roots: Vec<Term>) -> Vec<Term> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut roots = roots;
    for _ in 0..NESTING {
        let refined: Vec<_> = terms
            .within(roots.drain(..))
            .into_iter()
            .filter_map(|term| Some((term, terms.refinement_of(term)?)))
            .filter(|(term, _)| seen.insert(*term))
            .collect();
        if refined.is_empty() {
            break;
        }
        for (term, refinement) in refined {
            // An expression of a type without values never has one, but it can stand where it isn't evaluated, such as
            // behind an `&&`. Its condition would say that the whole place is never reached.
            if is_possible(terms, refinement) {
                let condition = terms.condition(refinement, term);
                found.push(condition);
                roots.push(condition);
            }
        }
    }
    found
}

/// Whether it is certain that a refinement type has values.
fn is_possible(terms: &mut Terms, refinement: Refinement) -> bool {
    let index = refinement.0 as usize;
    if let Some(known) = terms.refinements[index].possible {
        return known;
    }
    // While this one is examined, its condition is taken as it is wherever it occurs again.
    terms.refinements[index].possible = Some(true);
    let subject = terms.subject(terms.refinement_kind(refinement));
    let condition = terms.condition(refinement, subject);
    let mut conditions = conditions_of_types(terms, vec![condition]);
    conditions.push(condition);
    let mut encoder = Encoder::new(terms, conditions.iter().copied(), STEPS);
    for condition in conditions {
        encoder.assume(condition);
    }
    let possible = matches!(encoder.solver.check(), Outcome::Sat(_));
    terms.refinements[index].possible = Some(possible);
    possible
}
