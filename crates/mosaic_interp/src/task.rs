//! Calls of `async` functions.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

use mosaic_ir::FuncId;

use crate::instance::Scope;
use crate::intrinsics::Finish;
use crate::platform::OperationId;
use crate::stack::Saved;
use crate::{Closure, List, Value};

/// A call of an `async` function that runs, waits, or has ended.
pub struct Task {
    /// The instance that it belongs to. It is cancelled with it.
    pub(crate) owner: Option<Rc<Scope>>,
    pub(crate) state: Cell<State>,
    /// The result, when it is done.
    pub(crate) value: RefCell<Value>,
    /// The calls that it waits for, and that are its own.
    pub(crate) calls: RefCell<Vec<Rc<Task>>>,
    /// For how many tasks it still waits.
    pub(crate) left: Cell<u32>,
    pub(crate) awaiters: RefCell<Vec<Rc<Task>>>,
    /// What it waits for outside of the program.
    pub(crate) pending: RefCell<Option<Pending>>,
    /// Which value register gets the result of that.
    pub(crate) result_at: Cell<u16>,
    /// It is one of the calls of another task.
    pub(crate) is_awaited: Cell<bool>,
    /// It is the body of a test, or one of its calls: outside of all turns. What a test starts with `spawn` isn't.
    pub(crate) is_outside: Cell<bool>,
    /// The `map_async` that it runs.
    pub(crate) map: RefCell<Option<Rc<MapAsync>>>,
    /// How far the `first` is that it runs.
    pub(crate) first: RefCell<First>,
    /// Who else wants to know the result.
    pub(crate) told: Cell<Told>,
    pub(crate) body: RefCell<Body>,
}

/// How far a task is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State {
    Running,
    Waiting,
    /// In the queue.
    Ready,
    Done,
    Cancelled,
}

/// What goes on when a task is resumed.
#[derive(Default)]
pub(crate) enum Body {
    #[default]
    Nothing,
    /// A frame of the stack.
    Code(Saved),
    /// One of the calls in `map_async` after the other: the one that it waits for, with its position.
    Worker(Rc<MapAsync>, usize, Rc<Task>),
    /// A `mount` that has ended: its `defer`s.
    Defers(Saved),
}

/// What a task waits for outside of the program.
pub(crate) enum Pending {
    /// The number of a timer.
    Timer(u64),
    /// Nothing, but it goes on in a later turn.
    Known(u64),
    /// It is a work in the background, with this number.
    Work(u64),
    /// This function has to give `true`: `until`.
    Until(Rc<Closure>),
    /// Somebody has to want to close its window: `window.closing`.
    Closing,
    /// The next frame of the display.
    Frame {
        /// The time of the call.
        since: f64,
        /// The time of the last frame before it.
        last: f64,
    },
    /// What makes the result of its answer, and for which function.
    Operation(OperationId, Finish, FuncId),
}

/// Who wants to know the result besides those who wait.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Told {
    #[default]
    Nobody,
    /// The `async computed` with this number in its owner.
    Load(u32),
    /// It is no call of its own, but keeps the value of a function that is [worked out once](crate::value::Callee::Once).
    Once,
}

/// `first(a, b)` of `std.tasks`
#[derive(Default)]
pub(crate) enum First {
    #[default]
    No,
    /// One of its calls is enough to go on.
    Waits,
    Won(Value),
}

/// `items.map_async(change, at_once)`
pub(crate) struct MapAsync {
    pub workers: RefCell<Vec<Rc<Task>>>,
    pub items: List,
    pub change: Rc<Closure>,
    pub next: Cell<usize>,
    pub results: RefCell<Vec<Value>>,
}

impl Task {
    pub(crate) fn new(owner: Option<Rc<Scope>>) -> Rc<Self> {
        Rc::new(Self {
            owner,
            state: Cell::new(State::Running),
            value: RefCell::default(),
            calls: RefCell::default(),
            left: Cell::new(0),
            awaiters: RefCell::default(),
            pending: RefCell::default(),
            result_at: Cell::new(0),
            is_awaited: Cell::new(false),
            is_outside: Cell::new(false),
            map: RefCell::default(),
            first: RefCell::default(),
            told: Cell::default(),
            body: RefCell::default(),
        })
    }

    /// A call that `caller` waits for, and that is cancelled with it.
    pub(crate) fn call_of(caller: &Self) -> Rc<Self> {
        let task = Self::new(caller.owner.clone());
        task.is_awaited.set(true);
        task.is_outside.set(caller.is_outside.get());
        caller.calls.borrow_mut().push(task.clone());
        task
    }

    pub(crate) fn is_done(&self) -> bool {
        self.state.get() == State::Done
    }
}

impl fmt::Debug for Task {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a task that is {:?}", self.state.get())
    }
}
