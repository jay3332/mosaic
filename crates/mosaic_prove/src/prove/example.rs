//! Turns what the solver found into something that can be run, and makes it as simple as possible.

use std::collections::HashSet;

use mosaic_ir::{Code, CompId, Ty};
use mosaic_solver::{Model, Rational, Term};

use super::{Case, Prover, slack_to_refute};
use crate::answer::{Input, Refutation, Shown};
use crate::boxes::{Metric, NodeId};
use crate::exec::{Leaf, Leaves, Machine, optional_name};
use crate::replay::{Example, Replay};
use crate::scene::Foreign;
use crate::value::{List, UnknownList, Value};

/// The most values that are tried to be left out.
const MOST_LEFT_OUT: usize = 64;

/// The most items that are made like others.
const MOST_REPEATED: i64 = 100;

/// What to do with numbers that aren't whole, since a person reads them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Round {
    /// To the nearest one.
    Near,
    /// To the next smaller one.
    Down,
    /// Nothing.
    Not,
}

impl Round {
    fn apply(self, value: Rational) -> Rational {
        // A small number would become another one.
        let part = if value.abs() >= Rational::from(8) {
            Rational::ONE
        } else {
            Rational::from(64)
        };
        match self {
            Self::Near => (value * &part + Rational::new(1, 2)).floor() / part,
            Self::Down => (value * &part).floor() / part,
            Self::Not => value,
        }
    }
}

impl<'p> Case<'p> {
    /// The inputs in a case that the solver found.
    pub(super) fn example(&self, model: &Model, round: Round) -> Example {
        let m = &self.machine;
        let number = |term: &Term| round.apply(model.eval(term));
        let mut example = Example {
            leaves: leaves_in(m, model, &number),
            window: [number(&m.g.window.0), number(&m.g.window.1)],
            given: [number(&m.g.given_width), number(&m.g.given_height)],
            ..Example::default()
        };
        let leaves = &mut example.leaves;
        for (instance, sideways, size) in &m.scene.sized {
            leaves.insert(instance.size_name(*sideways), Leaf::Number(number(size)));
        }
        for (index, seen) in m.scene.nodes.iter().enumerate() {
            let id = NodeId(index as u32);
            if seen.foreign != Foreign::Passed || !model.holds(&m.g.there(id)) {
                continue;
            }
            let path = path_in(m, model, &seen.path);
            for (name, metric) in [("width", Metric::Width), ("height", Metric::Height)] {
                if let Some(size) = m.g.known(id, metric) {
                    leaves.insert(format!("{path}.{name}"), Leaf::Number(number(&size)));
                }
            }
        }
        for (key, font, visible, widths) in m.texts.measured() {
            let text = m.texts.example_of(model, key);
            let id = (text, m.texts.font_in(model, font), visible.to_string());
            let natural = number(&widths.natural);
            let least = number(&widths.least).min(natural.clone());
            example.widths.entry(id).or_insert((natural, least));
        }
        example
    }
}

/// The values from outside in a case that the solver found.
pub(super) fn leaves_in(
    m: &Machine<'_>,
    model: &Model,
    number: &dyn Fn(&Term) -> Rational,
) -> Leaves {
    let mut leaves = Leaves::new();
    for later in &m.seen {
        if !model.holds(&later.exists) {
            continue;
        }
        let mut path = path_in(m, model, &later.path);
        let leaf = match later.value.get() {
            Some(Value::Bool(holds)) => Leaf::Truth(model.holds(holds)),
            Some(Value::Num(term)) => Leaf::Number(number(term)),
            Some(Value::Str(text)) => Leaf::Text(m.texts.example(model, text)),
            Some(Value::Cases(cases)) => {
                let Some(case) = cases.iter().find(|case| model.holds(&case.when)) else {
                    continue;
                };
                if matches!(m.base(later.ty), Ty::Optional(_)) {
                    path = optional_name(&path);
                }
                Leaf::Case(case.tag)
            }
            _ => continue,
        };
        leaves.insert(path, leaf);
    }
    for list in &m.lists {
        if model.holds(&list.exists) {
            let count = model.eval(&list.count).to_i64().unwrap_or(0);
            leaves.insert(path_in(m, model, &list.path), Leaf::Count(count));
        }
    }
    // Lists inside of others come later.
    for list in m.lists.iter().rev() {
        if model.holds(&list.exists) {
            repeat_items(m, model, list, &mut leaves);
        }
    }
    leaves
}

/// Items that the solver didn't say anything about are like those that it did.
fn repeat_items(m: &Machine<'_>, model: &Model, list: &UnknownList, leaves: &mut Leaves) {
    let count = model.eval(&list.count).to_i64().unwrap_or(0);
    let items = list.items.borrow();
    let known = items.iter().filter_map(|(at, _)| model.eval(at).to_i64());
    let known: HashSet<i64> = known.filter(|at| (0..count).contains(at)).collect();
    let Some(like) = known.iter().max() else {
        return;
    };
    let path = path_in(m, model, &list.path);
    let from = format!("{path}[{like}]");
    let parts = leaves.iter();
    let parts = parts.filter_map(|(name, leaf)| Some((name.strip_prefix(&from)?, leaf)));
    let parts: Vec<_> = parts
        .map(|(rest, leaf)| (rest.to_owned(), leaf.clone()))
        .collect();
    for index in (0..count.min(MOST_REPEATED)).filter(|index| !known.contains(index)) {
        for (rest, leaf) in &parts {
            leaves.insert(format!("{path}[{index}]{rest}"), leaf.clone());
        }
    }
}

/// A path with the positions that items have in a case: `people[#2].name` becomes `people[5].name`.
fn path_in(m: &Machine<'_>, model: &Model, path: &str) -> String {
    let mut parts = path.split("[#");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (index, rest) = part.split_once(']').unwrap_or((part, ""));
        let position = index.parse().ok();
        let position = position.and_then(|i: usize| m.positions.get(i));
        let at = position.map(|term| model.eval(term)).unwrap_or_default();
        out.push_str(&format!("[{at}]{rest}"));
    }
    out
}

impl<'p> Prover<'p> {
    /// Makes an example simpler as long as it stays one, and describes it.
    pub(super) fn refutation(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        first: Replay<'p>,
    ) -> Refutation {
        let mut replay = first;
        // What isn't needed goes back to what it is without an example.
        let mut paths: Vec<String> = replay.example.leaves.keys().cloned().collect();
        paths.sort();
        for path in paths.into_iter().take(MOST_LEFT_OUT) {
            let mut simpler = replay.example.clone();
            simpler.leaves.remove(&path);
            if let Ok(better) = self.fails(comp, givens, statement, simpler) {
                replay = better;
            }
        }
        // Strings whose width decides something.
        let shown: HashSet<String> = replay.boxes.iter().filter_map(|b| b.text.clone()).collect();
        let mut widths: Vec<_> = replay.example.widths.keys().cloned().collect();
        widths.retain(|id| shown.contains(&id.0) && !id.0.is_empty());
        widths.sort();
        let mut decisive = Vec::new();
        for id in widths.into_iter().take(MOST_LEFT_OUT) {
            let mut other = replay.example.clone();
            other.widths.insert(id.clone(), Default::default());
            if self.fails(comp, givens, statement, other).is_err() {
                decisive.push(id);
            }
        }
        let mut inputs = vec![Input {
            path: "self.width".into(),
            value: Shown::px(&replay.example.given[0]),
        }];
        for (name, window, given) in [("window.width", 0, 0), ("window.height", 1, 1)] {
            if replay.example.window[window] != replay.example.given[given] {
                inputs.push(Input {
                    path: name.into(),
                    value: Shown::px(&replay.example.window[window]),
                });
            }
        }
        inputs.extend(replay.inputs());
        for (text, font, visible) in decisive {
            let id = (text, font, visible);
            let natural = &replay.example.widths[&id].0;
            inputs.push(Input {
                path: format!("width of {:?}", id.0),
                value: Shown::px(natural),
            });
        }
        let parts = replay.explain(statement, &slack_to_refute());
        Refutation {
            example: replay.example,
            inputs,
            steps: Vec::new(),
            boxes: replay.boxes,
            parts,
        }
    }
}

impl Replay<'_> {
    /// The values that the program asked for and that aren't as small as possible.
    fn inputs(&mut self) -> Vec<Input> {
        let mut inputs = Vec::new();
        for later in self.machine.seen.clone() {
            let Some(value) = later.value.get() else {
                continue;
            };
            let is_optional = matches!(self.machine.base(later.ty), Ty::Optional(_));
            let path = if is_optional {
                optional_name(&later.path)
            } else {
                later.path.to_string()
            };
            let is_special = match self.example.leaves.get(&path) {
                Some(Leaf::Truth(value)) => *value,
                Some(Leaf::Number(value)) => !value.is_zero(),
                Some(Leaf::Text(text)) => !text.is_empty(),
                Some(Leaf::Case(tag)) => *tag != 0,
                Some(Leaf::Count(count)) => *count != 0,
                None => false,
            };
            if !is_special {
                continue;
            }
            let value = match value {
                Value::List(List::Known(items)) => Shown::Number(items.len() as f64, None),
                // The value inside is an input of its own, if it was asked for.
                Value::Cases(cases) if is_optional && !cases.is_empty() => {
                    Shown::Case("some".into(), Vec::new())
                }
                value => self.machine.shown(value, later.ty),
            };
            let path = match value {
                Shown::Number(..) if matches!(later.value.get(), Some(Value::List(_))) => {
                    format!("{}.count", later.path)
                }
                _ => later.path.to_string(),
            };
            inputs.push(Input { path, value });
        }
        inputs
    }
}
