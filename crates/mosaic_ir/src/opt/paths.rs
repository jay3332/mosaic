//! Which files a program opens with a path that is computed, such as `asset("photos/$name")`.
//!
//! What such a call gives is a part of the program, so every path that can come out has to be known before the program runs. [`find`] goes from
//! each call to where the names in its path get their values, which it calls the *steps*: to a constant, to a `let`, to every item of a `for`,
//! and through the calls of the function that it is in. Then it evaluates the call once for each combination of these values. The evaluator
//! tells its [`Files`] about every path, so in the end they know all of them for each call in the source.
//!
//! What a lambda gets isn't known that way: `names.map(name => asset("photos/$name"))` depends on what `map` does. There, the innermost
//! expression around the lambda is evaluated whose value holds no function, which is all of `names.map(…)`. The lambda can't be called anywhere
//! else. The same is done around a `var` that changes, and around functions that call themselves.
//!
//! Conditions don't count: a path in an `if` is opened for all values that the names in it can have.

mod index;
mod reach;
mod run;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_base::Span;

use self::index::{Index, Kind, Mention, Name, Owner, Piece, Source, Wanted};
pub(super) use self::reach::Reach;
use super::evaluate::{Evaluator, Files};
use crate::{CellId, CompId, Expr, FuncId, GlobalId, LocalId, effects::Effects};

/// How many combinations of values one call is evaluated for.
const MOST: u32 = 200_000;

/// How much work all of them may be together, as a multiple of what a single constant may be.
const WORK: u64 = 3;

/// What may still be done for one call.
struct Left {
    /// Combinations of values.
    values: u32,
    /// Calls and rounds of loops.
    work: u64,
}

/// Something in a path that isn't known before the program runs.
#[derive(Clone, Debug)]
pub struct Unknown {
    /// The call that opens a file.
    pub call: Span,
    /// The part that isn't known.
    pub at: Span,
    /// Why it isn't.
    pub what: What,
    /// How the call depends on it: functions with the places where they are called, the innermost first.
    pub way: Vec<(FuncId, Span)>,
}

/// Why something isn't known before a program runs.
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    /// A cell of a component with a value that isn't always the same.
    Cell(CompId, CellId),
    /// What a function or lambda is called with, which nobody can know here.
    Given(FuncId, LocalId),
    /// This function has effects, or needs a service.
    Func(FuncId),
    /// This constant needs too much work, or something that can't be evaluated here.
    Constant(GlobalId),
    /// Too many combinations of values.
    Many,
    /// Something else that only a running program has.
    Other,
    /// It has a mistake, or a file isn't there, which is reported elsewhere.
    Wrong,
    /// It is too much work.
    Work,
    /// It depends on the language of whoever uses the program.
    Language,
    /// Something in a function that it calls can't be evaluated here, such as a token.
    Inside,
}

/// Opens everything that the program can open with a path that is computed, and gives what isn't known. `effects` are those of the program.
pub fn find(evaluator: &mut Evaluator<'_>, files: &dyn Files, effects: &Effects) -> Vec<Unknown> {
    let mut index = Index::new(evaluator.program, files);
    let mut search = Search {
        done: HashMap::new(),
        unknown: Vec::new(),
    };
    let reach = index.reach();
    for site in index.sites() {
        search.open(evaluator, &mut index, effects, &reach, &site);
    }
    search.unknown
}

struct Search {
    /// What was evaluated already for all values that it can have, by its place in memory. It is kept, so that nothing else gets this place.
    done: HashMap<*const Expr, Rc<Expr>>,
    unknown: Vec<Unknown>,
}

/// Something that gives names their values.
#[derive(Clone)]
struct Step {
    how: How,
    /// The names that it needs itself.
    needs: Vec<Name>,
}

#[derive(Clone)]
enum How {
    /// In the code itself.
    Source(Rc<Source>),
    /// What a function is called with: its first locals, by their numbers.
    Given(Rc<Mention>, Vec<LocalId>),
}

/// An expression whose value is wanted, and how the names in it get their values, as far as that was found out.
#[derive(Clone)]
struct Plan {
    root: Rc<Piece>,
    open: Vec<Wanted>,
    seen: HashSet<Name>,
    steps: Vec<Step>,
    way: Vec<(FuncId, Span)>,
    /// The expression has more in it than the call.
    is_around: bool,
}

impl Plan {
    fn new(root: Rc<Piece>, way: Vec<(FuncId, Span)>) -> Self {
        Self {
            root,
            open: Vec::new(),
            seen: HashSet::new(),
            steps: Vec::new(),
            way,
            is_around: false,
        }
    }

    fn around(root: Rc<Piece>, way: Vec<(FuncId, Span)>) -> Self {
        let is_around = true;
        Self {
            is_around,
            ..Self::new(root, way)
        }
    }

    /// The step that gives a function its first locals.
    fn given(&self, func: FuncId) -> Option<usize> {
        let is_it =
            |step: &Step| matches!(&step.how, How::Given(mention, _) if mention.func == func);
        self.steps.iter().position(is_it)
    }
}

/// What is done after a name was looked at.
enum Next {
    /// On to the next name.
    Go,
    /// This has to be evaluated as a whole instead.
    Around(Option<Rc<Piece>>, Span, What),
    /// One of these mentions gives the value.
    Fork(Vec<Rc<Mention>>, LocalId),
    Stop(Span, What),
}

impl Search {
    /// Opens one call for all values that its path can have.
    fn open(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        index: &mut Index<'_>,
        effects: &Effects,
        reach: &Reach<'_>,
        site: &Rc<Piece>,
    ) {
        let call = site.e.span;
        let mut left = Left {
            values: MOST,
            work: evaluator.most.saturating_mul(WORK),
        };
        let mut plans = vec![Plan::new(site.clone(), Vec::new())];
        while let Some(mut plan) = plans.pop() {
            if plan.steps.is_empty() && plan.open.is_empty() {
                let root = &plan.root.e;
                if self.done.insert(Rc::as_ptr(root), root.clone()).is_some() {
                    continue;
                }
                match index.names(&plan.root, effects) {
                    Ok(names) => plan.open = names,
                    Err((at, what)) => {
                        self.report(call, at, what, plan.way);
                        continue;
                    }
                }
            }
            let result = loop {
                let Some(wanted) = plan.open.pop() else {
                    break Next::Go;
                };
                match look(&mut plan, index, effects, wanted) {
                    Next::Go => {}
                    other => break other,
                }
            };
            match result {
                Next::Go => {
                    if let Err((at, what)) = run::run(evaluator, &plan, reach, &mut left) {
                        self.report(call, at, what, plan.way);
                    }
                }
                Next::Stop(at, what) => self.report(call, at, what, plan.way),
                Next::Around(Some(around), ..) => plans.push(Plan::around(around, plan.way)),
                Next::Around(None, at, what) => self.report(call, at, what, plan.way),
                Next::Fork(mentions, local) => {
                    for mention in mentions {
                        let mut plan = plan.clone();
                        plan.way.push((mention.func, mention.piece.e.span));
                        // A function that calls itself is evaluated as a whole, and so is one that is given to another function.
                        let is_given = mention.gives(local);
                        if !is_given || mention.is_whole {
                            let whole = if is_given {
                                Some(mention.piece.clone())
                            } else {
                                mention.around()
                            };
                            match whole {
                                Some(whole) => plans.push(Plan::around(whole, plan.way)),
                                None => self.report(
                                    call,
                                    mention.piece.e.span,
                                    What::Given(mention.func, local),
                                    plan.way,
                                ),
                            }
                            continue;
                        }
                        let step = plan.steps.len();
                        plan.steps.push(Step {
                            how: How::Given(mention.clone(), Vec::new()),
                            needs: Vec::new(),
                        });
                        match give(&mut plan, index, effects, step, local) {
                            Next::Stop(at, what) => self.report(call, at, what, plan.way),
                            _ => plans.push(plan),
                        }
                    }
                }
            }
        }
    }

    fn report(&mut self, call: Span, at: Span, what: What, way: Vec<(FuncId, Span)>) {
        let is_known = |known: &Unknown| known.call == call && known.at == at;
        if !self.unknown.iter().any(is_known) {
            self.unknown.push(Unknown {
                call,
                at,
                what,
                way,
            });
        }
    }
}

/// Adds the names in a piece of code to what is open, and to what a step needs.
fn add(plan: &mut Plan, step: usize, index: &Index<'_>, effects: &Effects, piece: &Piece) -> Next {
    match index.names(piece, effects) {
        Ok(names) => {
            let needs = names.iter().map(|wanted| wanted.name);
            plan.steps[step].needs.extend(needs);
            plan.open.extend(names);
            Next::Go
        }
        Err((at, what)) => Next::Stop(at, what),
    }
}

/// Notes that a function needs one of the values that it is called with.
fn give(
    plan: &mut Plan,
    index: &Index<'_>,
    effects: &Effects,
    step: usize,
    local: LocalId,
) -> Next {
    let How::Given(mention, wanted) = &mut plan.steps[step].how else {
        return Next::Go;
    };
    wanted.push(local);
    let mention = mention.clone();
    match mention.given(local) {
        Some(piece) => add(plan, step, index, effects, &piece),
        None => Next::Stop(mention.piece.e.span, What::Given(mention.func, local)),
    }
}

/// Finds out where a name gets its value.
fn look(plan: &mut Plan, index: &mut Index<'_>, effects: &Effects, wanted: Wanted) -> Next {
    let Wanted { name, span } = wanted;
    if !plan.seen.insert(name) {
        return Next::Go;
    }
    if let Some(source) = index.source(name) {
        if let Kind::Changes(around) = &source.kind {
            let around = around.borrow().clone();
            return Next::Around(around, span, What::Other);
        }
        let is_known =
            |step: &Step| matches!(&step.how, How::Source(known) if Rc::ptr_eq(known, &source));
        if plan.steps.iter().any(is_known) {
            return Next::Go;
        }
        let step = plan.steps.len();
        plan.steps.push(Step {
            how: How::Source(source.clone()),
            needs: Vec::new(),
        });
        return add(plan, step, index, effects, &source.from);
    }
    let (func, local) = match name {
        Name::Cell(comp, cell) => return Next::Stop(span, What::Cell(comp, cell)),
        Name::Local(Owner::Func(func), local) => (func, local),
        Name::Local(Owner::Code(_), _) => return Next::Stop(span, What::Other),
    };
    let declared = &index.program.funcs[func];
    if local.0 >= declared.captures + declared.params {
        return Next::Stop(span, What::Other);
    }
    if let Some(step) = plan.given(func) {
        if let How::Given(mention, _) = &plan.steps[step].how
            && !mention.gives(local)
        {
            // The lambda has captured something else in the path, and gets this one when it is called.
            let what = What::Given(func, local);
            return Next::Around(mention.around(), mention.piece.e.span, what);
        }
        return give(plan, index, effects, step, local);
    }
    if local.0 >= declared.captures && index.is_run(func) {
        return Next::Stop(span, What::Given(func, local));
    }
    Next::Fork(index.mentions(func), local)
}
