//! Where a person, services and time can surely lead a component: for `s.reaches(…)` and for steps that are always possible.
//!
//! A class leads to a goal for sure if in each of its states one of a few turns does. What comes from outside in these turns, such as the
//! answer of a service, may be chosen, but once for all states of the class: a text that a person types, or `.ok(order)`.

use mosaic_solver::{Formula, Model, Outcome};

use super::graph::Explored;
use super::turns::Cause;
use crate::exec::Machine;
use crate::math::is_false;
use crate::value::Value;

/// How often other things from outside are tried.
const MOST_TRIES: usize = 3;

/// The longest text that a person surely types.
const LONGEST_TEXT: usize = 200;

/// What a turn has to do: it leads to a class among these, and in a state in which this holds.
pub(super) enum Goal<'a> {
    Classes(&'a [bool]),
    /// For each turn that counts, by number, what has to hold after it.
    Next(&'a [(usize, Formula)]),
}

/// What a turn does in the states of a class.
enum Tried {
    /// What it has to, in each.
    Surely,
    /// That in some of them.
    Sometimes(One),
    Never,
}

/// A turn that does what it has to in some states.
struct One {
    /// What comes from outside, and what holds whenever it happens.
    chosen: Vec<Formula>,
    does: Formula,
}

impl Explored<'_> {
    /// The classes from which there is surely a way to one of these.
    pub(super) fn surely_leading_to(&mut self, goal: &[bool]) -> Vec<bool> {
        let mut good = goal.to_vec();
        let may = self.leading_to(goal);
        let mut into: Vec<Vec<usize>> = vec![Vec::new(); self.classes.len()];
        for edge in &self.edges {
            if !into[edge.to].contains(&edge.from) {
                into[edge.to].push(edge.from);
            }
        }
        // Classes that got a neighbour that is good.
        let mut next: Vec<usize> = (0..good.len()).filter(|c| good[*c]).collect();
        while !next.is_empty() {
            let mut look: Vec<usize> = next.iter().flat_map(|c| into[*c].clone()).collect();
            look.sort();
            look.dedup();
            next.clear();
            for class in look {
                if !good[class] && may[class] && self.surely_leads(class, &Goal::Classes(&good)) {
                    good[class] = true;
                    next.push(class);
                }
            }
        }
        good
    }

    /// Whether in every state of a class there is a turn that does what it has to.
    pub(super) fn surely_leads(&mut self, class: usize, goal: &Goal<'_>) -> bool {
        // What each turn needs to be a success, and what has to come from outside for that.
        let mut tries = Vec::new();
        for turn in 0..self.turns.all.len() {
            match self.try_turn(class, turn, goal) {
                Tried::Surely => return true,
                Tried::Sometimes(one) => tries.push(one),
                Tried::Never => {}
            }
        }
        // One of them may do in some states, and another one in the others.
        let is_in = self.is_in(&self.classes[class].options);
        let mut known = vec![is_in];
        let mut succeeds = Vec::new();
        for one in tries {
            known.extend(one.chosen);
            succeeds.push(one.does);
        }
        succeeds.len() > 1
            && self.model_of(known.iter().cloned()).is_some()
            && self.always(known, &Formula::or(succeeds))
    }

    /// Whether a turn does what it has to in every state of a class.
    pub(super) fn turn_surely_leads(&mut self, class: usize, turn: usize, goal: &Goal<'_>) -> bool {
        matches!(self.try_turn(class, turn, goal), Tried::Surely)
    }

    fn try_turn(&mut self, class: usize, turn: usize, goal: &Goal<'_>) -> Tried {
        if !self.may_surely_happen(class, turn) {
            return Tried::Never;
        }
        let Some(does) = self.does(class, turn, goal) else {
            return Tried::Never;
        };
        let is_in = self.is_in(&self.classes[class].options);
        let is_late = match goal {
            Goal::Classes(good) => self.turns.all[turn].late.clone().filter(|late| {
                // Then the next value does it.
                self.only_postpones(class, turn, late, good)
            }),
            // It asks for the very next turn.
            Goal::Next(_) => None,
        };
        let all = &self.turns.all[turn];
        let mut given = all.given.clone();
        if let Some(late) = is_late {
            given = given & !late;
        }
        let outside = Formula::or(all.outside.iter().map(|issue| issue.when.clone()));
        let does = does & &all.when & &all.usable & !&all.stops & !outside;
        let mut first = None;
        let mut others = Vec::new();
        for _ in 0..MOST_TRIES {
            let facts = [is_in.clone(), given.clone(), does.clone()];
            let Some(model) = self.model_of(facts.into_iter().chain(others.clone())) else {
                break;
            };
            let Some(mut chosen) = self.choose(turn, &model) else {
                break;
            };
            others.push(!Formula::and(chosen.clone()));
            chosen.push(given.clone());
            let mut known = chosen.clone();
            known.push(is_in.clone());
            if self.always(known, &does) {
                return Tried::Surely;
            }
            first.get_or_insert(One {
                chosen,
                does: does.clone(),
            });
        }
        first.map_or(Tried::Never, Tried::Sometimes)
    }

    /// Whether a turn that brings a value that is out of date leaves the component where the next value does the same as here, or where it is
    /// good anyway. The next one isn't out of date, unless somebody wants that.
    fn only_postpones(&mut self, class: usize, turn: usize, late: &Formula, good: &[bool]) -> bool {
        let is_in = self.is_in(&self.classes[class].options);
        let all = &self.turns.all[turn];
        let outside = Formula::or(all.outside.iter().map(|issue| issue.when.clone()));
        let goes_on = all.when.clone() & !&all.stops & !outside;
        let known = vec![is_in, all.given.clone(), late.clone()];
        if !self.always(known.clone(), &goes_on) {
            return false;
        }
        let away: Vec<usize> = (self.out[class].iter().map(|edge| &self.edges[*edge]))
            .filter(|edge| edge.turn == turn && edge.to != class && !good[edge.to])
            .map(|edge| edge.outcome)
            .collect();
        away.into_iter().all(|outcome| {
            let leads_away = self.has_outcome(turn, &self.outcomes[outcome]);
            self.always(known.clone(), &!leads_away)
        })
    }

    /// Whether a turn happens in every state of a class in which it is possible, if whoever has a say in it wants that.
    fn may_surely_happen(&self, class: usize, turn: usize) -> bool {
        let class = &self.classes[class];
        let all = &self.turns.all[turn];
        let is_known = match all.cause {
            // It goes on whether somebody wants it or not, but nobody knows with what.
            Cause::GoOn(point) => self.is_counted(point) && class.waits[point] > 0,
            _ => true,
        };
        all.is_free && is_known && self.may_happen(class, turn)
    }

    /// When a turn does what it has to, if it can.
    fn does(&mut self, class: usize, turn: usize, goal: &Goal<'_>) -> Option<Formula> {
        match goal {
            Goal::Next(turns) => {
                let (_, does) = turns.iter().find(|(index, _)| *index == turn)?;
                Some(does.clone())
            }
            Goal::Classes(good) => {
                let mut outcomes: Vec<(usize, bool)> = Vec::new();
                for edge in &self.out[class] {
                    let edge = &self.edges[*edge];
                    if edge.turn != turn {
                        continue;
                    }
                    let is_good = good[edge.to] && !self.may_stop[edge.to];
                    match outcomes.iter_mut().find(|(o, _)| *o == edge.outcome) {
                        // Which class it is depends on how many tasks wait, which isn't known.
                        Some((_, all)) => *all &= is_good,
                        None => outcomes.push((edge.outcome, is_good)),
                    }
                }
                let good = outcomes.into_iter().filter(|(_, is_good)| *is_good);
                let good = good.map(|(o, _)| self.has_outcome(turn, &self.outcomes[o]));
                let does = Formula::or(good.collect::<Vec<_>>());
                (!is_false(&does)).then_some(does)
            }
        }
    }

    pub(super) fn model_of(&mut self, facts: impl IntoIterator<Item = Formula>) -> Option<Model> {
        let solver = &mut self.m().g.cx.solver;
        solver.push();
        for fact in facts {
            solver.assert(fact);
        }
        let outcome = solver.check();
        solver.pop();
        match outcome {
            Outcome::Sat(model) => Some(model),
            _ => None,
        }
    }

    /// Whether something always holds where some facts do.
    pub(super) fn always(&mut self, known: Vec<Formula>, goal: &Formula) -> bool {
        let solver = &mut self.m().g.cx.solver;
        solver.push();
        for fact in known {
            solver.assert(fact);
        }
        let outcome = self.m().g.cx.ask(goal);
        self.m().g.cx.solver.pop();
        match outcome {
            Outcome::Unsat(proof) => {
                self.proof_steps += proof.len();
                true
            }
            _ => false,
        }
    }

    /// Everything that comes from outside in a turn is what it is in a model. `None` if somebody can't choose it that way.
    pub(super) fn choose(&mut self, turn: usize, model: &Model) -> Option<Vec<Formula>> {
        let number = format!("~{turn}.");
        let is_typed = matches!(self.turns.all[turn].cause, Cause::Event(..));
        let mut all = Vec::new();
        for act in &self.turns.all[turn].acts {
            if let super::follow::Act::Call(call) = &act.act
                && let Some(at_once) = &call.at_once
            {
                all.push(is_as_in(model, at_once));
            }
        }
        if let Cause::Event(node, _) = self.turns.all[turn].cause {
            all.extend(self.chosen_item(node, model));
        }
        let m = self.m();
        for later in m.seen.clone() {
            if !later.path.starts_with(&number) || !model.holds(&later.exists) {
                continue;
            }
            match later.value.get() {
                Some(Value::Bool(holds)) => all.push(is_as_in(model, holds)),
                Some(Value::Num(term)) => all.push(term.eq(model.eval(term))),
                Some(Value::Cases(cases)) => {
                    all.extend(cases.iter().map(|case| is_as_in(model, &case.when)));
                }
                Some(Value::Str(text)) => {
                    let typed = m.texts.example(model, text);
                    if is_typed && !can_be_typed(&typed) {
                        return None;
                    }
                    let same =
                        m.texts
                            .equal(&mut m.g.cx, text, &crate::text::Text::constant(&typed));
                    all.push(same);
                }
                _ => {}
            }
        }
        for list in m.lists.clone() {
            if list.path.starts_with(&number) && model.holds(&list.exists) {
                all.push(list.count.eq(model.eval(&list.count)));
            }
        }
        Some(all)
    }

    /// Which item of a list a person uses.
    fn chosen_item(&mut self, node: crate::boxes::NodeId, model: &Model) -> Vec<Formula> {
        let m = self.m();
        let path = m.scene.nodes[node.0 as usize].path.clone();
        let indices = path.split("[#").skip(1);
        let indices = indices.filter_map(|rest| rest.split(']').next()?.parse::<usize>().ok());
        let positions = indices.filter_map(|index| m.positions.get(index));
        positions.map(|at| at.eq(model.eval(at))).collect()
    }

    /// Finds out in which classes code of the view could stop the program.
    pub(super) fn look_at_stops(&mut self, m: &mut Machine<'_>, scope: &crate::scope::Scope) {
        let stops = Formula::or(m.scene.stops.iter().cloned());
        self.may_stop = vec![false; self.classes.len()];
        if is_false(&stops) {
            return;
        }
        m.reset_steps();
        let options: Vec<Vec<Formula>> = self.aspects.iter().map(|a| a.now(m, scope)).collect();
        let mut known: std::collections::HashMap<Vec<u8>, bool> = Default::default();
        for (index, class) in self.classes.iter().enumerate() {
            let may = *known.entry(class.options.clone()).or_insert_with(|| {
                let solver = &mut m.g.cx.solver;
                solver.push();
                for (aspect, option) in options.iter().zip(&class.options) {
                    solver.assert(aspect[usize::from(*option)].clone());
                }
                let never = m.g.cx.never(&stops);
                m.g.cx.solver.pop();
                !never
            });
            self.may_stop[index] = may;
        }
    }
}

fn is_as_in(model: &Model, formula: &Formula) -> Formula {
    if model.holds(formula) {
        formula.clone()
    } else {
        !formula
    }
}

/// Whether a person can put a text into any input, however short its lines are.
fn can_be_typed(text: &str) -> bool {
    text.chars().count() <= LONGEST_TEXT && !text.chars().any(char::is_control)
}
