//! Runs a component step by step, in the interpreter and in a [world](super::world) that does what it is told.
//!
//! The solver finds a way to a state in the model. What counts is this: a run in which every step does what was planned.

#[cfg(test)]
pub(super) mod random;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;

use mosaic_abi::{EventId, PropId, Role};
use mosaic_interp::foreign::Name;
use mosaic_interp::platform::{Answer, OperationId, Platform, Request};
use mosaic_interp::testing::items;
use mosaic_interp::value::Value;
use mosaic_interp::{Code as Stop, Look, Options, Runtime, Str, Trap};
use mosaic_ir::{CellId, CompId, ContextId, Dim, FuncId, Program, ServiceId, TyId};
use mosaic_scene::{
    AssistAction, Button, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction,
    PointerKind, Scene, Size, Value as Setting,
};

use super::follow::name_of_method;
use super::values::Fixed;
use super::world::{ASKS, CELL, CONTEXT, GIVES, LATER, NUMBER, SHOW, in_world, mark, own_cells};

/// Steps of the interpreter that a run may take.
const MOST_STEPS: u64 = 20_000_000;

/// Where nothing of the component is.
const OUTSIDE: Point = Point {
    x: -1000.0,
    y: -1000.0,
};

/// The least time between two things that people or services do while something waits for a time, in ms.
const MOMENT: f64 = 1.0;

/// Time between two frames, in ms.
const FRAME: f64 = 16.0;

/// What a component is given.
#[derive(Clone, Default, Debug)]
pub(super) struct Given {
    pub props: Vec<(CellId, Fixed)>,
    pub contexts: Vec<(ContextId, Fixed)>,
    pub services: Vec<((ServiceId, u32), Fixed)>,
    /// The size of the window in px.
    pub size: [f64; 2],
    /// The tag of the language of the person.
    pub language: String,
    pub dark: bool,
    pub reduced_motion: bool,
    /// The size of text that the person wants, a step of [`mosaic_abi::TEXT_SIZES`].
    pub text_size: u8,
    pub can_hover: bool,
    pub rtl: bool,
    /// Whether the window can be seen, and whether it has the keyboard.
    pub visible: bool,
    pub active: bool,
    pub full_screen: bool,
}

/// A step as it is planned.
#[derive(Clone, Debug)]
pub(super) struct Planned {
    pub does: Does,
    /// The calls of services, in order.
    pub calls: Vec<PlannedCall>,
    /// The cells afterwards.
    pub cells: Vec<Fixed>,
}

/// What brings a step about.
#[derive(Clone, Debug)]
pub(super) enum Does {
    /// The component is made.
    Start,
    /// It appears on the screen.
    Frame,
    Event {
        event: EventId,
        /// Where the view is written: see [`mark`].
        view: String,
        /// Which of those that are written there.
        which: usize,
        args: Vec<Fixed>,
    },
    /// Functions of services answer, one after the other. The program goes on after the last of them.
    Answers(Vec<(FuncId, Fixed)>),
    /// Time passes.
    Time,
    /// A work in the background has its value.
    Work,
}

/// A call as it is planned.
#[derive(Clone, Debug)]
pub(super) struct PlannedCall {
    pub method: FuncId,
    /// The answer, if it is there at once.
    pub answer: Option<Fixed>,
    /// It could have come later.
    pub is_early: bool,
}

/// What came out of a run.
#[derive(Clone, Debug)]
pub(super) struct Done {
    /// What a person does and what services answer in each step, in words.
    pub steps: Vec<Vec<String>>,
    /// The state after each step.
    pub states: Vec<Real>,
    /// Why there are no more of them, if some are missing.
    pub failed: Option<Failed>,
}

/// The cells in a state of a run.
#[derive(Clone, PartialEq, Default, Debug)]
pub(super) struct Real {
    /// Those of the component.
    pub cells: Vec<Fixed>,
    /// Those of components inside, if they are the same in all instances that there have been.
    pub inside: HashMap<CompId, Vec<Fixed>>,
}

/// Why there is no such run.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Failed {
    /// Something in it can't be tried.
    Untried(String),
    /// The program did something else in this step.
    Else(usize),
}

/// A program that is ready to be tried.
pub(super) struct Stage {
    program: Rc<Program>,
    comp: CompId,
    /// The cells of every component that are shown.
    cells: Vec<Vec<CellId>>,
}

/// What the world knows.
#[derive(Default)]
struct World {
    /// Values of contexts and cells of services, by the names of the functions that give them.
    values: HashMap<String, Value>,
    /// The next calls, with the answers that are there at once.
    plan: VecDeque<(FuncId, Option<Value>)>,
    /// The answer for a call that was just made.
    answer: Option<Value>,
    /// Calls that were made in this step.
    calls: Vec<FuncId>,
    /// Calls that nobody has answered yet.
    open: Vec<(OperationId, FuncId)>,
    /// The program asked for something that has no answer in the plan.
    is_surprised: bool,
    /// What the cells of each instance were when it showed them last: by component, and in the order in which the instances were made.
    cells: HashMap<CompId, BTreeMap<i64, Vec<Value>>>,
    /// How many instances were made.
    made: i64,
    /// Answers and values are random, instead of planned.
    #[cfg(test)]
    chance: Option<random::Chance>,
}

impl World {
    fn surprise(&mut self, name: &str) -> Trap {
        self.is_surprised = true;
        Trap::new(Stop::Unsupported, format!("`{name}` wasn't planned"))
    }
}

struct Shared {
    world: Rc<RefCell<World>>,
    language: String,
}

impl Platform for Shared {
    fn random(&mut self) -> f64 {
        0.5
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        // Nobody ever answers anything else.
        if let Request::Foreign { function, .. } = request
            && let Some(func) = number_after(function.name, LATER)
        {
            self.world.borrow_mut().open.push((id, FuncId(func)));
        }
        Ok(())
    }

    fn cancel(&mut self, id: OperationId) {
        self.world
            .borrow_mut()
            .open
            .retain(|(known, _)| *known != id);
    }

    fn stored(&mut self, _: &str) -> Option<Str> {
        None
    }

    fn store(&mut self, _: &str, _: Option<&Str>) {}

    fn copy_text(&mut self, _: &str) -> bool {
        true
    }

    fn name(&self) -> &str {
        "linux"
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, _: &str) {}

    fn foreign(&mut self, function: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        let mut world = self.world.borrow_mut();
        let name = function.name;
        if name == NUMBER {
            world.made += 1;
            return Ok(Value::Int(world.made));
        }
        if let (Some(comp), Some((Value::Int(instance), cells))) =
            (number_after(name, SHOW), arguments.split_first())
        {
            #[cfg(test)]
            if let Some(chance) = &mut world.chance {
                chance.show(CompId(comp), *instance, cells);
            }
            let instances = world.cells.entry(CompId(comp)).or_default();
            instances.insert(*instance, cells.to_vec());
            return Ok(Value::Bool(false));
        }
        if let Some(func) = number_after(name, ASKS) {
            let func = FuncId(func);
            #[cfg(test)]
            if let Some(chance) = &mut world.chance {
                let answer = chance.answer(func, arguments);
                world.answer = answer;
                return Ok(Value::Bool(world.answer.is_some()));
            }
            world.calls.push(func);
            let planned = world.plan.pop_front();
            let planned = planned.filter(|(method, _)| *method == func);
            world.answer = planned.ok_or_else(|| world.surprise(name))?.1;
            return Ok(Value::Bool(world.answer.is_some()));
        }
        if name.starts_with(GIVES) {
            return world.answer.take().ok_or_else(|| world.surprise(name));
        }
        let value = world.values.get(name).cloned();
        value.ok_or_else(|| world.surprise(name))
    }
}

fn number_after(name: &str, start: &str) -> Option<u32> {
    name.strip_prefix(start)?.parse().ok()
}

impl Stage {
    /// Makes a program ready. `contexts` have other values than their defaults.
    pub fn new(program: &Program, comp: CompId, contexts: &[ContextId]) -> Self {
        Self {
            program: Rc::new(in_world(program, contexts)),
            comp,
            cells: program.comps.iter().map(own_cells).collect(),
        }
    }

    /// Does what is planned, as long as the program makes the calls of the plan. What its cells are is up to the program: the model may know
    /// less about them.
    pub fn run(&self, given: &Given, plan: &[Planned]) -> Done {
        let mut done = Done {
            steps: Vec::new(),
            states: Vec::new(),
            failed: None,
        };
        done.failed = self.try_all(given, plan, &mut done).err();
        done
    }

    fn try_all(&self, given: &Given, plan: &[Planned], done: &mut Done) -> Result<(), Failed> {
        let program = &*self.program;
        let mut run = Run::new(self, given)?;
        for (index, step) in plan.iter().enumerate() {
            {
                let mut world = run.world.borrow_mut();
                world.calls.clear();
                world.plan.clear();
                for call in &step.calls {
                    let ret = program.funcs[call.method].ret;
                    let answer = match &call.answer {
                        Some(answer) => Some(to_interp(program, answer, ret)?),
                        None => None,
                    };
                    world.plan.push_back((call.method, answer));
                }
            }
            let mut words = run.step(step, given).map_err(|failed| match failed {
                Failed::Else(_) => run.failed(index),
                other => other,
            })?;
            for call in &step.calls {
                if let Some(answer) = &call.answer
                    && call.is_early
                {
                    words.push(format!("{} at once", self.answers(call.method, answer)));
                }
            }
            if !run.is_as_planned(step) {
                return Err(run.failed(index));
            }
            let mut state = run.state();
            // What the screen brings about by itself has to be planned.
            let next = plan.get(index + 1);
            if !matches!(next, Some(next) if matches!(next.does, Does::Frame)) {
                run.frame();
                let before = std::mem::replace(&mut state, run.state());
                if !run.is_as_planned(step) || before.cells != state.cells {
                    return Err(run.failed(index));
                }
            }
            done.steps.push(words);
            done.states.push(state);
        }
        Ok(())
    }

    fn answers(&self, method: FuncId, value: &Fixed) -> String {
        let program = &*self.program;
        let func = &program.funcs[method];
        let name = name_of_method(program, method);
        match value {
            Fixed::Void => format!("{name} answers"),
            _ => format!("{name} answers {}", value.shown(program, func.ret)),
        }
    }
}

fn to_interp(program: &Program, value: &Fixed, ty: TyId) -> Result<Value, Failed> {
    value.to_interp(program, ty).ok_or_else(|| {
        Failed::Untried(format!(
            "it needs a value of the type `{}`",
            mosaic_ir::print::ty(program, ty)
        ))
    })
}

struct Run<'a> {
    stage: &'a Stage,
    runtime: Runtime,
    world: Rc<RefCell<World>>,
    window: u32,
    now: f64,
}

impl<'a> Run<'a> {
    fn new(stage: &'a Stage, given: &Given) -> Result<Self, Failed> {
        if !given.visible || !given.active {
            return Err(Failed::Untried(
                "it needs a window that nobody looks at".to_owned(),
            ));
        }
        if given.full_screen {
            return Err(Failed::Untried(
                "it needs a window that fills the screen".to_owned(),
            ));
        }
        let program = &*stage.program;
        let mut world = World::default();
        for (context, value) in &given.contexts {
            let value = to_interp(program, value, program.contexts[*context].ty)?;
            world
                .values
                .insert(format!("{CONTEXT}{}", context.0), value);
        }
        for ((service, cell), value) in &given.services {
            let ty = program.services[*service].cells[*cell as usize].1;
            let value = to_interp(program, value, ty)?;
            world
                .values
                .insert(format!("{CELL}{} {cell}", service.0), value);
        }
        let world = Rc::new(RefCell::new(world));
        let options = Options {
            step_limit: Some(MOST_STEPS),
            look: Look {
                dark: given.dark,
                reduced_motion: given.reduced_motion,
                rtl: Some(given.rtl),
                can_hover: given.can_hover,
                text_size: given.text_size,
                // Only colors are others there.
                high_contrast: false,
            },
            ..Options::default()
        };
        let platform = Box::new(Shared {
            world: world.clone(),
            language: given.language.clone(),
        });
        let mut runtime = Runtime::new(stage.program.clone(), platform, options);
        // When they arrive is a step of its own.
        runtime.hold_works();
        Ok(Self {
            stage,
            runtime,
            world,
            window: 0,
            now: 0.0,
        })
    }

    fn scene(&mut self) -> &mut Scene {
        self.runtime.window_scene(self.window)
    }

    fn frame(&mut self) {
        self.runtime.frame(self.window, self.now);
    }

    fn input(&mut self, input: Input) {
        self.runtime.input(self.window, input);
    }

    /// The cells as they are now.
    fn state(&self) -> Real {
        let world = self.world.borrow();
        let mut state = Real::default();
        for (comp, instances) in &world.cells {
            let mut all = instances.values().map(|cells| self.fixed(*comp, cells));
            let first = all.next().unwrap_or_default();
            if *comp == self.stage.comp {
                // It was made before everything inside.
                state.cells = first;
            } else if all.all(|other| other == first) {
                state.inside.insert(*comp, first);
            }
        }
        state
    }

    fn fixed(&self, comp: CompId, cells: &[Value]) -> Vec<Fixed> {
        let program = &*self.stage.program;
        let ids = &self.stage.cells[comp.0 as usize];
        let types = ids.iter().map(|id| program.comps[comp].cells[*id].ty);
        let cells = types.zip(cells);
        cells
            .map(|(ty, value)| Fixed::from_interp(program, ty, value))
            .collect()
    }

    /// Why a step isn't as planned.
    fn failed(&self, step: usize) -> Failed {
        match self.runtime.stopped() {
            Some(trap) if trap.code() == Stop::Unsupported && !self.world.borrow().is_surprised => {
                Failed::Untried(format!("the interpreter can't run it: {}", trap.message()))
            }
            _ => Failed::Else(step),
        }
    }

    /// Whether the last step made the calls that were planned, and no others.
    fn is_as_planned(&self, step: &Planned) -> bool {
        if self.runtime.stopped().is_some() {
            return false;
        }
        let world = self.world.borrow();
        let planned = step.calls.iter().map(|call| call.method);
        world.calls.iter().copied().eq(planned)
    }

    /// Does one step, and says in words what that was.
    fn step(&mut self, step: &Planned, given: &Given) -> Result<Vec<String>, Failed> {
        let program = self.stage.program.clone();
        match &step.does {
            Does::Start => {
                let comp = &program.comps[self.stage.comp];
                let mut props = Vec::new();
                for (cell, value) in &given.props {
                    let ty = comp.cells[*cell].ty;
                    match to_interp(&program, value, ty) {
                        Ok(value) => props.push((*cell, value)),
                        Err(failed) => {
                            // The default will do if nothing is known about it.
                            let mut all = comp.props.iter();
                            let has_default =
                                all.any(|prop| prop.cell == *cell && prop.default.is_some());
                            if *value != Fixed::Other || !has_default {
                                return Err(failed);
                            }
                        }
                    }
                }
                let window = self.runtime.open(self.stage.comp, props);
                self.window = window.ok_or(Failed::Else(0))?;
                let [width, height] = given.size.map(|size| size as f32);
                self.input(Input::Resize {
                    size: Size::new(width, height),
                    scale: 1.0,
                    insets: [0.0; 4],
                });
                Ok(Vec::new())
            }
            Does::Frame => {
                self.frame();
                Ok(Vec::new())
            }
            Does::Event {
                event,
                view,
                which,
                args,
            } => {
                self.moment();
                let node = self.find(view, *which).ok_or(Failed::Else(0))?;
                let name = name_of(self.scene(), node);
                Ok(vec![self.event(*event, node, &name, args)?])
            }
            Does::Answers(all) => {
                self.moment();
                let mut words = Vec::new();
                for (method, value) in all {
                    let id = {
                        let open = &self.world.borrow().open;
                        let found = open.iter().position(|(_, func)| func == method);
                        found.ok_or(Failed::Else(0))?
                    };
                    let (id, _) = self.world.borrow_mut().open.remove(id);
                    let answer = to_interp(&program, value, program.funcs[*method].ret)?;
                    words.push(self.stage.answers(*method, value));
                    self.runtime.finished(id, Answer::Foreign(Ok(answer)));
                }
                Ok(words)
            }
            Does::Work => {
                self.moment();
                if !self.runtime.finish_work() {
                    return Err(Failed::Else(0));
                }
                Ok(vec!["the work in the background is done".into()])
            }
            Does::Time => {
                let before = self.now;
                match self.runtime.wake_at() {
                    Some(at) if at > self.now => {
                        self.now = at;
                        self.runtime.wake(at);
                    }
                    Some(_) => {
                        self.now += FRAME;
                        self.frame();
                    }
                    None => return Err(Failed::Else(0)),
                }
                let time = mosaic_ir::const_intrinsics::dimension_to_string(
                    Dim::Duration,
                    self.now - before,
                );
                Ok(vec![format!("wait {time}")])
            }
        }
    }

    /// Lets a moment pass if a task waits for a time, so that what starts to wait next isn't due together with it.
    fn moment(&mut self) {
        let next = self.now + MOMENT;
        if self.runtime.wake_at().is_some_and(|at| at > next) {
            self.now = next;
            self.runtime.wake(next);
        }
    }

    /// The views that are written at one place, in the order in which they are on the screen.
    fn find(&mut self, view: &str, which: usize) -> Option<NodeId> {
        let scene = self.scene();
        let mut left = vec![scene.root()];
        let mut found = Vec::new();
        while let Some(node) = left.pop() {
            if let Setting::Str(text) = scene.prop(node, PropId::Hint)
                && text.as_str() == view
            {
                found.push(node);
            }
            let from = left.len();
            left.extend(scene.children(node));
            left[from..].reverse();
        }
        found.get(which).copied()
    }

    /// Uses a view as a person does.
    fn event(
        &mut self,
        event: EventId,
        node: NodeId,
        name: &str,
        args: &[Fixed],
    ) -> Result<String, Failed> {
        let assist = |action| Input::Assist {
            node: node.to_u64(),
            action,
        };
        let press = |named| Input::Key {
            time: 0.0,
            key: Key {
                named,
                ..Key::default()
            },
        };
        match event {
            EventId::Click => {
                self.input(assist(AssistAction::Press));
                Ok(format!("click {name}"))
            }
            EventId::Change => {
                let [Fixed::Text(text), ..] = args else {
                    return Err(Failed::Untried("it needs a change that isn't text".into()));
                };
                self.input(assist(AssistAction::SetText(text.as_str().into())));
                Ok(format!("type {} {text:?}", short(name)))
            }
            EventId::SelectionChange => {
                let place = |end: &Fixed| match end {
                    Fixed::Number(place) => u32::try_from(place.to_i64()?).ok(),
                    _ => None,
                };
                let (from, to) = match args {
                    [Fixed::Parts(range)] => match &range[..] {
                        [start, end, Fixed::Truth(true)] => (place(end), place(start)),
                        [start, end, ..] => (place(start), place(end)),
                        _ => (None, None),
                    },
                    _ => (None, None),
                };
                let (Some(from), Some(to)) = (from, to) else {
                    return Err(Failed::Untried("it needs an unusual selection".into()));
                };
                self.input(assist(AssistAction::Focus));
                let [from, to] = [from, to].map(|at| self.scene().place_in_field(at));
                self.input(Input::Select(from, to));
                Ok(format!("select {from} to {to} in {name}"))
            }
            EventId::Submit => {
                self.input(assist(AssistAction::Focus));
                self.input(press(NamedKey::Enter));
                Ok(format!("press enter in {name}"))
            }
            EventId::Dismiss => {
                self.input(press(NamedKey::Escape));
                Ok("press escape".into())
            }
            EventId::Focus => {
                self.input(assist(AssistAction::Focus));
                Ok(format!("focus {name}"))
            }
            EventId::Blur => {
                let has_focus = self.has_focus(node);
                if !has_focus {
                    self.input(assist(AssistAction::Focus));
                }
                // A finger, so that the mouse stays where it is.
                for action in [PointerAction::Down, PointerAction::Up] {
                    self.point(action, OUTSIDE, PointerKind::Touch, Button::Primary);
                }
                Ok(if has_focus {
                    format!("leave {name}")
                } else {
                    format!("focus {name} and leave it")
                })
            }
            EventId::Increment | EventId::Decrement => {
                let is_more = event == EventId::Increment;
                self.input(assist(if is_more {
                    AssistAction::Increment
                } else {
                    AssistAction::Decrement
                }));
                let what = if is_more { "increase" } else { "decrease" };
                Ok(format!("{what} {name}"))
            }
            EventId::Hover => {
                let is_over = args.first() != Some(&Fixed::Truth(false));
                self.pointer(node, is_over, &[PointerAction::Move], Button::Primary)?;
                Ok(if is_over {
                    format!("point at {name}")
                } else {
                    format!("point away from {name}")
                })
            }
            EventId::PointerDown => {
                self.pointer(node, true, &[PointerAction::Down], Button::Primary)?;
                Ok(format!("press {name}"))
            }
            EventId::PointerUp => {
                self.pointer(node, true, &[PointerAction::Up], Button::Primary)?;
                Ok(format!("release {name}"))
            }
            EventId::DoubleClick => {
                let twice = [PointerAction::Down, PointerAction::Up].repeat(2);
                self.pointer(node, true, &twice, Button::Primary)?;
                Ok(format!("double-click {name}"))
            }
            EventId::ContextMenu => {
                let once = [PointerAction::Down, PointerAction::Up];
                self.pointer(node, true, &once, Button::Secondary)?;
                Ok(format!("right-click {name}"))
            }
            _ => Err(Failed::Untried(format!(
                "it needs the event `{}`",
                event.name()
            ))),
        }
    }

    /// Does something with the mouse, in the middle of a view or outside of the window.
    fn pointer(
        &mut self,
        node: NodeId,
        is_over: bool,
        actions: &[PointerAction],
        button: Button,
    ) -> Result<(), Failed> {
        let scene = self.scene();
        let place = scene.visible_part(node).ok_or(Failed::Else(0))?;
        let mut position = Point::new(
            place.0.x + place.1.width / 2.0,
            place.0.y + place.1.height / 2.0,
        );
        if !is_over {
            position = OUTSIDE;
        }
        for action in actions {
            self.point(*action, position, PointerKind::Mouse, button);
        }
        Ok(())
    }

    fn point(&mut self, action: PointerAction, at: Point, kind: PointerKind, button: Button) {
        self.input(Input::Pointer {
            time: self.now,
            action,
            position: at,
            kind,
            id: i32::from(kind == PointerKind::Touch),
            button,
            pressure: 1.0,
            modifiers: Modifiers::default(),
        });
    }

    /// Whether a view or something inside of it has the keyboard.
    fn has_focus(&mut self, node: NodeId) -> bool {
        let scene = self.scene();
        let mut up = std::iter::successors(scene.focused(), |node| scene.parent(*node));
        up.any(|around| around == node)
    }
}

/// What a person calls a view: `button "Pay"`.
fn name_of(scene: &Scene, node: NodeId) -> String {
    let all = items(scene);
    let Some(item) = all.iter().find(|item| item.node == node) else {
        return scene.kind(node).map_or("a view", |kind| kind.name()).into();
    };
    let role = match item.role {
        Role::None => "view".to_owned(),
        role => role.name().replace('_', " "),
    };
    if item.label.is_empty() {
        role
    } else {
        format!("{role} {:?}", item.label)
    }
}

/// `"New item"` of `text field "New item"`.
fn short(name: &str) -> &str {
    name.find('"').map_or(name, |at| &name[at..])
}

/// Which component a view belongs to, and what it is called there.
pub(super) fn view_named(comp: CompId, path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    mark(comp, name.split('[').next().unwrap_or(name))
}
