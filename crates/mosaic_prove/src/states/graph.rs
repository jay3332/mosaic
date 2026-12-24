//! Which classes of states there are, and how one leads to another.

use std::collections::{HashMap, HashSet, VecDeque};

use mosaic_base::Span;
use mosaic_ir::Code;
use mosaic_solver::{Formula, Model, Outcome};

use super::aspects::{Aspect, Detail, aspects_of};
use super::follow::{Act, PointId, RootCode, RootId};
use super::turns::{Cause, Turn, Turns};
use crate::answer::{Reason, Why};
use crate::exec::{IssueKind, Machine, Waits};
use crate::math::is_false;
use crate::prove::Case;
use crate::value::same_formula;

/// The most classes that are looked at.
const MOST_CLASSES: usize = 4096;

/// Where [`Explored::first`] comes from.
pub(super) const NOWHERE: usize = usize::MAX;

/// The most outcomes of one turn in one class.
const MOST_OUTCOMES: usize = 256;

/// The most reasons for not knowing everything.
const MOST_REASONS: usize = 4;

/// States that have the same options, and in which as many tasks wait at each point.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Class {
    /// The option of every aspect.
    pub options: Vec<u8>,
    /// How many tasks wait at each point. 2 stands for more than one.
    pub waits: Vec<u8>,
    /// The first `mount` hasn't run yet.
    pub is_new: bool,
}

/// How a turn can end.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Outcome_ {
    /// The options afterwards.
    pub options: Vec<u8>,
    /// Which of the acts that matter for waiting were done.
    pub acts: Vec<bool>,
}

/// A turn that leads from one class to another.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Edge {
    pub from: usize,
    pub turn: usize,
    pub to: usize,
    pub outcome: usize,
}

/// All that a component can do.
pub(crate) struct Explored<'p> {
    pub(super) turns: Turns<'p>,
    pub(super) aspects: Vec<Aspect>,
    /// For each turn, the condition of every option of every aspect afterwards.
    pub(super) after: Vec<Vec<Vec<Formula>>>,
    pub(super) classes: Vec<Class>,
    /// The classes after the first turn.
    pub(super) starts: Vec<usize>,
    /// How the first turn leads there, from nowhere.
    pub(super) first: Vec<Edge>,
    pub(super) edges: Vec<Edge>,
    /// What can come out of a turn in states with some options.
    pub(super) outcomes: Vec<Outcome_>,
    /// For each edge out of a class.
    pub(super) out: Vec<Vec<usize>>,
    /// Why there may be more than that.
    pub(super) open: Vec<Reason>,
    /// For each class, whether code of the view can stop the program in one of its states.
    pub(super) may_stop: Vec<bool>,
    /// Steps of all proofs so far.
    pub(super) proof_steps: usize,
    /// Outcomes by options and turn.
    known: HashMap<(Vec<u8>, usize), Vec<usize>>,
    /// The solver gave up somewhere.
    is_too_hard: bool,
}

/// There are too many classes.
struct TooMany;

impl<'p> Explored<'p> {
    /// Looks at everything that a component can do. `case` makes the component with inputs that meet the givens, and if it is told so with a
    /// view whose code may stop the program.
    pub(super) fn new(case: &dyn Fn(bool) -> Case<'p>, givens: &[Code], statements: &[&Code]) -> Self {
        let mut last = None;
        for detail in Detail::FROM_MOST {
            let mut explored = Self::unexplored(case(false), givens, statements, detail);
            match explored.explore() {
                Ok(()) => {
                    explored.may_stop = vec![false; explored.classes.len()];
                    if !explored.m().scene.stops.iter().all(is_false) {
                        let mut other = case(true);
                        explored.look_at_stops(&mut other.machine, &other.scope);
                    }
                    return explored;
                }
                Err(TooMany) => last = Some(explored),
            }
        }
        let mut explored = last.expect("at least one try");
        explored.may_stop = vec![true; explored.classes.len()];
        let span = explored.turns.case.machine.program.comps
            [explored.turns.case.scope.instance().comp]
            .span;
        explored.open.insert(
            0,
            Reason {
                span,
                why: Why::Loose(format!("a component with more than {MOST_CLASSES} states")),
            },
        );
        explored
    }

    fn unexplored(
        case: Case<'p>,
        givens: &[Code],
        statements: &[&Code],
        detail: Detail,
    ) -> Self {
        let mut turns = Turns::new(case, givens);
        let scope = turns.case.scope.clone();
        let m = &mut turns.case.machine;
        m.reset_steps();
        let aspects = aspects_of(m, &scope, statements, detail);
        let mut after = Vec::new();
        for turn in &turns.all {
            let m = &mut turns.case.machine;
            m.reset_steps();
            let conditions = aspects.iter().map(|aspect| {
                let mut all = aspect.at(m, &scope, &turn.after);
                for (after, before) in all.iter_mut().zip(&aspect.before) {
                    if !same_formula(after, before) {
                        *after = m.short_name(after);
                    }
                }
                all
            });
            after.push(conditions.collect());
        }
        for turn in &mut turns.all {
            let m = &mut turns.case.machine;
            for formula in [&mut turn.when, &mut turn.given, &mut turn.stops] {
                *formula = m.short_name(formula);
            }
            for done in &mut turn.acts {
                done.when = m.short_name(&done.when);
            }
        }
        Self {
            turns,
            aspects,
            after,
            classes: Vec::new(),
            starts: Vec::new(),
            first: Vec::new(),
            edges: Vec::new(),
            outcomes: Vec::new(),
            out: Vec::new(),
            open: Vec::new(),
            may_stop: Vec::new(),
            proof_steps: 0,
            known: HashMap::new(),
            is_too_hard: false,
        }
    }

    pub(super) fn m(&mut self) -> &mut Machine<'p> {
        &mut self.turns.case.machine
    }

    /// The condition that a state before a turn has these options.
    pub(super) fn is_in(&self, options: &[u8]) -> Formula {
        let each = self.aspects.iter().zip(options);
        Formula::and(each.map(|(aspect, option)| aspect.before[usize::from(*option)].clone()))
    }

    /// The condition that a turn has an outcome.
    pub(super) fn has_outcome(&self, turn: usize, outcome: &Outcome_) -> Formula {
        let options = self.after[turn].iter().zip(&outcome.options);
        let options = options.map(|(after, option)| after[usize::from(*option)].clone());
        let acts = self.waiting_acts(turn).into_iter().zip(&outcome.acts);
        let acts = acts.map(|(index, done)| {
            let when = &self.turns.all[turn].acts[index].when;
            if *done { when.clone() } else { !when }
        });
        Formula::and(options.chain(acts))
    }

    /// The acts of a turn that say who waits, by position.
    fn waiting_acts(&self, turn: usize) -> Vec<usize> {
        let acts = self.turns.all[turn].acts.iter().enumerate();
        let matter = acts.filter(|(_, done)| match done.act {
            Act::Wait(point) | Act::Join(point) => self.is_counted(point),
            Act::Cancel(_) => true,
            _ => false,
        });
        matter.map(|(index, _)| index).collect()
    }

    /// Whether it is known how many tasks wait at a point.
    pub(super) fn is_counted(&self, point: PointId) -> bool {
        let log = self.turns.follow.0.borrow();
        !log.roots[log.points[point].root].is_inside
    }

    fn explore(&mut self) -> Result<(), TooMany> {
        let points = self.turns.follow.0.borrow().points.len();
        self.look_at_open_parts();
        let mut ids: HashMap<Class, usize> = HashMap::new();
        let mut queue = VecDeque::new();
        let start = Class {
            options: Vec::new(),
            waits: vec![0; points],
            is_new: true,
        };
        for turn in 0..self.turns.all.len() {
            if self.turns.all[turn].cause == Cause::Start {
                for (outcome, class) in self.next(&start, turn) {
                    let id = self.add(class, &mut ids, &mut queue)?;
                    if !self.starts.contains(&id) {
                        self.starts.push(id);
                    }
                    self.first.push(Edge {
                        from: NOWHERE,
                        turn,
                        to: id,
                        outcome,
                    });
                }
            }
        }
        while let Some(from) = queue.pop_front() {
            for turn in 0..self.turns.all.len() {
                let class = self.classes[from].clone();
                if !self.may_happen(&class, turn) {
                    continue;
                }
                for (outcome, next) in self.next(&class, turn) {
                    let to = self.add(next, &mut ids, &mut queue)?;
                    self.out[from].push(self.edges.len());
                    self.edges.push(Edge {
                        from,
                        turn,
                        to,
                        outcome,
                    });
                }
            }
        }
        if self.is_too_hard {
            self.leave_open(Span::default(), Why::TooHard);
        }
        Ok(())
    }

    fn add(
        &mut self,
        class: Class,
        ids: &mut HashMap<Class, usize>,
        queue: &mut VecDeque<usize>,
    ) -> Result<usize, TooMany> {
        if let Some(id) = ids.get(&class) {
            return Ok(*id);
        }
        if self.classes.len() == MOST_CLASSES {
            return Err(TooMany);
        }
        let id = self.classes.len();
        ids.insert(class.clone(), id);
        self.classes.push(class);
        self.out.push(Vec::new());
        queue.push_back(id);
        Ok(id)
    }

    /// Whether the time for a turn can have come, apart from what the cells say.
    pub(super) fn may_happen(&self, class: &Class, turn: usize) -> bool {
        match self.turns.all[turn].cause {
            Cause::Start => false,
            Cause::Mount => class.is_new && self.turns.has_mount,
            // Nothing has been painted before `mount`.
            Cause::Event(..) => !class.is_new || !self.turns.has_mount,
            Cause::GoOn(point) => !self.is_counted(point) || class.waits[point] > 0,
            Cause::Appear | Cause::Answer | Cause::Outside => true,
        }
    }

    /// What a turn makes of a class, with the number of the outcome.
    fn next(&mut self, class: &Class, turn: usize) -> Vec<(usize, Class)> {
        let mut all = Vec::new();
        let mut seen = HashSet::new();
        for id in self.outcomes_of(&class.options, turn) {
            let outcome = self.outcomes[id].clone();
            for waits in self.waits_after(&class.waits, turn, &outcome) {
                let next = Class {
                    options: outcome.options.clone(),
                    waits,
                    is_new: match self.turns.all[turn].cause {
                        Cause::Start => self.turns.has_mount,
                        Cause::Mount => false,
                        _ => class.is_new,
                    },
                };
                if seen.insert((id, next.clone())) {
                    all.push((id, next));
                }
            }
        }
        all
    }

    /// Everything that can come out of a turn in states with these options.
    pub(super) fn outcomes_of(&mut self, options: &[u8], turn: usize) -> Vec<usize> {
        let key = (options.to_vec(), turn);
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let is_start = self.turns.all[turn].cause == Cause::Start;
        let mut known = self.happens(turn);
        if !is_start {
            known.push(self.is_in(options));
        }
        let mut found: Vec<Outcome_> = Vec::new();
        let acts = self.waiting_acts(turn);
        let solver = &mut self.m().g.cx.solver;
        solver.push();
        for fact in known {
            solver.assert(fact);
        }
        self.look_at_issues(turn);
        loop {
            let model = match self.m().g.cx.solver.check() {
                Outcome::Sat(model) => model,
                Outcome::Unsat(_) => break,
                Outcome::Unknown(_) => {
                    self.is_too_hard = true;
                    break;
                }
            };
            if found.len() == MOST_OUTCOMES {
                self.is_too_hard = true;
                break;
            }
            let Some(outcome) = self.outcome_in(&model, turn, &acts, options) else {
                self.is_too_hard = true;
                break;
            };
            let other = !self.has_outcome(turn, &outcome);
            found.push(outcome);
            if is_false(&other) {
                break;
            }
            self.m().g.cx.solver.assert(other);
        }
        self.m().g.cx.solver.pop();
        let mut ids = Vec::new();
        for outcome in found {
            let old = self.outcomes.iter().position(|o| *o == outcome);
            ids.push(old.unwrap_or_else(|| {
                self.outcomes.push(outcome);
                self.outcomes.len() - 1
            }));
        }
        self.known.insert(key, ids.clone());
        ids
    }

    /// What holds when a turn happens and ends.
    pub(super) fn happens(&self, turn: usize) -> Vec<Formula> {
        let Turn {
            when, given, stops, ..
        } = &self.turns.all[turn];
        vec![when.clone(), given.clone(), !stops]
    }

    /// The outcome that a model describes. `None` if it has a value that is none of the options.
    fn outcome_in(
        &self,
        model: &Model,
        turn: usize,
        acts: &[usize],
        before: &[u8],
    ) -> Option<Outcome_> {
        let mut options = Vec::new();
        for (index, after) in self.after[turn].iter().enumerate() {
            let same = before.get(index).map(|b| usize::from(*b)).filter(|b| {
                // Nothing has changed, so there is no need to look.
                same_formula(&after[*b], &self.aspects[index].before[*b])
            });
            let found = same.or_else(|| after.iter().position(|when| model.holds(when)));
            options.push(found? as u8);
        }
        let done = |index: &usize| model.holds(&self.turns.all[turn].acts[*index].when);
        Some(Outcome_ {
            options,
            acts: acts.iter().map(done).collect(),
        })
    }

    /// Who may wait after a turn.
    fn waits_after(&mut self, before: &[u8], turn: usize, outcome: &Outcome_) -> Vec<Vec<u8>> {
        let mut all = vec![before.to_vec()];
        if let Cause::GoOn(point) = self.turns.all[turn].cause
            && self.is_counted(point)
        {
            all = one_less(all, point);
        }
        let acts = self.waiting_acts(turn);
        for (index, done) in acts.into_iter().zip(&outcome.acts) {
            if !done {
                continue;
            }
            let Done_ { act, span } = self.done(turn, index);
            match act {
                Act::Wait(point) => {
                    for waits in &mut all {
                        waits[point] = (waits[point] + 1).min(2);
                    }
                }
                Act::Join(point) => {
                    all.retain(|waits| waits[point] > 0);
                    if all.iter().any(|waits| waits[point] > 1) {
                        // All of them may go on in this turn.
                        let what = "several tasks that wait for others at the same place";
                        self.leave_open(span, Why::Outside(what.into()));
                    }
                    all = one_less(all, point);
                }
                Act::Cancel(root) => all = self.cancelled(all, root),
                _ => {}
            }
        }
        all.sort();
        all.dedup();
        all
    }

    /// How many tasks wait at each point after a turn, given how many did before. `None` if that depends on something else.
    pub(super) fn really_waiting(&self, before: &[u32], turn: usize, outcome: usize) -> Option<Vec<u32>> {
        let mut waits = before.to_vec();
        if let Cause::GoOn(point) = self.turns.all[turn].cause
            && self.is_counted(point)
        {
            waits[point] = waits[point].checked_sub(1)?;
        }
        let acts = self.waiting_acts(turn);
        for (index, done) in acts.into_iter().zip(&self.outcomes[outcome].acts) {
            if !done {
                continue;
            }
            match self.turns.all[turn].acts[index].act {
                Act::Wait(point) => waits[point] += 1,
                Act::Join(point) if waits[point] == 1 => waits[point] = 0,
                Act::Join(_) => return None,
                Act::Cancel(root) => {
                    let log = self.turns.follow.0.borrow();
                    for (point, count) in waits.iter_mut().enumerate() {
                        if log.points[point].root != root {
                            continue;
                        }
                        if *count > 0 && log.points[point].waits == Waits::Tasks {
                            // Whose tasks these are isn't known.
                            return None;
                        }
                        *count = 0;
                    }
                }
                _ => {}
            }
        }
        Some(waits)
    }

    fn done(&self, turn: usize, index: usize) -> Done_ {
        let done = &self.turns.all[turn].acts[index];
        Done_ {
            act: done.act.clone(),
            span: done.span,
        }
    }

    /// Who may wait after the tasks of some code are cancelled, with the tasks that they wait for.
    fn cancelled(&self, all: Vec<Vec<u8>>, root: RootId) -> Vec<Vec<u8>> {
        let log = self.turns.follow.0.borrow();
        let mut out = Vec::new();
        for waits in all {
            let mut left = waits.clone();
            let mut waited_for_tasks = false;
            for (point, count) in left.iter_mut().enumerate() {
                if log.points[point].root == root {
                    waited_for_tasks |= *count > 0 && log.points[point].waits == Waits::Tasks;
                    *count = 0;
                }
            }
            let mut each = vec![left];
            if waited_for_tasks {
                for point in 0..waits.len() {
                    let code = log.roots[log.points[point].root].code;
                    if matches!(code, RootCode::Func(_)) {
                        // Whose tasks these are isn't known.
                        let fewer = each.iter().filter(|w| w[point] > 0);
                        let fewer: Vec<Vec<u8>> = fewer
                            .flat_map(|w| {
                                (0..w[point]).map(|count| {
                                    let mut w = w.clone();
                                    w[point] = count;
                                    w
                                })
                            })
                            .collect();
                        each.extend(fewer);
                    }
                }
            }
            out.extend(each);
        }
        out
    }

    fn leave_open(&mut self, span: Span, why: Why) {
        let is_known = self
            .open
            .iter()
            .any(|old| old.span == span && old.why == why);
        if !is_known && self.open.len() < MOST_REASONS {
            self.open.push(Reason { span, why });
        }
    }

    /// Parts of the view that aren't looked into.
    fn look_at_open_parts(&mut self) {
        for issue in self.turns.outside.clone() {
            let goal = !&issue.when;
            if !self.m().g.cx.prove(&goal).is_unsat()
                && let IssueKind::Outside(what) = issue.kind
            {
                self.leave_open(issue.span, Why::Outside(what));
            }
        }
    }

    /// Looks for something in a turn that the model doesn't follow, while the solver knows when it happens.
    fn look_at_issues(&mut self, turn: usize) {
        let issues = self.turns.all[turn].outside.clone();
        for issue in issues {
            if self.open.len() == MOST_REASONS {
                return;
            }
            let solver = &mut self.m().g.cx.solver;
            if !solver.prove(&!&issue.when).is_unsat()
                && let IssueKind::Outside(what) = issue.kind
            {
                self.leave_open(issue.span, Why::Outside(what));
            }
        }
    }

    /// The classes that can lead to one of these.
    pub(super) fn leading_to(&self, goal: &[bool]) -> Vec<bool> {
        let mut leads = goal.to_vec();
        let mut into: Vec<Vec<usize>> = vec![Vec::new(); self.classes.len()];
        for edge in &self.edges {
            into[edge.to].push(edge.from);
        }
        let mut queue: Vec<usize> = (0..leads.len()).filter(|c| leads[*c]).collect();
        while let Some(class) = queue.pop() {
            for from in &into[class] {
                if !std::mem::replace(&mut leads[*from], true) {
                    queue.push(*from);
                }
            }
        }
        leads
    }

    /// How many turns it takes at least from each class to one of these.
    pub(super) fn distances(&self, goal: &[bool]) -> Vec<Option<usize>> {
        let mut into: Vec<Vec<usize>> = vec![Vec::new(); self.classes.len()];
        for edge in &self.edges {
            into[edge.to].push(edge.from);
        }
        let mut distances: Vec<Option<usize>> = goal.iter().map(|g| g.then_some(0)).collect();
        let mut queue: VecDeque<usize> = (0..goal.len()).filter(|c| goal[*c]).collect();
        while let Some(class) = queue.pop_front() {
            let next = distances[class].map(|d| d + 1);
            for from in &into[class] {
                if distances[*from].is_none() {
                    distances[*from] = next;
                    queue.push_back(*from);
                }
            }
        }
        distances
    }

    /// Holds in every state that the component can be in, for the state before a turn.
    pub(super) fn is_reachable(&self) -> Formula {
        let mut options: Vec<&Vec<u8>> = self.classes.iter().map(|c| &c.options).collect();
        options.sort();
        options.dedup();
        Formula::or(options.into_iter().map(|options| self.is_in(options)))
    }
}

struct Done_ {
    act: Act,
    span: Span,
}

/// One task goes on that waited at a point.
fn one_less(all: Vec<Vec<u8>>, point: PointId) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for mut waits in all {
        match waits[point] {
            0 => {}
            1 => {
                waits[point] = 0;
                out.push(waits);
            }
            _ => {
                // There were two, or more.
                out.push(waits.clone());
                waits[point] = 1;
                out.push(waits);
            }
        }
    }
    out
}
