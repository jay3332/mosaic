//! Turns what the solver found into something that can be run, and makes it as simple as possible.

use std::collections::HashSet;
use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_ir::{Code, CompId, Ty};
use mosaic_solver::{Model, Rational, Term};

use super::samples::{UsedFont, strings_for, widths_of};
use super::search::USUAL_HEIGHT;
use super::{Case, Prover, slack_to_refute};
use crate::answer::{Fact, Input, Part, ROOM, Refutation, Shown};
use crate::boxes::{Metric, NodeId};
use crate::exec::{Leaf, Leaves, Machine, optional_name};
use crate::math::is_true;
use crate::replay::{Example, Replay};
use crate::scene::Foreign;
use crate::value::{Later, List, UnknownList, Value};

/// The most values that are tried to be left out.
const MOST_LEFT_OUT: usize = 64;

/// The most values that are tried to be something else.
const MOST_PLAIN: usize = 8;

/// How many strings are tried in the place of one.
const MOST_STRINGS: usize = 4;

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
    /// The inputs in a case that the solver found, exactly as it found them.
    pub(crate) fn example_of(&self, model: &Model) -> Example {
        self.example(model, Round::Not)
    }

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
            let mut natural = number(&widths.natural);
            let mut least = number(&widths.least);
            if let Some([line, word]) = m.texts.most_in(model, key, font, visible) {
                (natural, least) = (natural.min(line), least.min(word));
            }
            let least = least.min(natural.clone());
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
    // The program may not have asked for all of what the conditions say.
    leaves.extend(m.stated.clone());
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

/// A path without the positions of items, and these positions: `people[#2].name` and `people[0].name` both become `people[].name`.
pub(super) fn positions_in(m: &Machine<'_>, path: &str) -> (String, Vec<Term>) {
    let mut parts = path.split('[');
    let mut out = parts.next().unwrap_or_default().to_owned();
    let mut positions = Vec::new();
    for part in parts {
        let (index, rest) = part.split_once(']').unwrap_or((part, ""));
        let position = match index.strip_prefix('#') {
            Some(number) => number
                .parse()
                .ok()
                .and_then(|i: usize| m.positions.get(i).cloned()),
            None => index.parse::<i64>().ok().map(Term::from),
        };
        match position {
            Some(position) => {
                positions.push(position);
                out.push_str("[]");
                out.push_str(rest);
            }
            None => {
                out.push('[');
                out.push_str(part);
            }
        }
    }
    (out, positions)
}

impl<'p> Prover<'p> {
    /// Makes an example simpler as long as it stays one, and describes it. It keeps these values, if there are any: those of the state that
    /// some steps lead to.
    pub(super) fn refutation(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        first: Replay<'p>,
        kept: Option<&Leaves>,
    ) -> Refutation {
        let mut replay = first;
        if kept.is_none() {
            replay = self.in_usual_window(comp, givens, statement, replay);
        }
        // What isn't needed goes back to what it is without an example.
        let mut paths: Vec<String> = replay.example.leaves.keys().cloned().collect();
        paths.retain(|path| kept.is_none_or(|kept| !kept.contains_key(path)));
        paths.sort();
        for path in paths.into_iter().take(MOST_LEFT_OUT) {
            let mut simpler = replay.example.clone();
            simpler.leaves.remove(&path);
            if let Ok(better) = self.fails(comp, givens, statement, simpler) {
                replay = better;
            }
        }
        // Strings whose width decides something.
        let mut decisive = self.decisive(comp, givens, statement, &replay);
        if kept.is_none()
            && let Some(better) =
                self.with_real_strings(comp, givens, statement, &replay, &decisive)
        {
            replay = better;
            decisive = self.decisive(comp, givens, statement, &replay);
        }
        let [width, height] = &replay.example.window;
        let given = &replay.example.given[0];
        let in_window = replay.is_layer();
        // A root with a width of its own doesn't take what it gets.
        let own = replay.boxes.first().map(|root| root.width);
        let is_own = own.is_some_and(|own| (own - given.to_f64()).abs() > 0.1);
        // Then it often doesn't matter how much that is.
        let room_matters = is_own && {
            let mut other = replay.example.clone();
            other.given[0] = &other.given[0] * &Rational::from(2);
            other.window[0] = other.given[0].clone().max(other.window[0].clone());
            self.fails(comp, givens, statement, other).is_err()
        };
        let sizes = [
            ("self.width", given, !in_window && !is_own),
            (ROOM, given, !in_window && room_matters),
            ("window.width", width, in_window || width != given),
            ("window.height", height, *height != USUAL_HEIGHT.into()),
        ];
        let sizes = sizes.into_iter().filter(|(.., matters)| *matters);
        let mut inputs: Vec<Input> = sizes
            .map(|(path, size, _)| Input {
                path: path.into(),
                value: Shown::px(size),
            })
            .collect();
        let plain = self.decisive_plain(comp, givens, statement, &mut replay);
        inputs.extend(replay.inputs(&plain));
        let mut sizes = replay.machine.text_sizes().into_iter();
        let size = sizes.find(|(_, holds)| is_true(holds));
        if let Some(size) = size.and_then(|(size, _)| Input::text_size(size)) {
            // The theme needn't say it, too.
            for theme in inputs.iter_mut().filter(|i| i.path.starts_with("theme ")) {
                let end = theme.path.find(", text ").unwrap_or(theme.path.len());
                theme.path.truncate(end);
            }
            inputs.push(size);
        }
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

impl<'p> Prover<'p> {
    /// The same example in a window that is as wide as the component and has a usual height, as far as it stays one.
    fn in_usual_window(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        mut replay: Replay<'p>,
    ) -> Replay<'p> {
        let attempt = |replay: &mut Replay<'p>, change: &dyn Fn(&mut Example)| {
            let mut other = replay.example.clone();
            change(&mut other);
            let sizes = |example: &Example| (example.window.clone(), example.given.clone());
            if sizes(&other) == sizes(&replay.example) {
                return true;
            }
            let found = self.fails(comp, givens, statement, other).ok();
            let is_found = found.is_some();
            if let Some(found) = found {
                *replay = found;
            }
            is_found
        };
        let usual = Rational::from(USUAL_HEIGHT);
        let is_usual = attempt(&mut replay, &|e| {
            (e.window[1], e.given[1]) = (usual.clone(), usual.clone());
        });
        if !is_usual && !attempt(&mut replay, &|e| e.window[1] = e.given[1].clone()) {
            attempt(&mut replay, &|e| e.given[1] = e.window[1].clone());
        }
        let is_as_wide = attempt(&mut replay, &|e| e.window[0] = e.given[0].clone());
        if !is_as_wide && replay.is_layer() {
            attempt(&mut replay, &|e| e.given[0] = e.window[0].clone());
        }
        replay
    }
}

/// Identifies a width in [`Example::widths`].
type Measured = (String, String, String);

impl<'p> Prover<'p> {
    /// The strings on the screen that have to be as wide as they are for a statement to be wrong.
    fn decisive(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        replay: &Replay<'p>,
    ) -> Vec<Measured> {
        let shown: HashSet<String> = replay.boxes.iter().filter_map(|b| b.text.clone()).collect();
        let mut widths: Vec<_> = replay.example.widths.keys().cloned().collect();
        widths.retain(|id| shown.contains(&id.0) && !id.0.is_empty());
        widths.sort();
        widths.truncate(MOST_LEFT_OUT);
        // A run of a large page takes a while, and most of its strings don't matter. So whole groups are left out first.
        let mut decisive = Vec::new();
        let mut groups = vec![&widths[..]];
        while let Some(group) = groups.pop() {
            let mut other = replay.example.clone();
            let none = group.iter().map(|id| (id.clone(), Default::default()));
            other.widths.extend(none);
            if group.is_empty() || self.fails(comp, givens, statement, other).is_ok() {
                continue;
            }
            if let [id] = group {
                decisive.push(id.clone());
                continue;
            }
            let (first, second) = group.split_at(group.len() / 2);
            groups.extend([second, first]);
        }
        decisive
    }

    /// The inputs that are as small as possible, but with which the statement would hold if they weren't: an empty string, `false`, a list
    /// without items.
    fn decisive_plain(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        replay: &mut Replay<'p>,
    ) -> Vec<String> {
        let mut plain = replay.plain();
        plain.truncate(MOST_PLAIN);
        let slack = slack_to_refute();
        let wrong = subjects(&replay.explain(statement, &slack));
        plain.retain(|(path, other)| {
            let mut example = replay.example.clone();
            example.leaves.insert(path.clone(), other.clone());
            let Ok(mut changed) = self.runs(comp, givens, example) else {
                return false;
            };
            match changed.holds(statement, &slack, false) {
                Ok(true) => true,
                // Something else is wrong then.
                Ok(false) => subjects(&changed.explain(statement, &slack)) != wrong,
                Err(_) => false,
            }
        });
        plain.into_iter().map(|(path, _)| path).collect()
    }

    /// The same example with strings that a program could show, and as wide as they are in a real font. `None` if it isn't one then.
    fn with_real_strings(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        replay: &Replay<'p>,
        decisive: &[Measured],
    ) -> Option<Replay<'p>> {
        let measure = &*self.options.measure;
        let mut leaves: Vec<(&String, &String)> = Vec::new();
        for (path, leaf) in &replay.example.leaves {
            if let Leaf::Text(text) = leaf {
                leaves.push((path, text));
            }
        }
        leaves.sort();
        // What each string could be instead.
        let mut others: Vec<(String, Vec<String>)> = Vec::new();
        for (text, font, visible) in decisive {
            let is_it = |(path, known): &&(&String, &String)| {
                *known == text && !replay.machine.is_tag(path)
            };
            let Some((path, _)) = leaves.iter().find(is_it) else {
                continue;
            };
            if others.iter().any(|(known, _)| known == text) || text.contains(char::is_control) {
                continue;
            }
            let id = (text.clone(), font.clone(), visible.clone());
            let (natural, least) = &replay.example.widths[&id];
            let font = UsedFont::read(font)?;
            // Nearly the whole width is a word that can't wrap.
            let is_word = least * &Rational::from(10) >= natural * &Rational::from(9);
            let all = strings_for(path, natural.to_f64(), is_word, &font, measure);
            others.push((text.clone(), all));
        }
        for round in 0..MOST_STRINGS {
            // The words of the program itself are as wide as they are, if that is wide enough.
            for keeps_own in [false, true] {
                let mut example = replay.example.clone();
                for leaf in example.leaves.values_mut() {
                    let Leaf::Text(text) = leaf else { continue };
                    let other = others.iter().find(|(known, _)| known == text);
                    if let Some(other) = other.and_then(|(_, all)| all.get(round)) {
                        *text = other.clone();
                    }
                }
                if !keeps_own {
                    example.widths.clear();
                }
                if let Some(found) = self.measured(comp, givens, statement, example) {
                    return Some(found);
                }
            }
            if others.iter().all(|(_, all)| all.len() <= round + 1) {
                break;
            }
        }
        None
    }

    /// Runs an example with the widths that strings have in a real font, where it doesn't say other ones.
    fn measured(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        mut example: Example,
    ) -> Option<Replay<'p>> {
        loop {
            let more = self.options.more.clone();
            let replay = self.replay(comp, example.clone(), more).ok()?;
            let mut is_new = false;
            for id in replay.measured() {
                if !example.widths.contains_key(&id)
                    && let Some(font) = UsedFont::read(&id.1)
                {
                    let widths = widths_of(&id.0, &font, &*self.options.measure);
                    example.widths.insert(id, widths);
                    is_new = true;
                }
            }
            if !is_new {
                return self.fails(comp, givens, statement, example).ok();
            }
        }
    }
}

/// The views that something is wrong with.
fn subjects(parts: &[Part]) -> Vec<Rc<str>> {
    let views = parts.iter().filter_map(|part| match &part.fact {
        Fact::Named(_, Shown::View(view)) | Fact::SticksOut(view, ..) => Some(view.clone()),
        _ => None,
    });
    views.collect()
}

/// Whether a value isn't as small as possible.
fn is_special(leaf: &Leaf) -> bool {
    match leaf {
        Leaf::Truth(value) => *value,
        Leaf::Number(value) => !value.is_zero(),
        Leaf::Text(text) => !text.is_empty(),
        Leaf::Case(tag) => *tag != 0,
        Leaf::Count(count) => *count != 0,
    }
}

impl Replay<'_> {
    /// The component is in front of the window, so that no other size matters.
    fn is_layer(&self) -> bool {
        self.boxes
            .first()
            .is_some_and(|first| first.kind == NodeKind::Layer)
    }

    /// The name that the leaf of an input has.
    fn leaf_name(&self, later: &Later) -> String {
        if matches!(self.machine.base(later.ty), Ty::Optional(_)) {
            optional_name(&later.path)
        } else {
            later.path.to_string()
        }
    }

    fn is_special(&self, path: &str) -> bool {
        self.example.leaves.get(path).is_some_and(is_special)
    }

    /// The inputs that the program asked for and that are as small as possible, each with another value.
    fn plain(&self) -> Vec<(String, Leaf)> {
        let plain = self.machine.seen.iter().filter_map(|later| {
            let path = self.leaf_name(later);
            // What a view is in the middle of, such as `hovered`, is only worth a word if it is true.
            if self.is_special(&path) || path.contains('#') {
                return None;
            }
            let other = match later.value.get()? {
                Value::Bool(_) => Leaf::Truth(true),
                Value::Num(_) => Leaf::Number(Rational::ONE),
                Value::Str(_) if self.machine.is_tag(&path) => {
                    Leaf::Text(self.machine.other_tag()?)
                }
                Value::Str(_) => Leaf::Text("a".into()),
                Value::Cases(_) => Leaf::Case(1),
                Value::List(_) => Leaf::Count(1),
                _ => return None,
            };
            Some((path, other))
        });
        plain.collect()
    }

    /// The values that the program asked for and that aren't as small as possible, or are among these.
    fn inputs(&mut self, others: &[String]) -> Vec<Input> {
        let mut inputs = Vec::new();
        for later in self.machine.seen.clone() {
            let Some(value) = later.value.get() else {
                continue;
            };
            let is_optional = matches!(self.machine.base(later.ty), Ty::Optional(_));
            let path = self.leaf_name(&later);
            if !self.is_special(&path) && !others.contains(&path) {
                continue;
            }
            let value = match value {
                Value::List(List::Known(items)) => Shown::Number(items.len() as f64, None),
                // The value inside is an input of its own, if it was asked for.
                Value::Cases(cases) if is_optional && cases.iter().any(|case| case.tag == 1) => {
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
            // A slot has no value of its own, but views with sizes.
            if value != Shown::Nothing {
                inputs.push(Input { path, value });
            }
        }
        for seen in &self.machine.scene.nodes {
            if seen.foreign != Foreign::Passed {
                continue;
            }
            for name in ["width", "height"] {
                let path = format!("{}.{name}", seen.path);
                if let Some(Leaf::Number(size)) = self.example.leaves.get(&path)
                    && !size.is_zero()
                {
                    let value = Shown::px(size);
                    inputs.push(Input { path, value });
                }
            }
        }
        inputs
    }
}
