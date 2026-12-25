//! Numbers for which a value doesn't fit, checked by computing them.

use std::collections::HashMap;

use super::answer::{Misfit, Range, is_leaf};
use super::constant::Number;
use super::question::Question;
use super::term::{Node, Term, Terms};

/// How many combinations of numbers are tried.
const TRIES: usize = 200;

/// The solver takes the result of a multiplication, and of all arithmetic on floats, for a number that can be anything. So
/// what it says about their operands needn't lead to this result. This looks for numbers that do, first among those of
/// the solver and then at the ends of what is known. Without any, there is no example.
pub(super) fn confirm(
    terms: &mut Terms,
    question: &Question,
    asked: Term,
    known: &[(Term, Range)],
    misfit: &mut Misfit,
) {
    let found = misfit.example.iter().map(|(term, number)| (*term, *number));
    let parts: Vec<(Term, Number)> = found
        .filter(|(term, _)| is_leaf(terms, *term))
        .collect();
    let choices: Vec<Vec<Number>> = parts
        .iter()
        .map(|(term, number)| {
            let range = known.iter().find(|(known, _)| known == term);
            numbers(*number, range.map(|(_, range)| *range).unwrap_or_default())
        })
        .collect();
    let all: usize = choices.iter().map(Vec::len).product();
    for at in 0..all.min(TRIES) {
        let mut rest = at;
        let mut chosen = Vec::with_capacity(parts.len());
        for ((term, _), numbers) in parts.iter().zip(&choices) {
            chosen.push((*term, numbers[rest % numbers.len()]));
            rest /= numbers.len();
        }
        if let Some(value) = computed(terms, question, asked, &chosen, at == 0) {
            misfit.value = Some(value);
            misfit.example = chosen;
            return;
        }
    }
    misfit.value = None;
    misfit.example.clear();
}

/// What may be a good number for a part: that of the solver, the ends of what is known, and simple ones.
fn numbers(first: Number, range: Range) -> Vec<Number> {
    let simple = [0, 1, -1, 2, 10, 100, 1000].map(|n| match first {
        Number::Whole(_) => Number::Whole(n),
        Number::Float(_) => Number::Float(n as f64),
    });
    let mut all = vec![first];
    for number in range.high.into_iter().chain(range.low).chain(simple) {
        if !all.contains(&number) {
            all.push(number);
        }
    }
    all
}

/// The value with some numbers for its parts, if it is one that is possible and doesn't fit.
fn computed(
    terms: &mut Terms,
    question: &Question,
    asked: Term,
    chosen: &[(Term, Number)],
    is_of_solver: bool,
) -> Option<Number> {
    let mut with = HashMap::new();
    for (term, number) in chosen {
        let kind = terms.kind(*term);
        let number = match *number {
            Number::Whole(number) if kind.contains(number) => terms.whole(number, kind),
            Number::Whole(_) => return None,
            Number::Float(number) => terms.real(number, kind),
        };
        with.insert(*term, number);
    }
    let roots: Vec<Term> = [asked, question.goal]
        .into_iter()
        .chain(question.facts.iter().copied())
        .collect();
    let new = terms.replace(&roots, &with);
    let value = terms.number(new[0])?;
    let is_wrong = *terms.node(new[1]) == Node::Bool(false);
    let is_possible = new[2..].iter().zip(&roots[2..]).all(|(new, old)| {
        // What the solver says about the other parts of a fact goes with its own numbers.
        new == old
            || match terms.node(*new) {
                Node::Bool(holds) => *holds,
                _ => is_of_solver,
            }
    });
    (is_wrong && is_possible).then_some(value)
}
