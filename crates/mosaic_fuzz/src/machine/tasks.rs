//! Tasks: code that can wait.

use super::*;
use crate::eval::Outcome;
use crate::program::{ERROR, FAILED, LOAD, LOADING, READY, RESULT};
use std::rc::Rc;

/// All tasks.
#[derive(Default)]
pub struct Tasks<'p> {
    all: Vec<Task<'p>>,
    /// Those that go on in this turn, in order.
    pub(super) ready: Vec<TaskId>,
    /// Timers that aren't over, with the time at which they are due.
    pub(super) timers: Vec<Timer>,
    /// Work in the background that hasn't arrived, in the order in which it was started, with what comes out.
    works: Vec<(TaskId, Outcome)>,
    numbers: u64,
    /// The task whose code runs, and how much of its journal it has read.
    pub(super) current: Option<(TaskId, usize)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Timer {
    pub due: f64,
    pub number: u64,
    pub task: TaskId,
}

struct Task<'p> {
    owner: PlaceId,
    code: TaskCode<'p>,
    start: Frame,
    /// Everything that its code got from outside so far.
    journal: Vec<Value>,
    state: State,
    value: Value,
    /// The calls that it waits for, which belong to it.
    calls: Vec<TaskId>,
    /// What it waits for, whose values it gets.
    waits_for: Vec<TaskId>,
    /// Whether these are a tuple.
    is_tuple: bool,
    left: usize,
    awaiters: Vec<TaskId>,
    /// The `async computed` that gets the result: the instance and its position.
    told: Option<(PlaceId, usize)>,
    /// `defer`s in the outermost block of a mount that has ended, with their names.
    kept: Option<(Frame, Vec<&'p Block>)>,
    is_closing: bool,
}

#[derive(Clone, Copy)]
pub(super) enum TaskCode<'p> {
    Func(usize),
    Block(&'p Block),
    Mount(&'p Block),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Running,
    Waiting,
    Ready,
    Done,
    Cancelled,
}

/// Whether a block waits somewhere outside of its lambdas.
pub(super) fn waits(block: &Block) -> bool {
    use crate::walk::Visit;
    #[derive(Default)]
    struct Finds(bool);
    impl Visit for Finds {
        fn expr(&mut self, e: &Expr) {
            self.0 |= matches!(e.kind, Kind::Await(_));
        }
    }
    let mut finds = Finds::default();
    finds.walk_block(block);
    finds.0
}

impl<'p> Eval<'p> {
    /// Does something that isn't inside of the code: once, and when a task runs again, takes what
    /// it gave then.
    pub(super) fn outside(&mut self, act: impl FnOnce(&mut Self) -> Outcome) -> Outcome {
        let Some((task, at)) = self.tasks.current else {
            return act(self);
        };
        let this = &mut self.tasks.all[task];
        if let Some(value) = this.journal.get(at) {
            self.tasks.current = Some((task, at + 1));
            return Ok(value.clone());
        }
        if std::mem::take(&mut this.is_closing) {
            return Err(Exit::Cancel);
        }
        self.tasks.current = None;
        let value = act(self);
        self.tasks.current = Some((task, at + 1));
        let value = value?;
        self.tasks.all[task].journal.push(value.clone());
        Ok(value)
    }

    fn new_task(&mut self, owner: PlaceId, code: TaskCode<'p>, start: Frame) -> TaskId {
        self.tasks.all.push(Task {
            owner,
            code,
            start,
            journal: Vec::new(),
            state: State::Running,
            value: Value::Unit,
            calls: Vec::new(),
            waits_for: Vec::new(),
            is_tuple: false,
            left: 0,
            awaiters: Vec::new(),
            told: None,
            kept: None,
            is_closing: false,
        });
        self.tasks.all.len() - 1
    }

    /// "Start a task": it runs at once, up to its first wait.
    pub(super) fn start(
        &mut self,
        owner: PlaceId,
        code: TaskCode<'p>,
        frame: Frame,
        told: Option<(PlaceId, usize)>,
    ) -> Result<TaskId, Exit> {
        let task = self.new_task(owner, code, frame);
        self.tasks.all[task].told = told;
        self.instance(owner).tasks.push(task);
        self.go_on(task)?;
        if self.screen.places[owner].is_gone {
            self.cancel(task)?;
        }
        Ok(task)
    }

    /// Runs a task until it ends or waits.
    fn go_on(&mut self, task: TaskId) -> Result<(), Exit> {
        self.tasks.all[task].state = State::Running;
        match self.run_task(task) {
            Err(Exit::Wait) => {
                self.tasks.all[task].state = State::Waiting;
                Ok(())
            }
            Ok(value) => self.finish(task, value),
            Err(other) => Err(other),
        }
    }

    /// Runs the code of a task from its start.
    fn run_task(&mut self, task: TaskId) -> Outcome {
        let saved = self.tasks.current.replace((task, 0));
        let tracking = std::mem::take(&mut self.cells.tracking);
        let mut frame = self.tasks.all[task].start.clone();
        let program = self.program;
        let result = match self.tasks.all[task].code {
            TaskCode::Func(func) => self.body(
                &mut frame,
                program.funcs[func].body.as_ref().expect("a body"),
            ),
            TaskCode::Block(block) => self.block(&mut frame, block),
            TaskCode::Mount(block) => {
                let mut defers = Vec::new();
                match self.statements(&mut frame, block, &mut defers) {
                    Ok(_) | Err(Exit::Return(_)) => {
                        self.tasks.all[task].kept = Some((frame, defers));
                        Ok(Value::Unit)
                    }
                    Err(Exit::Cancel) => self.run_defers(&mut frame, defers).and(Err(Exit::Cancel)),
                    other => other,
                }
            }
        };
        self.cells.tracking = tracking;
        self.tasks.current = saved;
        match result {
            Err(Exit::Return(value)) => Ok(value),
            other => other,
        }
    }

    /// "T-End".
    fn finish(&mut self, id: TaskId, value: Value) -> Result<(), Exit> {
        let task = &mut self.tasks.all[id];
        (task.state, task.value) = (State::Done, value.clone());
        let (owner, told, has_kept) = (task.owner, task.told, task.kept.is_some());
        let awaiters = std::mem::take(&mut task.awaiters);
        let instance = self.instance(owner);
        instance.tasks.retain(|t| *t != id);
        if has_kept {
            instance.finished_mounts.push(id);
        }
        if let Some((of, load)) = told {
            self.loaded(of, load, value);
        }
        for awaiter in awaiters {
            let task = &mut self.tasks.all[awaiter];
            if task.state != State::Waiting {
                continue;
            }
            task.left -= 1;
            if task.left == 0 {
                task.state = State::Ready;
                self.tasks.ready.push(awaiter);
            }
        }
        Ok(())
    }

    /// Whether a task waits while there is work in the background, perhaps its own.
    pub(super) fn may_arrive(&self, task: TaskId) -> bool {
        self.tasks.all[task].state == State::Waiting && !self.tasks.works.is_empty()
    }

    fn loaded(&mut self, of: PlaceId, load: usize, value: Value) {
        let (cell, last) = {
            let load = &self.instance(of).loads[load];
            (load.cell, load.last)
        };
        let ready = |value: Value| Value::Enum(LOAD, READY, Rc::new(vec![value]));
        match value {
            Value::Enum(RESULT, ERROR, parts) => {
                self.set_cell(cell, Value::Enum(LOAD, FAILED, parts));
            }
            value => {
                let value = match value {
                    Value::Enum(RESULT, _, parts) => parts[0].clone(),
                    value => value,
                };
                self.set_cell(cell, ready(value.clone()));
                self.set_cell(last, Value::optional(Some(value)));
            }
        }
    }

    /// The value of an `async computed` that has just been started.
    pub(super) fn loading() -> Value {
        Value::Enum(LOAD, LOADING, Rc::new(Vec::new()))
    }

    /// "Cancel a task": from the inside out, the newest first.
    pub(super) fn cancel(&mut self, id: TaskId) -> Result<(), Exit> {
        let task = &mut self.tasks.all[id];
        if matches!(task.state, State::Done | State::Cancelled) {
            return Ok(());
        }
        assert!(task.state != State::Running, "a running task is cancelled");
        task.state = State::Cancelled;
        let (owner, calls) = (task.owner, std::mem::take(&mut task.calls));
        self.instance(owner).tasks.retain(|t| *t != id);
        for call in calls.into_iter().rev() {
            self.cancel(call)?;
        }
        self.tasks.timers.retain(|t| t.task != id);
        self.tasks.works.retain(|(task, _)| *task != id);
        self.tasks.ready.retain(|t| *t != id);
        self.tasks.all[id].is_closing = true;
        match self.run_task(id) {
            Err(Exit::Cancel) => Ok(()),
            Err(other) => Err(other),
            Ok(_) => panic!("a task that waited went on when it was cancelled"),
        }
    }

    /// Runs the `defer`s that a mount has kept.
    pub(super) fn run_kept(&mut self, id: TaskId) -> Result<(), Exit> {
        if let Some((mut frame, defers)) = self.tasks.all[id].kept.take() {
            let current = self.tasks.current.take();
            self.run_defers(&mut frame, defers)?;
            self.tasks.current = current;
        }
        Ok(())
    }

    /// Goes on with a task that waited, with what it waited for.
    pub(super) fn resume(&mut self, id: TaskId, given: Option<Value>) -> Result<(), Exit> {
        let value = given.unwrap_or_else(|| self.values(id));
        let task = &mut self.tasks.all[id];
        task.journal.push(value);
        task.calls.clear();
        self.go_on(id)
    }

    fn values(&self, id: TaskId) -> Value {
        let task = &self.tasks.all[id];
        let mut values = task
            .waits_for
            .iter()
            .map(|t| self.tasks.all[*t].value.clone());
        if task.is_tuple {
            Value::Tuple(Rc::new(values.collect()))
        } else {
            values.next().expect("it waits for one")
        }
    }

    /// The first work that was started in the background arrives, in a turn of its own. False if there is none.
    pub(super) fn arrive(&mut self) -> Result<bool, Exit> {
        if self.tasks.works.is_empty() {
            return Ok(false);
        }
        let (task, result) = self.tasks.works.remove(0);
        let value = result?;
        self.turn(|this| this.resume(task, Some(value)))?;
        Ok(true)
    }

    /// A new timer for the task that runs.
    fn sleep(&mut self, task: TaskId, time: f64) {
        self.tasks.numbers += 1;
        let due = self.screen.time + if time.is_nan() { 0.0 } else { time.max(0.0) };
        self.tasks.timers.push(Timer {
            due,
            number: self.tasks.numbers,
            task,
        });
    }

    /// `await e`.
    pub fn await_(&mut self, f: &mut Frame, e: &Expr) -> Outcome {
        if let Kind::Sleep(time) = &e.kind {
            let time = self.eval(f, time)?.as_float();
            let (task, _) = self.tasks.current.expect("only tasks wait");
            return self.outside(|this| {
                this.sleep(task, time);
                Err(Exit::Wait)
            });
        }
        if let Kind::Background(work) = &e.kind {
            let (task, _) = self.tasks.current.expect("only tasks wait");
            return self.outside(|this| {
                // It has the values of now, so it can be done now. If it stops, that is on arrival.
                let work = this.eval(f, work)?;
                let result = match this.apply(&work, Vec::new()) {
                    Err(Exit::Fuel) => return Err(Exit::Fuel),
                    result => result,
                };
                this.tasks.works.push((task, result));
                Err(Exit::Wait)
            });
        }
        let (parts, is_tuple) = match &e.kind {
            Kind::Tuple(parts) => (&parts[..], true),
            _ => (std::slice::from_ref(e), false),
        };
        // Each call is started before the arguments of the next one are evaluated.
        let mut tasks = Vec::new();
        let mut calls = Vec::new();
        for part in parts {
            let task = if let Kind::Var(_) = part.kind {
                self.eval(f, part)?
            } else {
                let started = self.start_async(f, part, true, None)?;
                calls.push(started.clone());
                started
            };
            let Value::Task(task) = task else {
                panic!("await of {task:?}")
            };
            tasks.push(task);
        }
        let (current, _) = self.tasks.current.expect("only tasks wait");
        self.outside(|this| {
            let left: Vec<TaskId> = tasks
                .iter()
                .copied()
                .filter(|t| this.tasks.all[*t].state != State::Done)
                .collect();
            let task = &mut this.tasks.all[current];
            (task.is_tuple, task.left) = (is_tuple, left.len());
            task.waits_for = tasks;
            task.calls = calls
                .iter()
                .map(|t| {
                    if let Value::Task(t) = t {
                        *t
                    } else {
                        unreachable!()
                    }
                })
                .collect();
            if left.is_empty() {
                task.calls.clear();
                return Ok(this.values(current));
            }
            for task in left {
                this.tasks.all[task].awaiters.push(current);
            }
            Err(Exit::Wait)
        })
    }

    /// `spawn e`.
    pub fn spawn(&mut self, f: &mut Frame, e: &Expr) -> Outcome {
        self.start_async(f, e, false, None)
    }

    /// Starts the call of an `async computed`.
    pub(super) fn start_loading(
        &mut self,
        f: &mut Frame,
        e: &Expr,
        told: (PlaceId, usize),
    ) -> Result<TaskId, Exit> {
        match self.start_async(f, e, false, Some(told))? {
            Value::Task(task) => Ok(task),
            other => panic!("a call gave {other:?}"),
        }
    }

    /// Evaluates the arguments of a call of an async function, and nothing else.
    pub(super) fn try_arguments(&mut self, f: &mut Frame, e: &Expr) -> Result<(), Exit> {
        match &e.kind {
            Kind::Call { func, args, .. } | Kind::Method { func, args, .. } => {
                self.arguments(f, args, *func).map(drop)
            }
            other => panic!("{other:?} isn't a call of an async function"),
        }
    }

    /// Evaluates the arguments of a call of an async function and starts it.
    fn start_async(
        &mut self,
        f: &mut Frame,
        e: &Expr,
        is_awaited: bool,
        told: Option<(PlaceId, usize)>,
    ) -> Outcome {
        match &e.kind {
            Kind::Call { func, args, .. } => {
                let args = self.arguments(f, args, *func)?;
                self.start_in(f, *func, args, is_awaited, f.this, told)
            }
            Kind::Method { on, func, args } => {
                let Kind::Consumed(part) = on.kind else {
                    panic!("async functions belong to modules, components and services")
                };
                let args = self.arguments(f, args, *func)?;
                let Link::Service(service) = self.link(f, part) else {
                    panic!("a context has no functions")
                };
                let func = self.function_like(service, *func);
                let frame = Frame {
                    this: Some(service),
                    ..f.clone()
                };
                // The instance with an `async computed` waits for its call.
                let by = if told.is_some() {
                    f.this
                } else {
                    Some(service)
                };
                self.start_in(&frame, func, args, is_awaited, by, told)
            }
            other => panic!("{other:?} isn't a call of an async function"),
        }
    }

    /// Starts an async function of the module or component.
    pub fn start_call(&mut self, f: &Frame, func: usize, args: Vec<Value>) -> Outcome {
        self.start_in(f, func, args, false, f.this, None)
    }

    /// Starts an async function, whose task belongs to `by` if no task awaits it.
    pub(super) fn start_in(
        &mut self,
        f: &Frame,
        func: usize,
        args: Vec<Value>,
        is_awaited: bool,
        by: Option<PlaceId>,
        told: Option<(PlaceId, usize)>,
    ) -> Outcome {
        let declared = &self.program.funcs[func];
        let names = declared
            .params
            .iter()
            .map(|p| p.name.expect("parameters have names"));
        let frame = Frame {
            vars: names.zip(args).collect(),
            this: f.this,
            result: Some(declared.result.clone()),
            ..Frame::default()
        };
        let awaited_by = self
            .tasks
            .current
            .map(|(task, _)| self.tasks.all[task].owner)
            .filter(|_| is_awaited);
        self.outside(|this| {
            if let Some(owner) = awaited_by {
                let task = this.new_task(owner, TaskCode::Func(func), frame);
                this.go_on(task)?;
                return Ok(Value::Task(task));
            }
            let owner = by.expect("tasks belong to an instance");
            Ok(Value::Task(this.start(
                owner,
                TaskCode::Func(func),
                frame,
                told,
            )?))
        })
    }
}
