//! Runs code on values that aren't known.
//!
//! A [`Machine`] evaluates the same expressions as a backend, but where a condition isn't known it takes both ways and joins what comes out.
//! There is one set of constraints for all runs; [`Machine::path`] says when the code that runs is reached.
//!
//! - On constants everything is computed as the program computes it, so running pure code on an example is the same as running it.
//! - What stops the program is recorded as an [`Issue`] with its condition. The caller decides what that means: view code can't have stopped
//!   if there is something on the screen, while an assertion that stops isn't true.
//! - Loops whose number of rounds isn't known are replaced by what always holds in them; see `loops`.
//! - Everything code does besides computing goes through [`Effects`].

mod arrange;
mod callable;
mod cells;
mod expr;
mod given;
mod intrinsics;
mod lengths;
pub(crate) mod locale;
mod loops;
mod ops;
mod pattern;
mod place;
mod services;
mod tasks;
mod theme;
mod unknown;

use std::cell::{Cell, OnceCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::stacks::{PileId, Stacks};
use mosaic_ir::stops::before_call;
use mosaic_ir::{
    CellId, Code, Func, FuncBody, FuncId, Local, LocalId, Program, ServiceId, Ty, TyId,
};
use mosaic_solver::{Formula, Term};

pub(crate) use cells::text_sizes;
pub(crate) use locale::all_languages;
pub(crate) use tasks::{Cut, Updated};
pub use tasks::{Moment, Started, Waits};
pub(crate) use theme::InForce;
pub use theme::PartTheme;
pub(crate) use theme::WorkedOut;
pub(crate) use unknown::optional_name;
pub use unknown::{Ask, Leaf, Leaves, Origin};

use crate::boxes::{Geometry, NodeId};
use crate::math::{MOST_FACTS, is_false, is_larger_than};
use crate::scene::Scene;
use crate::scope::Scope;
use crate::spec::{Judging, MoreFacts};
use crate::text::Texts;
use crate::value::Value;
use services::Services;

/// Something that keeps a value from meaning what the model says.
#[derive(Clone, Debug)]
pub struct Issue {
    /// When it happens.
    pub when: Formula,
    /// Where.
    pub span: Span,
    /// What.
    pub kind: IssueKind,
}

/// A value that was computed on its own, with what went wrong.
pub(crate) type Computed = (Value, Rc<Vec<Issue>>);

/// The kinds of [`Issue`].
#[derive(Clone, PartialEq, Debug)]
pub enum IssueKind {
    /// The program stops here: `this position is out of range`.
    Stop(String),
    /// The program goes on with something that the model has no number for: `infinity`.
    Outside(String),
}

/// What code does besides computing values.
///
/// The default answers fit code that has no effects, or whose effects don't matter: anything may come back, and nothing else happens. The state
/// graph replaces them to see what handlers do. Methods get the machine, whose [`Machine::path`] says when this happens.
#[allow(unused_variables)]
pub trait Effects {
    /// A `state` cell gets a value. The machine remembers it by itself.
    fn write(&self, m: &mut Machine<'_>, scope: &Scope, cell: CellId, value: &Value) {}
    /// `invite(person)`, for an event of the component.
    fn emit(&self, m: &mut Machine<'_>, scope: &Scope, event: u32, args: &[Value]) {}
    /// A call of a service.
    fn call_service(
        &self,
        m: &mut Machine<'_>,
        call: (ServiceId, u32),
        args: &[Value],
        ret: TyId,
    ) -> Value {
        m.any("the result of a service", ret)
    }
    /// `await`: something else may happen before the code goes on. `value` is what the call gives, if the machine ran it.
    fn wait(&self, m: &mut Machine<'_>, waits: Waits, value: Value, ret: TyId) -> Value {
        value
    }
    /// An async function runs by itself. Only asked if the machine follows tasks.
    fn start(&self, m: &mut Machine<'_>, started: Started) {}
    /// A function goes to where it can be called at any time from now on. The machine has forgotten what it can change already.
    fn escapes(&self, m: &mut Machine<'_>, func: FuncId, scope: Option<&Scope>) {}
    /// The code that runs lies in the past: the state graph wants to see how it goes on after waiting.
    fn is_past(&self) -> bool {
        false
    }
    /// Code of the past has waited, and everything may be different now.
    fn time_passes(&self, m: &mut Machine<'_>) {}
    /// `reload()` of an async cell.
    fn reload(&self, m: &mut Machine<'_>, scope: &Scope, cell: CellId) {}
    /// Something else that isn't modelled, such as a function from another language.
    fn other(&self, m: &mut Machine<'_>, what: &str) {}
}

/// Code whose effects don't matter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ignore;

impl Effects for Ignore {}

/// The locals of a running function.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// Values of the locals.
    pub locals: Vec<Option<Value>>,
    /// The instance the code runs in.
    pub scope: Option<Scope>,
    /// Types of the locals.
    types: Vec<TyId>,
    /// Where the function was left early, with what, in order.
    returned: Vec<(Formula, Value, State)>,
    /// The loops around the code that runs, innermost last.
    loops: Vec<Loop>,
}

/// How rounds of a loop ended early: when, and the state then.
#[derive(Clone, Debug, Default)]
struct Loop {
    broken: Vec<(Formula, State)>,
    skipped: Vec<(Formula, State)>,
}

type Cells = Rc<HashMap<(usize, CellId), (Scope, Value)>>;

/// Everything that code can change.
#[derive(Clone, Debug)]
struct State {
    locals: Vec<Option<Value>>,
    cells: Cells,
}

/// How a size was rounded on its way.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Rounded {
    /// By one operation of the program.
    Once,
    /// By several.
    Often,
    /// By the layout, which computes with 32 bits.
    InLayout,
}

/// How much work a [`Machine`] does before it gives up.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Expressions that one evaluation may take. Facts and questions about loops count as several.
    pub steps: u64,
    /// Calls inside of calls.
    pub depth: u32,
    /// Calls of a function inside of itself when it isn't known how often that happens.
    pub recursion: u32,
    /// Rounds of a loop that are run one by one when their number isn't constant.
    pub rounds: u32,
    /// Loops have at most this many rounds. That isn't true, so it is only good for finding examples, which are run afterwards.
    pub few_rounds: Option<u32>,
    /// A size that depends on itself can be anything, instead of what follows from itself: see [`Scene::has_circle`](crate::scene::Scene::has_circle).
    pub cuts_circles: bool,
    /// Steps of the solver for one question: about a statement, and about whether a round of a loop keeps something.
    pub solver: [u64; 2],
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            steps: 200_000,
            depth: 64,
            recursion: 4,
            rounds: 32,
            few_rounds: None,
            cuts_circles: false,
            solver: [2_000_000, 5_000],
        }
    }
}

/// What isn't followed after [`Limits::steps`].
const TOO_MANY_STEPS: &str = "code that takes too many steps";

/// A fact costs later questions about as much as this many expressions cost now, and more if there are many already: the solver's table has a
/// row for each fact and a column for each unknown value.
const STEPS_OF_A_FACT: u64 = 20;

/// So many facts double the cost of another one.
const MANY_FACTS: u64 = 500;

/// How large the condition for code to be reached can be before it gets a name.
const LARGEST_PATH: usize = 32;

/// How large the value of an expression can be before it gets a name.
const LARGEST_TRUTH: usize = 256;

/// Values of the theme and the surroundings.
#[derive(Clone, Debug, Default)]
pub struct Environment {
    /// `dark`, `reduced_motion`, `window.width` and others that code asked for.
    pub cells: HashMap<Symbol, Value>,
    /// Tokens, where they were looked at.
    pub tokens: HashMap<u32, Value>,
    /// Themes that a window may have, each with when it has it: the two of the app, or any one of a program without an app.
    pub themes: Rc<Vec<(Formula, PileId)>>,
    /// Each of the themes by itself, with the tokens that were looked at in it.
    pub(super) alone: HashMap<PileId, Rc<PartTheme>>,
    /// The size of all text, a step of [`mosaic_abi::TEXT_SIZES`].
    pub(crate) text_size: u8,
    /// Whether a token was looked at that follows the size of text. The code of a `layout` runs elsewhere and says so here, too.
    pub(super) grows: Rc<Cell<bool>>,
}

/// What an answer depends on, as far as was looked at. If it is the same in all languages or at all sizes of text, it needn't be asked again.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Depends {
    pub speaks: bool,
    pub grows: bool,
}

/// Runs code.
pub struct Machine<'p> {
    /// The program.
    pub program: &'p Program,
    /// Which themes are in force where, and what tokens are there.
    pub(crate) stacks: Rc<Stacks>,
    /// Tokens that are constant in a theme.
    pub(crate) worked_out: Rc<WorkedOut>,
    /// Sizes that the program computes, and so rounds.
    computed: HashMap<Term, Rounded>,
    /// What [`Machine::order`] has said.
    orders: HashMap<(Term, Term), (Formula, Formula)>,
    /// Whether the themes of a terminal are asked about, too. Its sizes are rounded to cells afterwards, so whether everything fits there is
    /// another question.
    pub(crate) has_cells: bool,
    /// The component that is looked at.
    pub(crate) shown: Option<mosaic_ir::CompId>,
    /// Constraints on everything, and the boxes.
    pub g: Geometry<'p>,
    /// Strings.
    pub texts: Texts,
    /// The view, if it was made.
    pub scene: Scene,
    /// How the assertion that is evaluated is judged. `None` for code that isn't part of one.
    pub(crate) judging: Option<Judging>,
    /// Something is being said about every item of a list.
    pub(crate) is_applying_laws: bool,
    /// Facts in assertions that the view doesn't give.
    pub more_facts: Option<Rc<dyn MoreFacts>>,
    /// The `arrange` of a `layout` runs, and gets children.
    arranging: Option<arrange::Arranging>,
    /// What isn't computing.
    pub effects: Rc<dyn Effects>,
    /// When the code that runs is reached.
    pub path: Formula,
    /// What went wrong so far in the current evaluation.
    pub issues: Vec<Issue>,
    /// Theme and window.
    pub environment: Environment,
    /// The theme for the code that runs, where it isn't that of its own block.
    theme_now: Option<InForce>,
    /// Limits.
    pub limits: Limits,
    /// Where unknown values come from in an example. Without one, everything from outside is a variable.
    pub origin: Origin,
    /// What the conditions of a `spec` say about properties of the component, by path.
    pub stated: Leaves,
    /// What a statement says about single views.
    pub(crate) asked_of: Vec<(NodeId, Formula)>,
    /// What was asked of an example so far.
    pub asked: Vec<(String, Ask)>,
    /// Values of `state` cells that code has set.
    cells: Cells,
    /// Every cell that was written since [`Machine::reset_steps`], in order.
    touched: Vec<(Scope, CellId)>,
    globals: HashMap<u32, Computed>,
    services: Services,
    /// A loop was replaced by what holds in every round.
    pub(crate) skips_rounds: bool,
    steps: u64,
    /// How many facts there were at the last step.
    facts: usize,
    /// The functions that run, with when they were called.
    running: Vec<(FuncId, Formula)>,
    opaques: u32,
    /// Shapes of values from outside, in the order they were looked at.
    pub(crate) seen: Vec<Rc<crate::value::Later>>,
    pub(crate) lists: Vec<Rc<crate::value::UnknownList>>,
    /// Positions in lists that aren't constant. Paths name them by number: `people[#2]`.
    pub(crate) positions: Vec<Term>,
    /// Cells whose value isn't up to whoever uses the component, but to what happened since it appeared.
    pub(crate) changing: Vec<(Scope, CellId)>,
    /// What a function from outside gives is an input with a name, `format()`. In an example it gives the same whenever it is called.
    pub(crate) names_answers: bool,
    /// Code that waits is taken apart, for the state graph. Otherwise waiting is only a call that gives anything.
    pub(crate) follows: bool,
    /// Ways through the task that runs which ended where it waits.
    pub(crate) cuts: Vec<Cut>,
    /// How often the present began. See [`Machine::arrive`].
    pub(crate) arrivals: u32,
    /// How often code did something that the state graph keeps a record of.
    pub(crate) acts: u32,
    /// The functions of the task that run, with where they were called.
    calls: Vec<(FuncId, Span)>,
    /// The call that comes next is awaited.
    is_awaited: bool,
    /// How many calls the code waits for that waits now.
    pub(crate) awaited_calls: usize,
    /// What the call that was made last has to wait for.
    waits: Option<Waits>,
    /// What goes wrong in works in the background that nothing has waited for so far. The program stops when they arrive.
    pub(crate) wrong_works: Vec<Issue>,
    /// What functions read that name a `let` of a view.
    pub(crate) updated: Updated,
    /// When a `let` that a function has read would have stopped the program before the turn, which it didn't.
    pub(crate) never: Vec<Formula>,
    /// The languages of the program, once a function needs them.
    languages: OnceCell<Rc<mosaic_locale::Languages>>,
    /// The places of the languages that somebody may have, among those of the program.
    pub(crate) spoken: Range<usize>,
    /// Which language goes with which tag, once a text needs to know.
    speech: OnceCell<Rc<locale::Speech>>,
    /// Paths of the tags of locales from outside, which are always tags of a language of the program.
    tags: Vec<Rc<str>>,
}

impl<'p> Machine<'p> {
    /// Nothing is known yet.
    pub fn new(program: &'p Program, g: Geometry<'p>) -> Self {
        Self::with(program, Rc::new(Stacks::of(program)), g)
    }

    fn with(program: &'p Program, stacks: Rc<Stacks>, g: Geometry<'p>) -> Self {
        Self {
            program,
            stacks,
            worked_out: Rc::default(),
            computed: HashMap::new(),
            orders: HashMap::new(),
            has_cells: true,
            shown: None,
            g,
            texts: Texts::default(),
            scene: Scene::default(),
            judging: None,
            is_applying_laws: false,
            more_facts: None,
            arranging: None,
            effects: Rc::new(Ignore),
            path: Formula::TRUE,
            issues: Vec::new(),
            environment: Environment::default(),
            theme_now: None,
            limits: Limits::default(),
            origin: Origin::Unknown,
            stated: Leaves::new(),
            asked_of: Vec::new(),
            asked: Vec::new(),
            cells: Rc::default(),
            touched: Vec::new(),
            globals: HashMap::new(),
            services: Services::default(),
            skips_rounds: false,
            steps: 0,
            facts: 0,
            running: Vec::new(),
            opaques: 0,
            seen: Vec::new(),
            lists: Vec::new(),
            positions: Vec::new(),
            changing: Vec::new(),
            names_answers: false,
            follows: false,
            cuts: Vec::new(),
            arrivals: 0,
            acts: 0,
            calls: Vec::new(),
            is_awaited: false,
            awaited_calls: 0,
            waits: None,
            wrong_works: Vec::new(),
            updated: Updated::Now,
            never: Vec::new(),
            languages: OnceCell::new(),
            spoken: locale::all_languages(program),
            speech: OnceCell::new(),
            tags: Vec::new(),
        }
    }

    /// Runs `f` where nothing went wrong yet and everything is reached, and returns what went wrong meanwhile.
    pub fn isolated<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Vec<Issue>) {
        let path = std::mem::replace(&mut self.path, Formula::TRUE);
        let issues = std::mem::take(&mut self.issues);
        let judging = self.judging.take();
        let result = f(self);
        self.judging = judging;
        self.path = path;
        (result, std::mem::replace(&mut self.issues, issues))
    }

    /// Issues of something that was evaluated on its own and is used now.
    pub fn raise(&mut self, issues: &[Issue]) {
        for issue in issues {
            let when = self.path.clone() & &issue.when;
            if !is_false(&when) {
                self.issues.push(Issue {
                    when,
                    ..issue.clone()
                });
            }
        }
    }

    /// The program stops here if `when` holds.
    pub(crate) fn stop_if(&mut self, when: Formula, what: &str) {
        self.issue(when, IssueKind::Stop(what.into()));
    }

    /// The program has a value here that no term stands for, if `when` holds.
    pub(crate) fn outside_if(&mut self, when: Formula, what: &str) {
        self.issue(when, IssueKind::Outside(what.into()));
    }

    fn issue(&mut self, when: Formula, kind: IssueKind) {
        let when = self.path.clone() & when;
        if !is_false(&when) {
            self.issues.push(Issue {
                when,
                span: self.g.cx.at,
                kind,
            });
        }
    }

    /// Treats what went wrong in code that runs before anything is painted: it didn't stop, or there is nothing to say something about.
    /// The other issues stay.
    pub fn assume_no_stop(&mut self) {
        let (stops, outside): (Vec<_>, Vec<_>) = std::mem::take(&mut self.issues)
            .into_iter()
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        for issue in stops {
            let fact = self.doesnt_stop(&issue.when, &outside);
            self.g.cx.fact(fact);
        }
        self.issues = outside;
    }

    /// Any value of a type, where the model doesn't follow the program.
    pub fn any(&mut self, what: &str, ty: TyId) -> Value {
        let why = self.g.cx.note(what);
        self.fresh_loose(what, ty, why)
    }

    /// Evaluates code of a component.
    pub fn code(&mut self, code: &Code, scope: Option<&Scope>) -> Value {
        let mut frame = Frame::new(&code.locals, scope.cloned());
        self.expr(&code.expr, &mut frame)
    }

    /// Evaluates only the arguments of a call.
    pub fn arguments(&mut self, call: &Code, scope: Option<&Scope>) {
        let mut frame = Frame::new(&call.locals, scope.cloned());
        let (before, args) = before_call(&call.expr);
        for stmt in before {
            self.stmt(stmt, &mut frame);
        }
        for arg in args {
            self.expr(arg, &mut frame);
        }
    }

    /// Evaluates code with some of its locals set already.
    pub fn code_with(
        &mut self,
        code: &Code,
        scope: Option<&Scope>,
        locals: &[Option<Value>],
    ) -> Value {
        let mut frame = Frame::new(&code.locals, scope.cloned());
        for (slot, value) in frame.locals.iter_mut().zip(locals) {
            slot.clone_from(value);
        }
        if locals.len() > frame.locals.len() {
            frame.locals = locals.to_vec();
        }
        self.expr(&code.expr, &mut frame)
    }

    /// Calls a function of the program.
    pub fn call(&mut self, id: FuncId, args: Vec<Value>, scope: Option<&Scope>) -> Value {
        self.call_with(id, &[], args, scope).0
    }

    /// Calls a function, and also gives the last value of its first parameter.
    pub(crate) fn call_with(
        &mut self,
        id: FuncId,
        captures: &[Value],
        args: Vec<Value>,
        scope: Option<&Scope>,
    ) -> (Value, Option<Value>) {
        let func = &self.program.funcs[id];
        let body = match &func.body {
            FuncBody::Expr(body) => {
                if let Some(index) = self.language_index(func, &args) {
                    return (index, None);
                }
                if let Some(list) = self.enumerated(func, &args) {
                    return (list, None);
                }
                body
            }
            FuncBody::Kernel(kernel) => {
                let reference = self.program.kernels[*kernel].reference;
                return self.call_with(reference, captures, args, scope);
            }
            FuncBody::Intrinsic(name) => {
                let before = args.first().cloned();
                let (value, changed) = self.intrinsic(name.as_str(), func, args);
                return (value, changed.or(before));
            }
            FuncBody::Extern(..) | FuncBody::None => {
                let what = format!("what `{}` gives", func.name);
                self.unfollowed(func, &what, None, &args);
                let changed = func
                    .inout_self
                    .then(|| self.any(&what, self.param_ty(func, 0)));
                return (self.any(&what, func.ret), changed);
            }
        };
        if let Some(what) = self.why_not_entered(id) {
            self.unfollowed(func, &what, scope, &args);
            let changed = func
                .inout_self
                .then(|| self.any(&what, self.param_ty(func, 0)));
            return (self.any(&what, func.ret), changed);
        }
        self.running.push((id, self.path.clone()));
        let at = self.g.cx.at;
        self.calls.push((id, at));
        let cuts = self.cuts.len();
        let arrivals = self.arrivals;
        let mut frame = Frame::new(&func.locals, scope.cloned());
        for (slot, value) in frame
            .locals
            .iter_mut()
            .zip(captures.iter().cloned().chain(args))
        {
            *slot = Some(value);
        }
        // A function uses the theme of the code that calls it.
        let theme = self.theme_here(scope);
        let value = self.with_theme(theme, |m| m.expr(body, &mut frame));
        // The ways out exclude each other. The end of the body is one of them if it is reached.
        let mut result = (!is_false(&self.path)).then(|| (value, self.state(&frame)));
        let mut goes_on = self.path.clone();
        for (when, early, state) in std::mem::take(&mut frame.returned) {
            goes_on = goes_on | &when;
            result = Some(match result {
                None => (early, state),
                Some((value, other)) => (
                    self.join(&when, early, value),
                    self.join_states(&when, state, other),
                ),
            });
        }
        self.g.cx.at = at;
        self.calls.pop();
        self.path = self.running.pop().expect("pushed above").1;
        if self.was_cut(cuts) || self.arrivals != arrivals {
            self.path = goes_on;
        }
        let Some((value, state)) = result else {
            return (Value::Void, None);
        };
        self.cells = state.cells;
        let first = state.locals.get(func.captures as usize).cloned();
        let changed = first.flatten().filter(|_| func.inout_self);
        (value, changed)
    }

    /// What isn't followed if a call isn't: there were too many steps, or calls are nested too deeply. That is so for all of them, and for
    /// those of the same function while it isn't known when that ends.
    fn why_not_entered(&self, id: FuncId) -> Option<String> {
        let limits = self.limits;
        if self.steps >= limits.steps {
            return Some(TOO_MANY_STEPS.into());
        }
        let name = &self.program.funcs[id].name;
        if self.running.len() >= limits.depth as usize {
            return Some(format!(
                "`{name}`, which is called too deep inside of other calls"
            ));
        }
        let mut same = self.running.iter().filter(|(other, _)| *other == id);
        let (_, path) = same.next()?;
        let is_too_deep = same.count() + 1 >= limits.recursion as usize
            && !crate::value::same_formula(path, &self.path);
        is_too_deep.then(|| format!("`{name}`, which calls itself too often"))
    }

    fn param_ty(&self, func: &Func, index: usize) -> TyId {
        func.locals[LocalId(func.captures + index as u32)].ty
    }

    /// Calls a function value.
    pub fn call_value(&mut self, callee: &Value, args: Vec<Value>, ret: TyId) -> Value {
        use crate::value::{Fragment, Function};
        let is_awaited = std::mem::take(&mut self.is_awaited);
        match self.settle(callee) {
            Value::Func(func) => match &*func {
                Function::Closure(id, captures, scope) => {
                    self.call_or_start(*id, captures, args, scope.as_ref(), is_awaited)
                        .0
                }
                Function::Block(block, scope) => {
                    Value::View(Rc::new(Fragment::Block(*block, scope.clone(), args)))
                }
                Function::Unknown { is_ours: true, .. } => {
                    self.outside_if(Formula::TRUE, "a call of a function that isn't known");
                    self.any("what a function that isn't known gives", ret)
                }
                Function::Unknown { path, .. } => {
                    if *self.program.types.get(ret) == Ty::View {
                        return Value::View(Rc::new(Fragment::Unknown(path.clone())));
                    }
                    self.services_change();
                    self.waits = Some(Waits::Service);
                    for arg in &args {
                        self.may_call(arg, 0);
                    }
                    let effects = self.effects.clone();
                    effects.other(self, path);
                    if self.names_answers && matches!(self.origin, Origin::Example(_)) {
                        return self.outside_value(&format!("{path}()"), ret);
                    }
                    let what = "what a function from outside gives";
                    let why = self.g.cx.note(what);
                    let stops = self.g.cx.loose_truth(why);
                    self.stop_if(stops, what);
                    if self.names_answers {
                        return self.outside_value(&format!("{path}()"), ret);
                    }
                    self.any(what, ret)
                }
            },
            Value::Either(both) => self.either(
                &both.when,
                |m| {
                    m.is_awaited = is_awaited;
                    m.call_value(&both.then, args.clone(), ret)
                },
                |m| {
                    let waits = m.waits;
                    m.is_awaited = is_awaited;
                    let value = m.call_value(&both.otherwise, args.clone(), ret);
                    m.waits = m.waits.or(waits);
                    value
                },
            ),
            _ => {
                // The value of code that isn't reached is one of these too.
                let what = "what a function that isn't known gives";
                if !matches!(callee, Value::Void) {
                    self.outside_if(Formula::TRUE, "a call of a function that isn't known");
                }
                self.any(what, ret)
            }
        }
    }

    /// Does one or the other, and joins the values.
    pub(crate) fn either(
        &mut self,
        when: &Formula,
        then: impl FnOnce(&mut Self) -> Value,
        otherwise: impl FnOnce(&mut Self) -> Value,
    ) -> Value {
        match when {
            Formula::Const(true) => return then(self),
            Formula::Const(false) => return otherwise(self),
            _ => {}
        }
        let path = self.path.clone();
        let cells = self.cells.clone();
        let cuts = self.cuts.len();
        let arrivals = self.arrivals;
        self.path = path.clone() & when;
        let a = then(self);
        if self.arrivals != arrivals {
            // The present began on this way, so it is the one that was taken.
            return a;
        }
        let after = std::mem::replace(&mut self.cells, cells);
        let left = std::mem::replace(&mut self.path, path.clone() & !when);
        let b = otherwise(self);
        if self.arrivals != arrivals {
            return b;
        }
        let other = self.cells.clone();
        self.cells = self.join_cells(when, &after, &other);
        self.path = if self.was_cut(cuts) {
            left | &self.path
        } else {
            path
        };
        self.join(when, a, b)
    }

    /// A module-level constant.
    fn global(&mut self, id: mosaic_ir::GlobalId) -> Value {
        if let Some((value, issues)) = self.globals.get(&id.0).cloned() {
            self.raise(&issues);
            return value;
        }
        let code = &self.program.globals[id].value;
        let (value, issues) = self.isolated(|m| m.code(code, None));
        self.raise(&issues);
        self.globals.insert(id.0, (value.clone(), Rc::new(issues)));
        value
    }

    /// A token of the theme of the window.
    pub fn token(&mut self, id: mosaic_ir::TokenId) -> Value {
        self.may_grow(id);
        if let Some(value) = self.environment.tokens.get(&id.0) {
            return value.clone();
        }
        let token = &self.program.tokens[id];
        let in_window = |m: &mut Self| {
            let themes = m.themes();
            if let Some(value) = m.known_token(&themes, id) {
                return value;
            }
            if let Some(derived) = &token.derived {
                return m.expr(derived, &mut Frame::default());
            }
            if themes.is_empty() {
                return m.outside_value(token.name.as_str(), token.ty);
            }
            m.one_of_themes(&themes, id)
        };
        let (value, issues) = self.with_theme(None, |m| m.isolated(in_window));
        self.raise(&issues);
        self.environment.tokens.insert(id.0, value.clone());
        value
    }

    /// Counts a step. `false` when there were too many.
    fn step(&mut self) -> bool {
        let facts = self.g.cx.solver.facts().len();
        let new = facts.saturating_sub(self.facts);
        self.facts = facts;
        let cost = STEPS_OF_A_FACT * (1 + facts as u64 / MANY_FACTS);
        self.steps += 1 + cost * new as u64;
        if facts >= MOST_FACTS {
            // Whoever counts from the start again must not go on either.
            self.steps = self.steps.max(self.limits.steps);
        }
        if is_larger_than(&self.path, LARGEST_PATH) {
            // Every condition from here on would repeat it.
            self.path = self.g.cx.name(&self.path);
        }
        self.steps < self.limits.steps
    }

    /// Says how many steps the solver may take for one statement.
    pub fn limit_solver(&mut self, steps: u64) {
        self.limits.solver[0] = steps;
        self.g.cx.limit(steps);
    }

    /// Starts counting steps again.
    pub fn reset_steps(&mut self) {
        self.steps = 0;
        self.touched.clear();
        self.facts = self.g.cx.solver.facts().len();
    }

    fn state(&self, frame: &Frame) -> State {
        State {
            locals: frame.locals.clone(),
            cells: self.cells.clone(),
        }
    }

    fn restore(&mut self, frame: &mut Frame, state: State) {
        frame.locals = state.locals;
        self.cells = state.cells;
    }

    fn join_states(&mut self, when: &Formula, a: State, b: State) -> State {
        let locals = if a.locals.len() == b.locals.len() {
            a.locals
                .into_iter()
                .zip(b.locals)
                .map(|pair| match pair {
                    (Some(a), Some(b)) => Some(self.join(when, a, b)),
                    // Set in one of the ways only, so nobody reads it afterwards.
                    (a, b) => a.or(b),
                })
                .collect()
        } else {
            b.locals
        };
        State {
            locals,
            cells: self.join_cells(when, &a.cells, &b.cells),
        }
    }
}

impl Frame {
    /// A frame for these locals, with no values yet.
    pub fn new(locals: &mosaic_base::IndexVec<LocalId, Local>, scope: Option<Scope>) -> Self {
        Self {
            locals: vec![None; locals.len()],
            types: locals.iter().map(|local| local.ty).collect(),
            scope,
            ..Self::default()
        }
    }

    /// What happened so far lies in the past, also how the function or a round of a loop could have ended.
    fn begin_here(&mut self) {
        self.returned.clear();
        for around in &mut self.loops {
            *around = Loop::default();
        }
    }

    pub(crate) fn set(&mut self, id: LocalId, value: Value) {
        let index = id.0 as usize;
        if self.locals.len() <= index {
            self.locals.resize(index + 1, None);
        }
        self.locals[index] = Some(value);
    }
}
