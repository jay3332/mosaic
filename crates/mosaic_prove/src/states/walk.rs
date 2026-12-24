//! Finds a way to a place in the graph, step by step with known values, and tries it.
//!
//! A class stands for many states, so an edge from it needn't be possible in the state that the component is really in. The walk therefore knows
//! the value of every cell. It asks the solver what each turn makes of them, goes first where the goal is near, and lets the interpreter repeat
//! what it finds. What services answer at once or later, and what a person types, is what the solver needs for the next class.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use mosaic_ir::{CellKind, CompId, ContextId};
use mosaic_solver::{Formula, Rational};

use super::decide::{Next, Spot};
use super::follow::Act;
use super::graph::{Edge, Explored};
use super::plan::{DEEPEST, Own, World, cells_of, seen};
use super::stage::{Failed, Given, Planned, Real, Stage};
use super::values::Fixed;
use crate::answer::Input;
use crate::exec::Moment;
use crate::math::is_false;
use crate::value::Value;

/// How often the solver is asked for a step.
const MOST_QUERIES: usize = 1500;

/// How many inputs of the component are tried.
const MOST_INPUTS: usize = 3;

/// How many ways are tried in the interpreter.
const MOST_RUNS: usize = 12;

/// How many places of the graph are looked for.
const MOST_SPOTS: usize = 12;

/// The cost of a turn, and of an answer that is there at once. That is rare, so it costs a little more than an answer that comes later.
const TURN: usize = 10;
const AT_ONCE: usize = 11;

/// A run that gets to a place in the graph.
#[derive(Clone, Debug)]
pub(super) struct Found {
    /// Which of the places it is.
    pub spot: usize,
    pub given: Given,
    /// The size of the window.
    pub size: [Rational; 2],
    /// What the component gets, for people.
    pub inputs: Vec<Input>,
    /// What a person does and what services answer.
    pub steps: Vec<String>,
    /// The one of them that brings about the turn, if the place is one.
    pub cause: String,
    /// The cells in that state, or before that turn, in the order of [`Walk::cells`]. Those that aren't known are [`Fixed::Other`].
    pub before: Vec<Fixed>,
    /// The cells after the turn.
    pub after: Option<Vec<Fixed>>,
    /// All of that, for the solver.
    pub pins: Vec<Formula>,
}

/// Why nothing was found.
#[derive(Debug)]
pub(super) enum Lost {
    /// There is no way.
    Nowhere,
    /// There is one in the model, but it can't be tried.
    Untried(String),
}

/// Whether something is wrong in a state that a run got to, and if not, why that can't be said.
pub(super) type Check<'a, 'p> =
    &'a mut dyn FnMut(&mut Explored<'p>, &Found, &[Own]) -> Result<(), Option<String>>;

/// A state with known values.
struct Place {
    class: usize,
    /// How many tasks wait at each point. The class only says so up to two.
    waits: Vec<u32>,
    cells: Vec<Fixed>,
    parent: Option<usize>,
    step: Planned,
    depth: usize,
}

/// A search for one place in the graph.
struct Trip<'s> {
    spot: &'s Spot,
    world: &'s World,
    /// What the cells should be there, if there is a choice.
    goal: &'s [Fixed],
    /// How far each class is from there.
    distances: Vec<Option<usize>>,
    places: Vec<Place>,
    /// Where it has looked.
    seen: HashSet<(usize, Vec<u32>, Vec<Fixed>)>,
    /// Where to look next: the cheapest first, then the oldest.
    queue: BinaryHeap<Reverse<(usize, usize)>>,
}

/// Looks for ways.
pub(super) struct Walk<'a, 'p> {
    pub(super) explored: &'a mut Explored<'p>,
    pub(super) comp: CompId,
    /// The cells that say which state it is: first those of the component.
    pub(super) cells: Vec<Own>,
    pub(super) contexts: Vec<(ContextId, Value)>,
    pub(super) stage: Stage,
    /// Decides what the model can't.
    check: Option<Check<'a, 'p>>,
    queries: usize,
    runs: usize,
    problem: Option<String>,
}

impl<'a, 'p> Walk<'a, 'p> {
    /// Prepares the program. If there is no `check`, the model has to say that the place is what was looked for.
    pub fn new(explored: &'a mut Explored<'p>, check: Option<Check<'a, 'p>>) -> Self {
        let cells = cells_of(explored);
        let scope = explored.turns.case.scope.clone();
        let comp = scope.instance().comp;
        let m = explored.m();
        let program = m.program;
        let before = Moment::default();
        let mut contexts = Vec::new();
        for (id, cell) in program.comps[comp].cells.iter_enumerated() {
            if let CellKind::Context(context) = cell.kind {
                let value = m.at_moment(&before, |m| m.cell(&scope, id));
                m.look_into(&value, DEEPEST);
                contexts.push((context, value));
            }
        }
        for prop in &program.comps[comp].props {
            let value = m.at_moment(&before, |m| m.cell(&scope, prop.cell));
            m.look_into(&value, DEEPEST);
        }
        m.dark();
        for (_, _, value) in m.service_values() {
            m.look_into(&value, DEEPEST);
        }
        let other: Vec<ContextId> = contexts.iter().map(|(id, _)| *id).collect();
        let stage = Stage::new(program, comp, &other);
        let mut walk = Self {
            explored,
            comp,
            cells,
            contexts,
            stage,
            check,
            queries: 0,
            runs: 0,
            problem: None,
        };
        for turn in 0..walk.explored.turns.all.len() {
            walk.look_at(turn);
        }
        walk
    }

    /// The solver has to know the shapes of all values before it is asked for some.
    fn look_at(&mut self, turn: usize) {
        for value in self.after(turn) {
            self.explored.m().look_into(&value, DEEPEST);
        }
        let turn = &self.explored.turns.all[turn];
        let mut outside = turn.inputs.clone();
        let mut args = Vec::new();
        for done in &turn.acts {
            if let Act::Call(call) = &done.act {
                outside.push(call.answer.clone());
                args.extend(call.args.iter().cloned());
            }
        }
        let m = self.explored.m();
        for arg in args {
            m.look_into(&arg, DEEPEST);
        }
        for given in outside {
            if let Some(value) = seen(m, &given.path) {
                m.look_into(&value, DEEPEST);
            }
        }
    }

    /// Looks for the shortest run that gets to one of these places.
    pub fn to_any(&mut self, spots: &[Spot]) -> Result<Found, Lost> {
        // The nearest ones first. None can be nearer than the graph says.
        let mut order: Vec<(usize, usize)> = Vec::new();
        for (index, spot) in spots.iter().enumerate() {
            let distances = self.explored.distances(&self.only(spot.class));
            let starts = self.explored.starts.iter();
            if let Some(least) = starts.filter_map(|start| distances[*start]).min() {
                order.push((least + 1 + usize::from(spot.turn.is_some()), index));
            }
        }
        order.sort();
        let mut best: Option<(usize, Found)> = None;
        for (least, index) in order.into_iter().take(MOST_SPOTS) {
            let limit = best.as_ref().map(|(cost, _)| *cost);
            if limit.is_some_and(|limit| limit <= least * TURN) {
                break;
            }
            if let Some(better) = self.to(index, &spots[index], limit) {
                best = Some(better);
            }
        }
        match best {
            Some((_, found)) => Ok(found),
            None => Err(match self.problem.take() {
                Some(problem) => Lost::Untried(problem),
                None => Lost::Nowhere,
            }),
        }
    }

    fn only(&self, class: usize) -> Vec<bool> {
        (0..self.explored.classes.len()).map(|c| c == class).collect()
    }

    /// Looks for a run to one place that costs less than the limit. Also gives what it costs.
    fn to(&mut self, index: usize, spot: &Spot, limit: Option<usize>) -> Option<(usize, Found)> {
        let mut there = vec![
            self.explored.is_in(&self.explored.classes[spot.class].options),
            spot.holds.clone(),
            self.same_services(),
            self.is_root_of_window(),
        ];
        there.extend(spot.known.iter().cloned());
        there.extend(self.in_turn(spot));
        for _ in 0..MOST_INPUTS {
            let model = self.usual_model(&there)?;
            let world = self.world(&model);
            let goal = self.cells_in(&model);
            let mut trip = Trip {
                spot,
                world: &world,
                goal: &goal,
                distances: self.explored.distances(&self.only(spot.class)),
                places: Vec::new(),
                seen: HashSet::new(),
                queue: BinaryHeap::new(),
            };
            if let Some(found) = self.go(index, &mut trip, limit) {
                return Some(found);
            }
            let other = !Formula::and(world.pins);
            if is_false(&other) {
                break;
            }
            there.push(other);
        }
        None
    }

    /// What holds when the turn of a place happens, if it has one: also that nothing but the plan has a say in it.
    fn in_turn(&self, spot: &Spot) -> Vec<Formula> {
        let Some(turn) = spot.turn else {
            return Vec::new();
        };
        let mut all = self.explored.happens(turn);
        all.extend(spot.outcome.map(|outcome| {
            let outcome = &self.explored.outcomes[outcome];
            self.explored.has_outcome(turn, outcome)
        }));
        all.extend(self.only_planned(turn));
        all
    }

    /// The model follows all of a turn, and it changes nothing outside of the component.
    fn only_planned(&self, turn: usize) -> Vec<Formula> {
        let turn = &self.explored.turns.all[turn];
        let outside = turn.outside.iter().map(|issue| !&issue.when);
        outside.chain([!&turn.changes_outside]).collect()
    }

    /// Cells of services have one value: nothing changes them in a run that is tried.
    fn same_services(&mut self) -> Formula {
        let m = self.explored.m();
        let all = m.service_values();
        let mut same = Vec::new();
        for pair in all.windows(2) {
            let ((a, i, x), (b, j, y)) = (&pair[0], &pair[1]);
            if (a, i) == (b, j) {
                same.push(m.equal(x, y));
            }
        }
        Formula::and(same)
    }

    /// The component is all there is in the window.
    pub(super) fn is_root_of_window(&mut self) -> Formula {
        let g = &self.explored.m().g;
        g.given_width.eq(&g.window.0) & g.given_height.eq(&g.window.1)
    }

    /// Goes from the start to a place, with the same things around it all the way.
    fn go(
        &mut self,
        index: usize,
        trip: &mut Trip<'_>,
        limit: Option<usize>,
    ) -> Option<(usize, Found)> {
        self.steps_from(None, trip);
        while let Some(Reverse((_, at))) = trip.queue.pop() {
            if self.queries > MOST_QUERIES || self.runs > MOST_RUNS {
                return None;
            }
            let place = &trip.places[at];
            let state = (place.class, place.waits.clone(), place.cells.clone());
            let cost = place.depth + usize::from(trip.spot.turn.is_some()) * TURN;
            // Whoever got there first took the best way.
            if limit.is_some_and(|limit| cost >= limit) || !trip.seen.insert(state) {
                continue;
            }
            if place.class == trip.spot.class
                && let Some(found) = self.arrive(index, trip, at)
            {
                return Some((cost, found));
            }
            self.steps_from(Some(at), trip);
        }
        None
    }

    /// Finds out where the turns lead that are possible in a state.
    fn steps_from(&mut self, from: Option<usize>, trip: &mut Trip<'_>) {
        let points = self.explored.turns.follow.0.borrow().points.len();
        let mut waits = vec![0; points];
        let (edges, mut facts, depth): (Vec<Edge>, _, _) = match from {
            None => (self.explored.first.clone(), Vec::new(), 0),
            Some(at) => {
                let place = &trip.places[at];
                let out = self.explored.out[place.class].iter();
                let edges = out.map(|edge| self.explored.edges[*edge].clone()).collect();
                waits.clone_from(&place.waits);
                (edges, self.pins(&place.cells), place.depth)
            }
        };
        facts.extend(trip.world.pins.iter().cloned());
        facts.extend(trip.world.calm.iter().cloned());
        let mut steps: Vec<((usize, usize), Option<Planned>)> = Vec::new();
        for edge in edges {
            let Some(left) = trip.distances[edge.to] else {
                continue;
            };
            let Some(waits) = self.explored.really_waiting(&waits, edge.turn, edge.outcome) else {
                continue;
            };
            let mut class = self.explored.classes[edge.to].waits.iter().zip(&waits);
            if !class.all(|(some, real)| u32::from(*some) == (*real).min(2)) {
                continue;
            }
            let id = (edge.turn, edge.outcome);
            let step = match steps.iter().find(|(known, _)| *known == id) {
                Some((_, step)) => step.clone(),
                None => {
                    let goal = (edge.to == trip.spot.class).then_some(trip.goal);
                    let step = self.step(&facts, edge.turn, edge.outcome, goal);
                    steps.push((id, step.clone()));
                    step
                }
            };
            let Some(step) = step else {
                continue;
            };
            let cells = step.cells.clone();
            let at_once = step.calls.iter().filter(|call| call.is_early).count();
            let depth = depth + TURN + at_once * AT_ONCE;
            let id = trip.places.len();
            trip.queue.push(Reverse((depth + left * TURN, id)));
            trip.places.push(Place {
                class: edge.to,
                waits,
                cells,
                parent: from,
                step,
                depth,
            });
        }
    }

    /// Makes a turn in a state with known values, so that it ends in some way. If there is a choice, the cells should be `goal` afterwards.
    fn step(
        &mut self,
        facts: &[Formula],
        turn: usize,
        outcome: usize,
        goal: Option<&[Fixed]>,
    ) -> Option<Planned> {
        if self.queries > MOST_QUERIES || !self.can_be_tried(turn) {
            return None;
        }
        self.queries += 1;
        let after = self.after(turn);
        let mut known = facts.to_vec();
        known.extend(self.explored.happens(turn));
        let outcome = &self.explored.outcomes[outcome];
        known.push(self.explored.has_outcome(turn, outcome));
        known.extend(self.only_planned(turn));
        let mut model = None;
        if let Some(goal) = goal {
            let m = self.explored.m();
            let same = after.iter().zip(goal);
            let same: Vec<_> = same.map(|(value, fixed)| m.pin(value, fixed)).collect();
            let wanted = known.iter().cloned().chain(same);
            model = self.explored.model_of(wanted);
        }
        if model.is_none() {
            model = self.explored.model_of(known);
        }
        Some(self.planned(turn, &after, &model?))
    }

    /// Tries the way to a state in the class of the goal, and one more turn if the goal is a turn.
    fn arrive(&mut self, index: usize, trip: &Trip<'_>, at: usize) -> Option<Found> {
        let spot = trip.spot;
        let way = std::iter::successors(Some(at), |at| trip.places[*at].parent);
        let mut plan: Vec<Planned> = way.map(|at| trip.places[at].step.clone()).collect();
        plan.reverse();
        let mut facts = self.pins(&trip.places[at].cells);
        facts.extend(trip.world.pins.iter().cloned());
        facts.extend(spot.known.iter().cloned());
        let mut chosen = Vec::new();
        match spot.turn {
            None if self.check.is_none() => {
                if !self.explored.always(facts, &spot.holds) {
                    return None;
                }
            }
            None => {
                facts.push(spot.holds.clone());
                self.queries += 1;
                self.explored.model_of(facts)?;
            }
            Some(turn) => {
                if !self.can_be_tried(turn) {
                    self.problem.get_or_insert_with(|| {
                        "it ends with a step that only something outside brings about".into()
                    });
                    return None;
                }
                facts.extend(self.in_turn(spot));
                facts.push(spot.holds.clone());
                facts.extend(trip.world.calm.iter().cloned());
                self.queries += 1;
                let model = self.explored.model_of(facts)?;
                let after = self.after(turn);
                plan.push(self.planned(turn, &after, &model));
                chosen = self.explored.choose(turn, &model)?;
                // It happens, since it was made to.
                chosen.extend(self.explored.happens(turn));
                // Nothing around the component changes in a run.
                chosen.push(!&self.explored.turns.all[turn].changes_outside);
            }
        }
        let has_next = spot.next.as_ref().and_then(|next| {
            let cells = &plan.last()?.cells;
            self.next_step(trip.world, cells, next)
        });
        let more = usize::from(has_next.is_some());
        plan.extend(has_next);
        self.runs += 1;
        let done = match self.stage.run(&trip.world.given, &plan) {
            Ok(done) => done,
            Err(failed) => {
                self.problem.get_or_insert(match failed {
                    Failed::Untried(what) => what,
                    Failed::Else(step) => {
                        format!("the program does something else than expected in step {step}")
                    }
                });
                return None;
            }
        };
        let mut states = done.states;
        states.truncate(states.len() - more);
        let cause = done.steps[states.len() - 1].first();
        let after = spot.turn.and_then(|_| states.pop());
        let after = after.map(|state| self.all_cells(&state));
        let before = self.all_cells(&states.pop().unwrap_or_default());
        let mut pins = self.pins(&before);
        pins.extend(trip.world.pins.iter().cloned());
        pins.extend(chosen);
        // The numbers of a run are rounded, and the model may be wrong. Is it still what was looked for?
        let options = &self.explored.classes[spot.class].options;
        let mut place = vec![self.explored.is_in(options)];
        place.extend(self.in_turn(spot));
        if std::env::var_os("MOSAIC_TRACE").is_some() {
            eprintln!("TRACE pins {}", self.explored.model_of(pins.clone()).is_some());
            for f in &place {
                if !self.explored.always(pins.clone(), f) {
                    eprintln!("TRACE not implied: {f:?}");
                    if let Formula::And(parts) = f {
                        for f in parts.iter() {
                            if !self.explored.always(pins.clone(), f) {
                                let cx = &self.explored.m().g.cx;
                                let why = cx.loose_in(std::slice::from_ref(f));
                                let why: Vec<_> = why.iter().map(|w| &cx.loose[w.0 as usize].what).collect();
                                eprintln!("  part {f:?} {why:?}");
                            }
                        }
                    }
                }
            }
        }
        let is_there = self.explored.model_of(pins.clone()).is_some()
            && self.explored.always(pins.clone(), &Formula::and(place));
        let found = Found {
            spot: index,
            given: trip.world.given.clone(),
            size: trip.world.size.clone(),
            inputs: self.inputs(trip.world),
            cause: cause.cloned().unwrap_or_default(),
            steps: done.steps.concat(),
            before,
            after,
            pins,
        };
        let result = if !is_there {
            Err(Some("the run ends in another state than expected".into()))
        } else if let Some(check) = self.check.take() {
            let result = check(self.explored, &found, &self.cells);
            self.check = Some(check);
            result
        } else {
            let mut facts = found.pins.clone();
            facts.extend(spot.known.iter().cloned());
            let is_so = self.explored.always(facts, &spot.holds);
            is_so.then_some(()).ok_or_else(|| Some("rounding decides it".into()))
        };
        match result {
            Ok(()) => Some(found),
            Err(problem) => {
                if self.problem.is_none() {
                    self.problem = problem;
                }
                None
            }
        }
    }

    /// Makes one of the turns that can come next, so that the run shows it.
    fn next_step(&mut self, world: &World, cells: &[Fixed], next: &Next) -> Option<Planned> {
        let mut facts = self.pins(cells);
        facts.extend(world.pins.iter().chain(&world.calm).cloned());
        next.turns.iter().find_map(|(turn, like)| {
            let class = &self.explored.classes[next.class];
            if !self.explored.may_happen(class, *turn) || !self.can_be_tried(*turn) {
                return None;
            }
            self.queries += 1;
            let after = self.after(*turn);
            let mut known = facts.clone();
            known.extend(self.explored.happens(*turn));
            known.extend(self.only_planned(*turn));
            known.push(like.clone());
            let model = self.explored.model_of(known)?;
            Some(self.planned(*turn, &after, &model))
        })
    }

    /// The cells of a state of a run, in the order of [`Walk::cells`].
    fn all_cells(&self, state: &Real) -> Vec<Fixed> {
        let program = self.explored.turns.case.machine.program;
        let mut own = state.cells.iter();
        let cells = self.cells.iter().map(|cell| {
            if !cell.is_inside() {
                return own.next().cloned().unwrap_or(Fixed::Other);
            }
            let shown = super::world::own_cells(&program.comps[cell.comp]);
            let position = shown.iter().position(|id| *id == cell.id);
            let known = state.inside.get(&cell.comp).zip(position);
            let known = known.and_then(|(cells, position)| cells.get(position));
            known.cloned().unwrap_or(Fixed::Other)
        });
        cells.collect()
    }
}
