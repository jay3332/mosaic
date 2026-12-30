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
use super::stage::{Done, Failed, Given, Planned, Real, Stage};
use super::turns::Cause;
use super::values::Fixed;
use crate::answer::Input;
use crate::exec::Moment;
use crate::exec::Waits;
use crate::math::is_false;
use crate::value::Value;

/// How often the solver is asked for a step.
const MOST_QUERIES: usize = 1500;

/// How many steps of the solver take as long as to read a fact.
const STEPS_FOR_A_FACT: u64 = 4;

/// How many inputs of the component are tried.
const MOST_INPUTS: usize = 3;

/// How many ways are tried in the interpreter.
const MOST_RUNS: usize = 12;

/// How many runs may show what the cells are after a step for which the model can only guess.
const MOST_LOOKS: usize = 60;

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

type Works = Vec<(usize, Vec<Fixed>)>;

/// A state with known values.
#[derive(Clone)]
struct Place {
    class: usize,
    /// How many tasks wait at each point. The class only says so up to two.
    waits: Vec<u32>,
    cells: Vec<Fixed>,
    /// The works in the background that haven't arrived, by where a task waits for them, and the cells when each was started: it has the
    /// values of then.
    works: Works,
    parent: Option<usize>,
    step: Planned,
    depth: usize,
    /// The cells may be others in a run.
    is_guess: bool,
    /// They are others.
    is_wrong: bool,
}

/// Something that a run showed: what the cells are after a step for which the model can only guess.
struct Learned {
    before: Vec<Fixed>,
    works: Works,
    does: String,
    expected: Vec<Fixed>,
    real: Vec<Fixed>,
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
    seen: HashSet<(usize, Vec<u32>, Vec<Fixed>, Works)>,
    /// Where to look next: the cheapest first, then the oldest.
    queue: BinaryHeap<Reverse<(usize, usize)>>,
}

impl Trip<'_> {
    /// The cells that a step to a place starts with. Nothing if that is the first step.
    fn cells_before(&self, place: &Place) -> Vec<Fixed> {
        let parent = place.parent.map(|parent| self.places[parent].cells.clone());
        parent.unwrap_or_default()
    }

    /// The works that a step to a place starts with.
    fn works_before(&self, place: &Place) -> Works {
        let parent = place.parent.map(|parent| self.places[parent].works.clone());
        parent.unwrap_or_default()
    }

    /// Looks at a place later.
    fn add(&mut self, place: Place) {
        let Some(left) = self.distances[place.class] else {
            return;
        };
        let id = self.places.len();
        self.queue.push(Reverse((place.depth + left * TURN, id)));
        self.places.push(place);
    }

    fn state(place: &Place) -> (usize, Vec<u32>, Vec<Fixed>, Works) {
        let (waits, cells) = (place.waits.clone(), place.cells.clone());
        (place.class, waits, cells, place.works.clone())
    }

    /// The places on the way to one, and that one.
    fn way_to(&self, at: usize) -> Vec<usize> {
        let way = std::iter::successors(Some(at), |at| self.places[*at].parent);
        let mut way: Vec<usize> = way.collect();
        way.reverse();
        way
    }

    /// Whether the cells are others in a run, here or on the way.
    fn is_wrong(&self, at: usize) -> bool {
        let mut way = std::iter::successors(Some(at), |at| self.places[*at].parent);
        way.any(|at| self.places[at].is_wrong)
    }

    /// Nothing leads through this place. Another way to the places behind it may do.
    fn forget(&mut self, at: usize) {
        self.places[at].is_wrong = true;
        for behind in at..self.places.len() {
            if self.is_wrong(behind) {
                self.seen.remove(&Self::state(&self.places[behind]));
            }
        }
    }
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
    pub(super) queries: usize,
    /// How many there may be.
    pub(super) most_queries: usize,
    /// How much work there may be in the end, as [`Walk::work`] counts it.
    pub(super) most_work: u64,
    runs: usize,
    /// How many runs only showed what the cells are after a step.
    looks: usize,
    /// How many there may be.
    most_looks: usize,
    learned: Vec<Learned>,
    /// Turns after which the model can only guess what some of the cells are.
    guesses: Vec<bool>,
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
            if let CellKind::Context(context) = cell.kind
                && !program.is_direction(context)
            {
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
            most_queries: MOST_QUERIES,
            most_work: u64::MAX,
            runs: 0,
            looks: 0,
            most_looks: MOST_LOOKS,
            learned: Vec::new(),
            guesses: Vec::new(),
            problem: None,
        };
        for turn in 0..walk.explored.turns.all.len() {
            let is_guess = walk.look_at(turn);
            // The model doesn't say what a work was given when it was started.
            walk.guesses.push(is_guess || walk.work_of(turn).is_some());
        }
        walk
    }

    /// How much work the solver has had until now, in steps. To be asked at all is some, too: it reads all facts.
    pub(super) fn work(&self) -> u64 {
        let solver = &self.explored.turns.case.machine.g.cx.solver;
        solver.steps_taken() + (self.queries * solver.facts().len()) as u64 * STEPS_FOR_A_FACT
    }

    fn is_over(&self) -> bool {
        self.queries > self.most_queries || self.work() > self.most_work
    }

    /// The solver has to know the shapes of all values before it is asked for some. Whether it can only guess the cells after the turn.
    fn look_at(&mut self, turn: usize) -> bool {
        let mut is_guess = false;
        for value in self.after(turn) {
            let m = self.explored.m();
            m.look_into(&value, DEEPEST);
            is_guess |= m.is_guess(&value);
        }
        let turn = &self.explored.turns.all[turn];
        let mut outside = turn.inputs.clone();
        for done in &turn.acts {
            if let Act::Call(call) = &done.act {
                outside.push(call.answer.clone());
            }
        }
        let m = self.explored.m();
        for given in outside {
            if let Some(value) = seen(m, &given.path) {
                m.look_into(&value, DEEPEST);
            }
        }
        is_guess
    }

    /// Looks for the shortest run that gets to one of these places.
    pub fn reach(&mut self, spots: &[Spot]) -> Result<Found, Lost> {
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
        order.truncate(MOST_SPOTS);
        let (most_queries, most_looks) = (self.most_queries, self.most_looks);
        let most_work = self.most_work;
        for (done, (least, index)) in order.iter().enumerate() {
            let limit = best.as_ref().map(|(cost, _)| *cost);
            if limit.is_some_and(|limit| limit <= least * TURN) {
                break;
            }
            // Many can't be reached at all, and looking for one of those only ends when nothing is left. So each gets a share.
            let left = order.len() - done;
            let share = |used: usize, most: usize| used + most.saturating_sub(used).div_ceil(left);
            self.most_queries = share(self.queries, most_queries);
            self.most_looks = share(self.looks, most_looks);
            let work = self.work();
            self.most_work = work + most_work.saturating_sub(work).div_ceil(left as u64);
            if let Some(better) = self.to(*index, &spots[*index], limit) {
                best = Some(better);
            }
        }
        (self.most_queries, self.most_looks) = (most_queries, most_looks);
        self.most_work = most_work;
        match best {
            Some((_, found)) => Ok(found),
            None => Err(match self.problem.take() {
                Some(problem) => Lost::Untried(problem),
                None => Lost::Nowhere,
            }),
        }
    }

    fn only(&self, class: usize) -> Vec<bool> {
        (0..self.explored.classes.len())
            .map(|c| c == class)
            .collect()
    }

    /// Looks for a run to one place that costs less than the limit. Also gives what it costs.
    fn to(&mut self, index: usize, spot: &Spot, limit: Option<usize>) -> Option<(usize, Found)> {
        let mut there = vec![
            self.explored
                .is_in(&self.explored.classes[spot.class].options),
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
            let is_state = self.check.is_some() && spot.turn.is_none();
            let shortcut = is_state.then(|| self.shortcut(&goal, &world)).flatten();
            for world in shortcut.iter().chain([&world]) {
                let mut trip = Trip {
                    spot,
                    world,
                    goal: &goal,
                    distances: self.explored.distances(&self.only(spot.class)),
                    places: Vec::new(),
                    seen: HashSet::new(),
                    queue: BinaryHeap::new(),
                };
                if let Some(found) = self.go(index, &mut trip, limit) {
                    return Some(found);
                }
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
    pub(super) fn only_planned(&self, turn: usize) -> Vec<Formula> {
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
            if self.is_over() || self.runs > MOST_RUNS {
                return None;
            }
            if trip.is_wrong(at) {
                continue;
            }
            let place = &trip.places[at];
            let state = Trip::state(place);
            let cost = place.depth + usize::from(trip.spot.turn.is_some()) * TURN;
            // Whoever got there first took the best way.
            if limit.is_some_and(|limit| cost >= limit) || !trip.seen.insert(state) {
                continue;
            }
            if trip.places[at].is_guess
                && self.looks < self.most_looks
                && !self.look_ahead(trip, at)
            {
                continue;
            }
            if trip.places[at].class == trip.spot.class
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
        let works = from.map_or_else(Vec::new, |at| trip.places[at].works.clone());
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
            if trip.distances[edge.to].is_none() {
                continue;
            }
            let before = &waits;
            let Some(waits) = self
                .explored
                .really_waiting(before, edge.turn, edge.outcome)
            else {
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
            let at_once = step.calls.iter().filter(|call| call.is_early).count();
            let depth = depth + TURN + at_once * AT_ONCE;
            let mut works = works.clone();
            self.count_works(&mut works, before, &waits, &edge, &step.cells);
            let place = Place {
                class: edge.to,
                waits,
                works,
                cells: step.cells.clone(),
                parent: from,
                step,
                depth,
                is_guess: self.guesses[edge.turn],
                is_wrong: false,
            };
            let place = self.as_learned(trip, place);
            trip.add(place);
        }
    }

    /// Where a task waits for the work that arrives in a turn.
    fn work_of(&self, turn: usize) -> Option<usize> {
        let Cause::GoOn(point) = self.explored.turns.all[turn].cause else {
            return None;
        };
        let log = self.explored.turns.follow.0.borrow();
        (log.points[point].waits == Waits::Work).then_some(point)
    }

    /// Which works are on their way after a turn. The one that was started first arrives first.
    fn count_works(
        &self,
        works: &mut Works,
        before: &[u32],
        after: &[u32],
        edge: &Edge,
        cells: &[Fixed],
    ) {
        let arrives = self.work_of(edge.turn);
        let log = self.explored.turns.follow.0.borrow();
        for (point, (before, after)) in before.iter().zip(after).enumerate() {
            if log.points[point].waits != Waits::Work {
                continue;
            }
            let mut left = *before;
            if arrives == Some(point) {
                let first = works.iter().position(|(of, _)| *of == point);
                first.map(|first| works.remove(first));
                left = left.saturating_sub(1);
            }
            for _ in *after..left {
                let first = works.iter().position(|(of, _)| *of == point);
                first.map(|first| works.remove(first));
            }
            for _ in left..*after {
                works.push((point, cells.to_vec()));
            }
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
        if self.is_over() || !self.can_be_tried(turn) {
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
    fn arrive(&mut self, index: usize, trip: &mut Trip<'_>, at: usize) -> Option<Found> {
        let spot = trip.spot;
        let way = trip.way_to(at);
        let mut plan: Vec<Planned> = way.iter().map(|at| trip.places[*at].step.clone()).collect();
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
        let steps = plan.len();
        let (done, mut states) = self.run(trip, &way, plan)?;
        states.truncate(steps);
        let cause = done.steps[steps - 1].first();
        let after = spot.turn.and_then(|_| states.pop());
        let before = states.pop().unwrap_or_default();
        let mut pins = self.pins(&before);
        pins.extend(trip.world.pins.iter().cloned());
        pins.extend(chosen);
        // The numbers of a run are rounded, and the model may be wrong. Is it still what was looked for?
        let options = &self.explored.classes[spot.class].options;
        let mut place = vec![self.explored.is_in(options)];
        place.extend(self.in_turn(spot));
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
            is_so
                .then_some(())
                .ok_or_else(|| Some("rounding decides it".into()))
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

    /// Runs a plan, and one more turn if that is what is wrong with the place. Also gives the cells after each step.
    ///
    /// The model may know less about the cells after a step than the program does: the items of a list that got another one, or a product. If
    /// they are others than expected, the search goes on from what they are.
    fn run(
        &mut self,
        trip: &mut Trip<'_>,
        way: &[usize],
        mut plan: Vec<Planned>,
    ) -> Option<(Done, Vec<Vec<Fixed>>)> {
        let steps = plan.len();
        loop {
            if let (Some(next), Some(last)) = (&trip.spot.next, plan.last()) {
                let next = self.next_step(trip.world, &last.cells, next);
                plan.extend(next);
            }
            self.runs += 1;
            let done = self.stage.run(&trip.world.given, &plan);
            let states: Vec<_> = done
                .states
                .iter()
                .map(|state| self.all_cells(state))
                .collect();
            let pairs = states.iter().zip(&plan);
            let is_other = |(real, step): (&Vec<Fixed>, &Planned)| {
                !real
                    .iter()
                    .zip(&step.cells)
                    .all(|(real, cell)| real.is_near(cell))
            };
            let other = pairs.map(is_other).position(|is_other| is_other);
            let step = match (other, &done.failed) {
                (Some(step), _)
                    if step < way.len() && self.correct(trip, way[step], &states[step]) =>
                {
                    return None;
                }
                (Some(step), _) if (way.len()..steps).contains(&step) && self.runs <= MOST_RUNS => {
                    plan.truncate(steps);
                    plan[step].cells.clone_from(&states[step]);
                    if trip.spot.next.is_some() {
                        continue;
                    }
                    return Some((done, states));
                }
                (None, None) => return Some((done, states)),
                (None, Some(Failed::Untried(what))) => {
                    self.problem.get_or_insert_with(|| what.clone());
                    return None;
                }
                (Some(step), _) | (None, &Some(Failed::Else(step))) => step,
            };
            self.problem.get_or_insert_with(|| {
                format!("the program does something else than expected in step {step}")
            });
            return None;
        }
    }

    /// Runs the way to a place where the model can only guess what the cells are, unless that is known by now. Says whether it was right.
    fn look_ahead(&mut self, trip: &mut Trip<'_>, at: usize) -> bool {
        let real = match self.learned(trip, &trip.places[at]) {
            Some(real) => real,
            None => {
                self.looks += 1;
                let way = trip.way_to(at);
                let plan = way.iter().map(|at| trip.places[*at].step.clone());
                let plan: Vec<Planned> = plan.collect();
                let done = self.stage.run(&trip.world.given, &plan);
                let Some(real) = done.states.get(way.len() - 1) else {
                    // It is said why when it is the way to the goal.
                    return true;
                };
                self.all_cells(real)
            }
        };
        let expected = &trip.places[at].cells;
        if real.iter().zip(expected).all(|(a, b)| a.is_near(b)) {
            self.learn(trip, at, expected.clone());
            return true;
        }
        if !self.correct(trip, at, &real) {
            trip.forget(at);
        }
        false
    }

    fn learn(&mut self, trip: &Trip<'_>, at: usize, real: Vec<Fixed>) {
        let place = &trip.places[at];
        if self.learned(trip, place).is_none() {
            self.learned.push(Learned {
                before: trip.cells_before(place),
                works: trip.works_before(place),
                does: format!("{:?}", place.step.does),
                expected: place.cells.clone(),
                real,
            });
        }
    }

    /// The cells at a place are others than expected. Adds another place with what they really are, if the graph has it.
    fn correct(&mut self, trip: &mut Trip<'_>, at: usize, real: &[Fixed]) -> bool {
        let old = trip.places[at].clone();
        let pairs = old.cells.iter().zip(real);
        // Some can't be told, such as those of a component of which there are two.
        let real = pairs.map(|(cell, real)| match real {
            Fixed::Other => cell.clone(),
            real => real.clone(),
        });
        let real: Vec<Fixed> = real.collect();
        let Some(place) = self.really(trip, &old, real.clone()) else {
            return false;
        };
        self.learn(trip, at, real);
        trip.forget(at);
        trip.add(place);
        true
    }

    /// The same place with other cells, if the graph has it.
    fn really(&mut self, trip: &Trip<'_>, place: &Place, cells: Vec<Fixed>) -> Option<Place> {
        let mut facts = self.pins(&cells);
        facts.extend(trip.world.pins.iter().cloned());
        let model = self.explored.model_of(facts)?;
        let options = self.explored.aspects.iter().map(|aspect| {
            let found = aspect.before.iter().position(|when| model.holds(when));
            found.map_or(u8::MAX, |option| option as u8)
        });
        let options: Vec<u8> = options.collect();
        let old = &self.explored.classes[place.class];
        let class = self.explored.classes.iter().position(|class| {
            class.options == options && class.waits == old.waits && class.is_new == old.is_new
        })?;
        trip.distances[class]?;
        let step = Planned {
            cells: cells.clone(),
            ..place.step.clone()
        };
        let mut works = place.works.clone();
        for (_, given) in &mut works {
            if *given == place.cells {
                given.clone_from(&cells);
            }
        }
        Some(Place {
            class,
            cells,
            works,
            step,
            is_guess: false,
            ..place.clone()
        })
    }

    /// The cells at a place, if a run has shown them.
    fn learned(&self, trip: &Trip<'_>, place: &Place) -> Option<Vec<Fixed>> {
        if self.learned.is_empty() {
            return None;
        }
        let before = trip.cells_before(place);
        let works = trip.works_before(place);
        let does = format!("{:?}", place.step.does);
        let known = self.learned.iter().find(|known| {
            known.expected == place.cells
                && known.before == before
                && known.works == works
                && known.does == does
        });
        known.map(|known| known.real.clone())
    }

    /// The place with the cells that an earlier run showed, if there was one.
    fn as_learned(&mut self, trip: &Trip<'_>, place: Place) -> Place {
        let real = self.learned(trip, &place);
        real.and_then(|real| self.really(trip, &place, real))
            .unwrap_or(place)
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
