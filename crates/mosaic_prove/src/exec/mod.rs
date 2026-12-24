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

mod callable;
mod expr;
mod intrinsics;
mod loops;
mod ops;
mod pattern;
mod place;
mod services;
mod unknown;

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    CellId, CellKind, Code, Expr, Func, FuncBody, FuncId, Local, LocalId, Program, ServiceId,
    ThemeId, Ty, TyId,
};
use mosaic_solver::{Formula, Term};

pub(crate) use unknown::optional_name;
pub use unknown::{Ask, Leaf, Leaves, Origin};

use crate::boxes::Geometry;
use crate::math::{Range, is_false, is_larger_than};
use crate::scene::Scene;
use crate::scope::{Instance, Scope};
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
    fn wait(&self, m: &mut Machine<'_>, value: Value, ret: TyId) -> Value {
        value
    }
    /// `spawn`: the call runs by itself.
    fn spawn(&self, m: &mut Machine<'_>, call: &Expr, frame: &mut Frame) {}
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
            solver: [2_000_000, 5_000],
        }
    }
}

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
    /// Themes that may be in use, each with when it is: the two of the app, or any one of a program without an app.
    pub themes: Rc<Vec<(Formula, ThemeId)>>,
}

/// Runs code.
pub struct Machine<'p> {
    /// The program.
    pub program: &'p Program,
    /// Constraints on everything, and the boxes.
    pub g: Geometry,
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
    /// What isn't computing.
    pub effects: Rc<dyn Effects>,
    /// When the code that runs is reached.
    pub path: Formula,
    /// What went wrong so far in the current evaluation.
    pub issues: Vec<Issue>,
    /// Theme and window.
    pub environment: Environment,
    /// Limits.
    pub limits: Limits,
    /// Where unknown values come from in an example. Without one, everything from outside is a variable.
    pub origin: Origin,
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
}

impl<'p> Machine<'p> {
    /// Nothing is known yet.
    pub fn new(program: &'p Program, g: Geometry) -> Self {
        Self {
            program,
            g,
            texts: Texts::default(),
            scene: Scene::default(),
            judging: None,
            is_applying_laws: false,
            more_facts: None,
            effects: Rc::new(Ignore),
            path: Formula::TRUE,
            issues: Vec::new(),
            environment: Environment::default(),
            limits: Limits::default(),
            origin: Origin::Unknown,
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
        let issues = std::mem::take(&mut self.issues);
        for issue in issues {
            match issue.kind {
                IssueKind::Stop(_) => self.g.cx.fact(!issue.when),
                IssueKind::Outside(_) => self.issues.push(issue),
            }
        }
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
            FuncBody::Expr(body) => body,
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
        if self.is_too_deep(id) {
            let what = format!("`{}`, which calls itself too often to follow", func.name);
            self.unfollowed(func, &what, scope, &args);
            let changed = func
                .inout_self
                .then(|| self.any(&what, self.param_ty(func, 0)));
            return (self.any(&what, func.ret), changed);
        }
        self.running.push((id, self.path.clone()));
        let at = self.g.cx.at;
        let mut frame = Frame::new(&func.locals, scope.cloned());
        for (slot, value) in frame
            .locals
            .iter_mut()
            .zip(captures.iter().cloned().chain(args))
        {
            *slot = Some(value);
        }
        let value = self.expr(body, &mut frame);
        // The ways out exclude each other. The end of the body is one of them if it is reached.
        let mut result = (!is_false(&self.path)).then(|| (value, self.state(&frame)));
        for (when, early, state) in std::mem::take(&mut frame.returned) {
            result = Some(match result {
                None => (early, state),
                Some((value, other)) => (
                    self.join(&when, early, value),
                    self.join_states(&when, state, other),
                ),
            });
        }
        self.g.cx.at = at;
        self.path = self.running.pop().expect("pushed above").1;
        let Some((value, state)) = result else {
            return (Value::Void, None);
        };
        self.cells = state.cells;
        let first = state.locals.get(func.captures as usize).cloned();
        let changed = first.flatten().filter(|_| func.inout_self);
        (value, changed)
    }

    /// Whether calls are nested too deeply to go on: at all, or of the same function while it isn't known when that ends.
    fn is_too_deep(&self, id: FuncId) -> bool {
        let limits = self.limits;
        if self.running.len() >= limits.depth as usize || self.steps >= limits.steps {
            return true;
        }
        let mut same = self.running.iter().filter(|(other, _)| *other == id);
        let Some((_, path)) = same.next() else {
            return false;
        };
        same.count() + 1 >= limits.recursion as usize
            && !crate::value::same_formula(path, &self.path)
    }

    fn param_ty(&self, func: &Func, index: usize) -> TyId {
        func.locals[LocalId(func.captures + index as u32)].ty
    }

    /// Calls a function value.
    pub fn call_value(&mut self, callee: &Value, args: Vec<Value>, ret: TyId) -> Value {
        use crate::value::{Fragment, Function};
        match self.settle(callee) {
            Value::Func(func) => match &*func {
                Function::Closure(id, captures, scope) => {
                    self.call_with(*id, captures, args, scope.as_ref()).0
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
                    let effects = self.effects.clone();
                    effects.other(self, path);
                    let what = "what a function from outside gives";
                    let why = self.g.cx.note(what);
                    let stops = self.g.cx.loose_truth(why);
                    self.stop_if(stops, what);
                    self.any(what, ret)
                }
            },
            Value::Either(both) => self.either(
                &both.when,
                |m| m.call_value(&both.then, args.clone(), ret),
                |m| m.call_value(&both.otherwise, args.clone(), ret),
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
        self.path = path.clone() & when;
        let a = then(self);
        let after = std::mem::replace(&mut self.cells, cells);
        self.path = path.clone() & !when;
        let b = otherwise(self);
        let other = self.cells.clone();
        self.cells = self.join_cells(when, &after, &other);
        self.path = path;
        self.join(when, a, b)
    }

    fn join_cells(&mut self, when: &Formula, a: &Cells, b: &Cells) -> Cells {
        if Rc::ptr_eq(a, b) {
            return a.clone();
        }
        let mut all = HashMap::new();
        let mut keys: Vec<_> = a.keys().chain(b.keys()).copied().collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            let (scope, _) = a.get(&key).or(b.get(&key)).expect("from one of them");
            let scope = scope.clone();
            let mut value = |cells: &Cells| match cells.get(&key) {
                Some((_, value)) => value.clone(),
                None => self.start_of(&scope, key.1),
            };
            let (x, y) = (value(a), value(b));
            let joined = self.join(when, x, y);
            all.insert(key, (scope, joined));
        }
        Rc::new(all)
    }

    /// The value of a cell before the code that runs changed it.
    fn start_of(&mut self, scope: &Scope, cell: CellId) -> Value {
        let cells = std::mem::take(&mut self.cells);
        let value = self.with_first_services(|m| m.cell(scope, cell));
        self.cells = cells;
        value
    }

    /// The value of a cell now.
    pub fn cell(&mut self, scope: &Scope, id: CellId) -> Value {
        let comp = &self.program.comps[scope.instance().comp];
        let cell = &comp.cells[id];
        let home = scope.home(cell.block);
        if let Some((_, value)) = self.cells.get(&(home.id(), id)) {
            return value.clone();
        }
        if let CellKind::Service(service, index) = cell.kind {
            return self.service_cell(service, index);
        }
        // While code has changed cells, what is computed from them isn't what it was.
        let changed = (!self.cells.is_empty() || self.have_services_changed())
            && matches!(cell.kind, CellKind::Computed(_) | CellKind::Let(_));
        if !changed {
            let known = home.0.values.borrow().get(&id).cloned();
            if let Some((value, issues)) = known {
                self.raise(&issues);
                return value;
            }
        }
        let (value, issues) = self.isolated(|m| m.start_value(&home, id));
        self.raise(&issues);
        if !changed {
            home.0
                .values
                .borrow_mut()
                .insert(id, (value.clone(), Rc::new(issues)));
        }
        value
    }

    fn start_value(&mut self, home: &Scope, id: CellId) -> Value {
        let instance = home.instance().clone();
        let cell = &self.program.comps[instance.comp].cells[id];
        match &cell.kind {
            CellKind::Computed(code) | CellKind::Let(code) => self.code(code, Some(home)),
            CellKind::Context(context) => {
                if let Some(value) = instance.around.contexts.get(context) {
                    return value.clone();
                }
                let context = &self.program.contexts[*context];
                self.outside_value(context.name.as_str(), context.ty)
            }
            CellKind::SelfWidth => Value::Num(self.instance_size(&instance, true)),
            CellKind::SelfHeight => Value::Num(self.instance_size(&instance, false)),
            CellKind::Environment(name) => self.environment_cell(*name, cell.ty),
            CellKind::Service(service, index) => self.service_cell(*service, *index),
            CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_) => {
                self.changing.push((home.clone(), id));
                self.outside_value(&instance.name(cell.name.as_str()), cell.ty)
            }
            CellKind::Prop | CellKind::Item | CellKind::Bound | CellKind::SlotParam => {
                self.outside_value(&instance.name(cell.name.as_str()), cell.ty)
            }
        }
    }

    /// Width or height of the root of an instance.
    pub fn instance_size(&mut self, instance: &Rc<Instance>, sideways: bool) -> Term {
        let slot = &instance.size[usize::from(!sideways)];
        if let Some(known) = slot.get() {
            return known.clone();
        }
        let name = instance.size_name(sideways);
        let size = match &self.origin {
            Origin::Example(leaves) => match leaves.get(&name) {
                Some(Leaf::Number(size)) => size.clone().into(),
                _ => Term::zero(),
            },
            Origin::Unknown => self.g.cx.real(&name, Range::from(0)),
        };
        slot.set(size.clone()).expect("not known yet");
        self.size_later(instance, sideways, size.clone());
        size
    }

    /// A fact about the window or the settings of the person who uses it.
    pub fn environment_cell(&mut self, name: Symbol, ty: TyId) -> Value {
        if let Some(value) = self.environment.cells.get(&name) {
            return value.clone();
        }
        let value = match name.as_str() {
            "window.width" => Value::Num(self.g.window.0.clone()),
            "window.height" => Value::Num(self.g.window.1.clone()),
            "dark" => Value::Bool(self.find_dark(ty)),
            other => self.outside_value(other, ty),
        };
        self.environment.cells.insert(name, value.clone());
        value
    }

    /// The themes that may be in use.
    pub fn themes(&mut self) -> Rc<Vec<(Formula, ThemeId)>> {
        if self.environment.themes.is_empty() {
            let mut all: Vec<ThemeId> = match &self.program.app {
                Some(app) => vec![app.theme, app.dark_theme],
                None => {
                    let all = self.program.themes.iter_enumerated();
                    all.map(|(id, _)| id).collect()
                }
            };
            all.dedup();
            let mut left = Formula::TRUE;
            let mut themes = Vec::new();
            for theme in all.iter().skip(1) {
                let name = self.program.themes[*theme].name;
                let bool = mosaic_ir::TypeTable::BOOL;
                let value = self.outside_value(&format!("theme {name}"), bool);
                let this = self.truth(&value);
                themes.push((left.clone() & &this, *theme));
                left = left & !this;
            }
            themes.extend(all.first().map(|theme| (left, *theme)));
            self.environment.themes = Rc::new(themes);
        }
        self.environment.themes.clone()
    }

    /// `dark` is the token `look.dark` of the theme in use.
    fn find_dark(&mut self, ty: TyId) -> Formula {
        let tokens = self.program.tokens.iter_enumerated();
        let token = tokens.into_iter().find(|(_, t)| t.name == "look.dark");
        let value = match token.map(|(id, _)| id) {
            Some(id) => self.token(id),
            None => self.outside_value("dark", ty),
        };
        self.truth(&value)
    }

    /// Whether the dark theme is in use.
    pub fn dark(&mut self) -> Formula {
        let value = self.environment_cell(Symbol::new("dark"), mosaic_ir::TypeTable::BOOL);
        self.truth(&value)
    }

    /// Sets a cell.
    pub fn write_cell(&mut self, scope: &Scope, id: CellId, value: Value) {
        let comp = &self.program.comps[scope.instance().comp];
        let home = scope.home(comp.cells[id].block);
        if comp.implements.is_some() {
            self.services_change();
        }
        let effects = self.effects.clone();
        effects.write(self, &home, id, &value);
        self.write_cell_quietly(&home, id, value);
    }

    fn write_cell_quietly(&mut self, scope: &Scope, id: CellId, value: Value) {
        let comp = &self.program.comps[scope.instance().comp];
        let home = scope.home(comp.cells[id].block);
        self.touched.push((home.clone(), id));
        Rc::make_mut(&mut self.cells).insert((home.id(), id), (home, value));
    }

    /// Cells that code has changed since the start, with their values now.
    pub fn written(&self) -> impl Iterator<Item = (&Scope, CellId, &Value)> {
        self.cells
            .iter()
            .map(|((_, cell), (scope, value))| (scope, *cell, value))
    }

    /// Forgets what code has changed.
    pub fn forget_written(&mut self) {
        self.cells = Rc::default();
        self.services.start_again();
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

    /// A token of the theme in use.
    pub fn token(&mut self, id: mosaic_ir::TokenId) -> Value {
        if let Some(value) = self.environment.tokens.get(&id.0) {
            return value.clone();
        }
        let token = &self.program.tokens[id];
        let (value, issues) = self.isolated(|m| {
            if let Some(derived) = &token.derived {
                return m.expr(derived, &mut Frame::default());
            }
            let themes = m.themes();
            if themes.is_empty() {
                return m.outside_value(token.name.as_str(), token.ty);
            }
            let program = m.program;
            let mut value: Option<Value> = None;
            for (when, theme) in themes.iter().rev() {
                let own = &program.themes[*theme].values[id];
                let own = m.expr(own, &mut Frame::default());
                value = Some(match value {
                    None => own,
                    Some(other) if other.is_same(&own) => own,
                    Some(other) => m.join(when, own, other),
                });
            }
            value.expect("one of them")
        });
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
        if is_larger_than(&self.path, LARGEST_PATH) {
            // Every condition from here on would repeat it.
            self.path = self.g.cx.name(&self.path);
        }
        self.steps < self.limits.steps
    }

    /// Says how many steps the solver may take for one statement.
    pub fn limit_solver(&mut self, steps: u64) {
        self.limits.solver[0] = steps;
        self.g.cx.solver.set_step_limit(steps);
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

    pub(crate) fn set(&mut self, id: LocalId, value: Value) {
        let index = id.0 as usize;
        if self.locals.len() <= index {
            self.locals.resize(index + 1, None);
        }
        self.locals[index] = Some(value);
    }
}
