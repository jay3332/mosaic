//! Evaluates a plan for all values that the names in it can have.

use std::collections::HashMap;

use mosaic_base::{Idx, Span};

use super::super::eval::{Eval, Skip, Stop};
use super::super::evaluate::{Evaluator, Outcome};
use super::super::value::Value;
use super::index::{Bound, Each, Kind, Name, Owner, Piece};
use super::{How, Left, Plan, Reach, Step, What};
use crate::{Expr, FuncId, GlobalId, PatternVar, TyId, visit::Visitor};

/// Goes through all values, and evaluates what the plan is for. What would stop the program is left out: it stops there before it opens the
/// file, or never gets there.
pub(super) fn run(
    evaluator: &mut Evaluator<'_>,
    plan: &Plan,
    reach: &Reach<'_>,
    left: &mut Left,
) -> Result<(), (Span, What)> {
    let Some(order) = order(plan) else {
        // Something needs itself, which is reported where it is written.
        return Ok(());
    };
    for piece in order.iter().flat_map(|step| step.pieces()) {
        match evaluator.needed(&piece.e) {
            None => {}
            Some((_, Outcome::Stops(..))) => return Ok(()),
            Some((constant, _)) => return Err((piece.e.span, What::Constant(constant))),
        }
    }
    let without = match evaluator.needed(&plan.root.e) {
        Some((_, Outcome::Stops(..))) => return Ok(()),
        missing => missing.map(|(constant, _)| constant),
    };
    let mut calls: Vec<Span> = plan.way.iter().map(|(_, call)| *call).collect();
    calls.reverse();
    // What is around the call can do much with what is in the files.
    let skipping = plan.is_around.then(|| Skipping {
        reach,
        globals: evaluator.with_skipped(|id| !reach.holds(id)),
    });
    let mut run = Run {
        evaluator,
        without,
        skipping,
        calls,
        order,
        left,
        values: Vec::new(),
        types: HashMap::new(),
        is_missing: false,
    };
    run.go(0, &plan.root)?;
    if run.is_missing {
        return Err((plan.root.e.span, What::Wrong));
    }
    Ok(())
}

/// The steps in an order in which each comes after those that it needs.
fn order(plan: &Plan) -> Option<Vec<&Step>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    fn go<'p>(
        at: usize,
        plan: &'p Plan,
        by: &HashMap<Name, usize>,
        marks: &mut [Mark],
        order: &mut Vec<&'p Step>,
    ) -> Option<()> {
        match marks[at] {
            Mark::Done => return Some(()),
            Mark::Open => return None,
            Mark::New => marks[at] = Mark::Open,
        }
        for name in &plan.steps[at].needs {
            if let Some(next) = by.get(name) {
                go(*next, plan, by, marks, order)?;
            }
        }
        marks[at] = Mark::Done;
        order.push(&plan.steps[at]);
        Some(())
    }
    let mut by = HashMap::new();
    for (i, step) in plan.steps.iter().enumerate() {
        by.extend(step.gives().into_iter().map(|name| (name, i)));
    }
    let mut marks = vec![Mark::New; plan.steps.len()];
    let mut order = Vec::new();
    for at in 0..plan.steps.len() {
        go(at, plan, &by, &mut marks, &mut order)?;
    }
    Some(order)
}

impl Step {
    /// The names that have a value after it.
    fn gives(&self) -> Vec<Name> {
        match &self.how {
            How::Source(source) => match &source.kind {
                Kind::Is(name) => vec![*name],
                Kind::Pattern(pattern, _) => {
                    let mut bound = Bound(Vec::new());
                    bound.pattern(pattern);
                    let names = bound.0.into_iter();
                    names.filter_map(|var| name(var, &source.from)).collect()
                }
                Kind::Changes(_) => Vec::new(),
            },
            How::Given(mention, locals) => {
                let owner = Owner::Func(mention.func);
                locals.iter().map(|id| Name::Local(owner, *id)).collect()
            }
        }
    }

    /// The code that it evaluates.
    fn pieces(&self) -> Vec<&Piece> {
        match &self.how {
            How::Source(source) => vec![&source.from],
            How::Given(mention, _) => vec![&mention.piece],
        }
    }
}

/// The name that a pattern gives a value which comes from this code.
fn name(var: PatternVar, from: &Piece) -> Option<Name> {
    match var {
        PatternVar::Local(id) => Some(Name::Local(from.owner, id)),
        PatternVar::Cell(id) => from.comp.map(|comp| Name::Cell(comp, id)),
    }
}

/// What is needed to skip what opens no file.
struct Skipping<'r> {
    reach: &'r Reach<'r>,
    /// The values of the constants. Those that need too much work are skipped.
    globals: Vec<Option<Value>>,
}

struct Run<'r, 'a> {
    evaluator: &'r Evaluator<'a>,
    /// A constant without a value that the last expression needs.
    without: Option<GlobalId>,
    skipping: Option<Skipping<'r>>,
    /// The calls that lead to the code, the outermost first.
    calls: Vec<Span>,
    order: Vec<&'r Step>,
    left: &'r mut Left,
    values: Vec<(Name, Value)>,
    /// A file couldn't be opened. The others are still looked at.
    is_missing: bool,
    /// What the type parameters of functions are.
    types: HashMap<FuncId, Vec<Option<TyId>>>,
}

impl Run<'_, '_> {
    /// Does the steps from this one on, and counts the combinations of values, also those that lead nowhere.
    fn go(&mut self, at: usize, root: &Piece) -> Result<(), (Span, What)> {
        let before = self.left.values;
        self.step(at, root)?;
        if self.left.values == before {
            let many = (root.e.span, What::Many);
            self.left.values = before.checked_sub(1).ok_or(many)?;
        }
        Ok(())
    }

    /// Does this step, and for each value that it has, those after it.
    fn step(&mut self, at: usize, root: &Piece) -> Result<(), (Span, What)> {
        let Some(step) = self.order.get(at).copied() else {
            return match self.evaluate_root(root) {
                Err((_, What::Wrong)) => {
                    self.is_missing = true;
                    Ok(())
                }
                other => other.map(|_| ()),
            };
        };
        let known = self.values.len();
        match &step.how {
            How::Given(mention, locals) => {
                let declared = self.evaluator.program;
                let types = match mention.piece.owner {
                    Owner::Func(user) => self.types.get(&user).cloned().unwrap_or_default(),
                    Owner::Code(_) => Vec::new(),
                };
                let mut inside = Eval::new(declared, &[], 0);
                inside.types = types;
                let types = inside.types_inside(mention.func, &mention.types);
                self.types.insert(mention.func, types);
                for id in locals {
                    let Some(piece) = mention.given(*id) else {
                        return Ok(());
                    };
                    let Some(value) = self.evaluate(&piece)? else {
                        self.values.truncate(known);
                        return Ok(());
                    };
                    let name = Name::Local(Owner::Func(mention.func), *id);
                    self.values.push((name, value));
                }
                self.go(at + 1, root)?;
            }
            How::Source(source) => match &source.kind {
                Kind::Is(name) => {
                    if let Some(value) = self.evaluate(&source.from)? {
                        self.values.push((*name, value));
                        self.go(at + 1, root)?;
                    }
                }
                Kind::Pattern(pattern, each) => {
                    let Some(value) = self.evaluate(&source.from)? else {
                        return Ok(());
                    };
                    let unknown = (source.from.e.span, What::Work);
                    let item = |run: &mut Self, value: Value| {
                        let found = run.matches(pattern, &value, &source.from);
                        let found = found.map_err(|()| (source.from.e.span, What::Work))?;
                        if let Some(found) = found {
                            run.values.extend(found);
                            run.go(at + 1, root)?;
                        }
                        run.values.truncate(known);
                        Ok(())
                    };
                    match (each, value) {
                        (Each::One, value) => item(self, value)?,
                        (Each::Item, value) => {
                            for value in value.items().ok_or(unknown)? {
                                item(self, value)?;
                            }
                        }
                        (Each::Position, value) => {
                            let count = value.items().ok_or(unknown)?.len();
                            for at in 0..count {
                                item(self, Value::Int(at as i128))?;
                            }
                        }
                        (Each::Number { exclusive }, Value::Parts(ends)) => {
                            let [Value::Int(start), Value::Int(end)] = ends[..] else {
                                return Err(unknown);
                            };
                            let mut at = start;
                            while at < end || (at == end && !exclusive) {
                                item(self, Value::Int(at))?;
                                at += 1;
                            }
                        }
                        _ => return Err(unknown),
                    }
                }
                Kind::Changes(_) => {}
            },
        }
        self.values.truncate(known);
        Ok(())
    }

    /// The names in a pattern with their values, if it matches.
    fn matches(
        &self,
        pattern: &crate::Pattern,
        value: &Value,
        from: &Piece,
    ) -> Result<Option<Vec<(Name, Value)>>, ()> {
        let mut eval = Eval::new(self.evaluator.program, &[], u64::MAX);
        eval.bound = Some(Vec::new());
        let mut locals = Vec::new();
        match eval.pattern(pattern, value, &mut locals) {
            Ok(true) => {}
            Ok(false) => return Ok(None),
            Err(_) => return Err(()),
        }
        let cells = eval.bound.into_iter().flatten();
        let cells = cells.map(|(id, value)| (PatternVar::Cell(id), value));
        let locals = locals.into_iter().enumerate();
        let locals = locals
            .filter_map(|(id, value)| Some((PatternVar::Local(crate::LocalId::new(id)), value?)));
        let found = cells.chain(locals);
        let found = found.filter_map(|(var, value)| Some((name(var, from)?, value)));
        Ok(Some(found.collect()))
    }

    /// Evaluates what the plan is for. Its value doesn't matter, since the files are opened on the way.
    fn evaluate_root(&mut self, root: &Piece) -> Result<(), (Span, What)> {
        // Mostly little work is enough to find the paths, and then nobody waits for more.
        let most = self.evaluator.most;
        let spares = [most / 10, most];
        let tries = self.skipping.as_ref().map_or(0, |_| spares.len());
        for spare in &spares[..tries] {
            let result = self.evaluate_with(root, *spare);
            if !matches!(result, Err((_, What::Work))) {
                return result.map(|_| ());
            }
        }
        // Something has to be known after all.
        match self.without {
            Some(constant) => Err((root.e.span, What::Constant(constant))),
            None => self.evaluate(root).map(|_| ()),
        }
    }

    /// Evaluates code with the values that are known now. `None` if the program would stop or leave there.
    fn evaluate(&mut self, piece: &Piece) -> Result<Option<Value>, (Span, What)> {
        self.evaluate_with(piece, 0)
    }

    /// The same with so much work for what can be skipped. Nothing is if that is 0.
    fn evaluate_with(&mut self, piece: &Piece, spare: u64) -> Result<Option<Value>, (Span, What)> {
        let of = self.evaluator;
        let skipping = self.skipping.as_ref().filter(|_| spare > 0);
        let most = of.most.min(self.left.work);
        let program = of.program;
        let mut locals = Vec::new();
        let count = piece.comp.map_or(0, |comp| program.comps[comp].cells.len());
        let mut cells = vec![None; count];
        for (name, value) in &self.values {
            let (at, values) = match name {
                Name::Local(owner, id) if *owner == piece.owner => (id.index(), &mut locals),
                Name::Cell(comp, id) if piece.comp == Some(*comp) => (id.index(), &mut cells),
                _ => continue,
            };
            if at >= values.len() {
                values.resize(at + 1, None);
            }
            values[at] = Some(value.clone());
        }
        let types = match piece.owner {
            Owner::Func(func) => self.types.get(&func).cloned().unwrap_or_default(),
            Owner::Code(_) => Vec::new(),
        };
        let (code, calls): (&Expr, _) = (&piece.e, &self.calls);
        let (eval, result) = Eval::constant(
            program,
            skipping.map_or(&of.globals, |skipping| &skipping.globals),
            most,
            |eval| {
                of.prepare(eval);
                eval.skip = skipping.map(|skipping| Skip::new(skipping.reach, spare));
                eval.cells = &cells;
                eval.types.clone_from(&types);
                eval.running.clone_from(calls);
            },
            |eval| eval.run(code, &mut locals.clone()),
        );
        let (is_missing, asks_language) = (eval.is_missing, eval.asks_language);
        // Where something is skipped, more work can be enough.
        let is_much = spare > 0 || eval.rounds == 0;
        let skipped = eval.skip.map_or(0, |skip| spare - skip.spare());
        self.left.work = self.left.work.saturating_sub(most - eval.rounds + skipped);
        match result {
            Ok(_) | Err(Stop::Unknown) if is_missing => Err((piece.e.span, What::Wrong)),
            Ok(value) => Ok(Some(value)),
            Err(Stop::Unknown) => {
                let what = match (is_much, asks_language) {
                    (true, _) => What::Work,
                    (false, true) => What::Language,
                    (false, false) => What::Inside,
                };
                Err((piece.e.span, what))
            }
            Err(_) => Ok(None),
        }
    }
}
