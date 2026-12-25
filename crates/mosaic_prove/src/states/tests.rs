//! Does the graph have everything that a program does? Random programs run with random events and answers, and every step has to be there.

mod generate;
mod programs;

#[path = "../../tests/flow/mod.rs"]
mod flow;

use std::collections::BTreeSet;

use mosaic_ir::{CompId, Program};
use mosaic_solver::Formula;

use super::Explored;
use super::decide::Spot;
use super::follow::Act;
use super::graph::Edge;
use super::plan::{World, is_clock, seen};
use super::stage::random::{By, Called, Random, Seen};
use super::stage::view_named;
use super::turns::Cause;
use super::values::Fixed;
use super::walk::{Lost, Walk};
use crate::exec::Waits;
use crate::prove::Prover;
use crate::value::same_formula;

/// How many random programs to look at: `MOSAIC_PROVE_SEEDS`, or a number that doesn't take long.
fn seeds(usual: u64) -> u64 {
    let seeds = std::env::var("MOSAIC_PROVE_SEEDS").ok();
    seeds.and_then(|s| s.parse().ok()).unwrap_or(usual)
}

fn explore<'p>(prover: &Prover<'p>, program: &Program, comp: CompId) -> Explored<'p> {
    let spec = program.comps[comp].specs.first();
    let givens = spec.map_or(&[][..], |spec| &spec.givens);
    let statements: Vec<_> = spec.iter().flat_map(|spec| &spec.asserts).collect();
    prover.explore(comp, givens, &statements)
}

/// The classes that a run can be in.
struct Follower<'w, 'a, 'p> {
    walk: &'w mut Walk<'a, 'p>,
    world: &'w World,
    at: BTreeSet<usize>,
    cells: Vec<Fixed>,
}

impl Follower<'_, '_, '_> {
    /// Goes along with a step. Whether the graph has it.
    fn step(&mut self, step: &Seen) -> bool {
        let last = step.shown.len();
        // Several turns can follow each other in one step. The cells were these after each of them.
        let mut reached = vec![BTreeSet::new(); last + 1];
        reached[0].clone_from(&self.at);
        let is_silent = last == 1 && step.shown[0] == self.cells && step.calls.is_empty();
        if is_silent && !matches!(step.by, By::Start) {
            reached[1].clone_from(&self.at);
        }
        // The cells may stay the same in several turns.
        let is_repeated = self.may_be_repeated(&step.by);
        for from in 0..last {
            if reached[from].is_empty() && !matches!(step.by, By::Start) {
                continue;
            }
            let before = match from {
                0 => self.cells.clone(),
                _ => step.shown[from - 1].clone(),
            };
            for to in from + 1..=last {
                let is_whole = from == 0 && to == last && !is_repeated;
                let calls = is_whole.then_some(&step.calls[..]);
                let next = self.turns(
                    &reached[from],
                    &before,
                    step,
                    from == 0,
                    &step.shown[to - 1],
                    calls,
                );
                reached[to].extend(next);
                for _ in 0..if is_repeated { 2 } else { 0 } {
                    let same = step.shown[to - 1].clone();
                    let next = self.turns(&reached[to], &same, step, false, &same, None);
                    reached[to].extend(next);
                }
            }
        }
        self.at = reached.pop().expect("at least the first");
        self.cells.clone_from(&step.shown[last - 1]);
        !self.at.is_empty()
    }

    /// Whether something that was seen can be several turns of the same kind: a double click makes two clicks as well, and the time of two
    /// tasks can end at once.
    fn may_be_repeated(&self, by: &By) -> bool {
        match by {
            By::Event(event, ..) => *event == mosaic_abi::EventId::DoubleClick,
            By::Time | By::Frame => {
                let explored = &*self.walk.explored;
                let log = explored.turns.follow.0.borrow();
                self.at.iter().any(|class| {
                    let waits = explored.classes[*class].waits.iter().enumerate();
                    let sleepers = waits.map(|(point, count)| match log.points[point].waits {
                        Waits::Time if explored.is_counted(point) => *count,
                        // Those inside of components aren't counted.
                        Waits::Time => 2,
                        _ => 0,
                    });
                    sleepers.sum::<u8>() > 1
                })
            }
            _ => false,
        }
    }

    /// Where one turn can lead.
    fn turns(
        &mut self,
        from: &BTreeSet<usize>,
        before: &[Fixed],
        step: &Seen,
        is_first: bool,
        after: &[Fixed],
        calls: Option<&[Called]>,
    ) -> BTreeSet<usize> {
        let explored = &*self.walk.explored;
        let edges: Vec<Edge> = match step.by {
            By::Start if is_first => explored.first.clone(),
            _ => {
                let out = from.iter().flat_map(|class| &explored.out[*class]);
                out.map(|edge| explored.edges[*edge].clone()).collect()
            }
        };
        let mut turns: Vec<usize> = edges.iter().map(|edge| edge.turn).collect();
        turns.sort();
        turns.dedup();
        turns.retain(|turn| !is_first || self.can_be(*turn, &step.by));
        let mut found = BTreeSet::new();
        for turn in turns {
            let mut known = Vec::new();
            if !matches!(step.by, By::Start) || !is_first {
                known.extend(self.walk.pins(before));
            }
            known.extend(self.world.pins.iter().cloned());
            known.extend(self.walk.explored.happens(turn));
            let values = self.walk.after(turn);
            let m = self.walk.explored.m();
            known.extend(
                values
                    .iter()
                    .zip(after)
                    .map(|(value, fixed)| m.pin(value, fixed)),
            );
            if is_first {
                known.extend(self.inputs(turn, &step.by));
            }
            if let Some(calls) = calls {
                known.extend(self.calls(turn, calls));
            }
            for edge in edges.iter().filter(|edge| edge.turn == turn) {
                if found.contains(&edge.to) {
                    continue;
                }
                let explored = &mut *self.walk.explored;
                let mut so = explored.has_outcome(turn, &explored.outcomes[edge.outcome]);
                if let Some(class) = explored.classes.get(edge.from) {
                    so = so & explored.is_in(&class.options);
                }
                if !explored.always(known.clone(), &!so) {
                    found.insert(edge.to);
                }
            }
        }
        found
    }

    /// Whether something that was seen can be such a turn.
    fn can_be(&mut self, turn: usize, by: &By) -> bool {
        let cause = self.walk.explored.turns.all[turn].cause;
        match (by, cause) {
            (By::Start, Cause::Start) => true,
            (By::Frame, Cause::Mount | Cause::Appear | Cause::Outside) => true,
            (By::Event(event, view, _), Cause::Event(node, other)) => {
                let is_this = |explored: &Explored<'_>, node: crate::boxes::NodeId, other| {
                    let seen = &explored.turns.case.machine.scene.nodes[node.0 as usize];
                    let scope = seen.scope.as_ref();
                    let comp = scope.map(|scope| scope.instance().comp);
                    let name = comp.map(|comp| view_named(comp, &seen.path));
                    *event == other && name.as_ref() == Some(view)
                };
                // The pointer and the keyboard reach what is around a view as well.
                let explored = &*self.walk.explored;
                let is_known = explored.turns.all.iter().any(|turn| {
                    matches!(turn.cause, Cause::Event(node, other) if is_this(explored, node, other))
                });
                // And before that, they come to a view, or leave another one.
                use mosaic_abi::EventId::{Blur, Focus, Hover, PointerDown, PointerUp};
                let is_on_the_way = matches!(other, Blur | Focus | Hover | PointerDown | PointerUp);
                !is_known || is_on_the_way || is_this(explored, node, other)
            }
            (By::Answer(method, _), Cause::GoOn(point)) => {
                let log = self.walk.explored.turns.follow.0.borrow();
                let methods = &log.points[point].methods;
                methods.is_empty() || methods.contains(method)
            }
            (By::Answer(..), Cause::Answer) => true,
            // Another time can end while the next frame comes.
            (By::Time | By::Frame, Cause::GoOn(point)) => {
                let log = self.walk.explored.turns.follow.0.borrow();
                log.points[point].waits == Waits::Time
            }
            (By::Time, Cause::Answer) => true,
            _ => false,
        }
    }

    /// What came from outside is what it was.
    fn inputs(&mut self, turn: usize, by: &By) -> Vec<Formula> {
        let explored = &mut *self.walk.explored;
        let inputs = explored.turns.all[turn].inputs.clone();
        let is_alone = match explored.turns.all[turn].cause {
            Cause::GoOn(point) => {
                let log = explored.turns.follow.0.borrow();
                log.points[point].methods.len() < 2
            }
            _ => true,
        };
        let values = match by {
            By::Event(_, _, values) => values.clone(),
            By::Answer(_, value) if is_alone => vec![value.clone()],
            _ => Vec::new(),
        };
        let m = explored.m();
        let pairs = inputs.iter().zip(&values);
        pairs
            .filter_map(|(given, fixed)| {
                let value = seen(m, &given.path)?;
                Some(m.pin(&value, fixed))
            })
            .collect()
    }

    /// The turn makes these calls, and no others of the same functions.
    fn calls(&mut self, turn: usize, calls: &[Called]) -> Vec<Formula> {
        let explored = &mut *self.walk.explored;
        let acts = explored.turns.all[turn].acts.clone();
        let m = explored.m();
        let mut all = Vec::new();
        let is_waiting = calls.iter().any(|called| called.answer.is_none());
        // Answers that are awaited together are there when the last one is.
        let is_shared = |at_once: &Formula| {
            let same = acts.iter().filter(|done| {
                let Act::Call(call) = &done.act else {
                    return false;
                };
                let other = call.at_once.as_ref();
                other.is_some_and(|other| same_formula(other, at_once))
            });
            same.count() > 1
        };
        for called in calls {
            let mut some = Vec::new();
            for done in &acts {
                let Act::Call(call) = &done.act else {
                    continue;
                };
                if call.method != called.method {
                    continue;
                }
                let args = call.args.iter().zip(&called.args);
                let mut so: Vec<Formula> = args.map(|(arg, fixed)| m.pin(arg, fixed)).collect();
                so.push(done.when.clone());
                if let Some(answer) = &called.answer
                    && let Some(value) = seen(m, &call.answer.path)
                {
                    so.push(m.pin(&value, answer));
                }
                if let Some(at_once) = &call.at_once {
                    so.push(match called.answer {
                        Some(_) if is_waiting && is_shared(at_once) => Formula::TRUE,
                        Some(_) => at_once.clone(),
                        None => !at_once,
                    });
                }
                some.push(Formula::and(so));
            }
            all.push(Formula::or(some));
        }
        for done in &acts {
            if let Act::Call(call) = &done.act
                && !is_clock(m.program, call.method)
                && !calls.iter().any(|called| called.method == call.method)
            {
                all.push(!&done.when);
            }
        }
        all
    }
}

/// What came out of the runs of a program.
#[derive(Default, Debug)]
struct Outcome {
    /// Steps that were followed.
    steps: usize,
    /// The graph says itself that there may be more.
    is_open: bool,
    /// Classes, and those that a run got to.
    classes: usize,
    found: usize,
    /// Steps that are certain, and those that a run made.
    certain: usize,
    made: usize,
}

/// Runs a component at random, and looks for each step in the graph.
fn follow(source: &str, name: &str, random: &mut Random, runs: usize) -> Outcome {
    let program = flow::compile(source);
    let comp = flow::comp(&program, name);
    let prover = Prover::new(&program);
    let mut explored = explore(&prover, &program, comp);
    let mut outcome = Outcome {
        is_open: !explored.open.is_empty(),
        classes: explored.classes.len(),
        ..Outcome::default()
    };
    if outcome.is_open {
        return outcome;
    }
    let mut likely = Vec::new();
    for turn in &explored.turns.all {
        if let Cause::Event(node, event) = turn.cause {
            let node = &explored.turns.case.machine.scene.nodes[node.0 as usize];
            let scope = node.scope.as_ref().expect("a view of a component");
            likely.push((event, view_named(scope.instance().comp, &node.path)));
        }
    }
    let mut walk = Walk::new(&mut explored, None);
    for _ in 0..runs {
        let world = any_world(&mut walk, &program, random);
        let run = walk.stage.by_chance(&world.given, 12, random, &likely);
        let mut follower = Follower {
            walk: &mut walk,
            world: &world,
            at: BTreeSet::new(),
            cells: Vec::new(),
        };
        for (index, step) in run.iter().enumerate() {
            if step.has_stopped {
                break;
            }
            let (at, cells) = (follower.at.clone(), follower.cells.clone());
            assert!(
                follower.step(step),
                "{source}\nThe graph doesn't have step {index} of {:#?}\nwhich starts in {cells:?}, classes {at:?}\n{}",
                &run[..=index],
                walk.explored.graph().to_mermaid(),
            );
            outcome.steps += 1;
        }
    }
    outcome
}

/// Any values for what comes from outside, as far as they meet the givens.
fn any_world(walk: &mut Walk<'_, '_>, program: &Program, random: &mut Random) -> World {
    let comp = walk.comp;
    let mut facts = Vec::new();
    for prop in &program.comps[comp].props {
        let cell = &program.comps[comp].cells[prop.cell];
        let fixed = random.value(program, cell.ty, 5);
        let scope = walk.explored.turns.case.scope.clone();
        let m = walk.explored.m();
        let value = m.at_moment(&Default::default(), |m| m.cell(&scope, prop.cell));
        let wish = m.pin(&value, &fixed);
        let mut with = facts.clone();
        with.push(wish.clone());
        if walk.explored.model_of(with).is_some() {
            facts.push(wish);
        }
    }
    facts.push(walk.is_root_of_window());
    let model = walk.usual_model(&facts).expect("the givens can be met");
    walk.world(&model)
}

/// Goes to every class, and makes every step that is certain.
fn visit(source: &str, name: &str) -> Outcome {
    let program = flow::compile(source);
    let comp = flow::comp(&program, name);
    let prover = Prover::new(&program);
    let mut explored = explore(&prover, &program, comp);
    let mut outcome = Outcome {
        is_open: !explored.open.is_empty(),
        classes: explored.classes.len(),
        ..Outcome::default()
    };
    if outcome.is_open {
        return outcome;
    }
    let nothing = mosaic_ir::builder::make(mosaic_ir::ExprKind::Error, mosaic_ir::TypeTable::VOID);
    let spot = |class: usize, edge: Option<&Edge>| Spot {
        turn: edge.map(|edge| edge.turn),
        outcome: edge.map(|edge| edge.outcome),
        ..Spot::of(class, &nothing)
    };
    for class in 0..outcome.classes {
        if let Err(lost) = Walk::new(&mut explored, None).to_any(&[spot(class, None)]) {
            let why = match lost {
                Lost::Untried(why) => why,
                Lost::Nowhere => "there is no way".into(),
            };
            println!("no run gets to {:?}: {why}", explored.classes[class]);
            continue;
        }
        outcome.found += 1;
        for edge in explored.out[class].clone() {
            let edge = explored.edges[edge].clone();
            let mut goal = vec![false; outcome.classes];
            goal[edge.to] = true;
            let goal = super::certain::Goal::Classes(&goal);
            if !explored.turn_surely_leads(class, edge.turn, &goal) {
                continue;
            }
            outcome.certain += 1;
            match Walk::new(&mut explored, None).to_any(&[spot(class, Some(&edge))]) {
                Ok(_) => outcome.made += 1,
                Err(Lost::Untried(why)) => {
                    let turn = &explored.turns.all[edge.turn].cause;
                    println!("{turn:?} from {:?}: {why}", explored.classes[class]);
                }
                Err(Lost::Nowhere) => {}
            }
        }
    }
    outcome
}

#[test]
fn everything_that_programs_do_is_in_the_graph() {
    for (name, source) in programs::ALL {
        let mut random = Random(1);
        let outcome = follow(source, name, &mut random, seeds(12) as usize);
        assert!(!outcome.is_open, "{name} isn't followed");
        println!("{name}: {outcome:?}");
    }
}

#[test]
fn everything_that_random_programs_do_is_in_the_graph() {
    let (mut open, mut steps) = (0, 0);
    let all = seeds(30);
    let first = std::env::var("MOSAIC_PROVE_FIRST")
        .ok()
        .and_then(|s| s.parse().ok());
    let first: u64 = first.unwrap_or(0);
    for seed in first..first + all {
        let mut random = Random(seed.wrapping_mul(0x1234_5678_9abc_def1));
        let source = generate::component(&mut random);
        let begin = std::time::Instant::now();
        let outcome = follow(&source, "C", &mut random, 3);
        println!("{seed}: {:?}, {outcome:?}", begin.elapsed());
        open += u64::from(outcome.is_open);
        steps += outcome.steps;
    }
    println!("{all} programs, {open} not followed, {steps} steps");
    assert!(open * 3 < all, "{open} of {all} programs aren't followed");
}

#[test]
fn certain_steps_can_be_made() {
    for (name, source) in programs::ALL {
        let outcome = visit(source, name);
        println!("{name}: {outcome:?}");
        assert_eq!(outcome.certain, outcome.made, "{name}");
        let unreachable = match *name {
            // The model doesn't say when functions of the program that are awaited together have all ended.
            "Both" => 10,
            // It doesn't know that `b` is always twice `a`, so `b` may be more than 2 while `c` doesn't hold.
            "Chain" => 9,
            // The first frame leaves the state before `mount` by itself, so no run stays there.
            "Early" => 1,
            _ => 0,
        };
        assert_eq!(outcome.classes, outcome.found + unreachable, "{name}");
    }
}
