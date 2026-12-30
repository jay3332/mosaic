//! How components, services and tasks run: the algorithms of the chapters on execution and on
//! async, one function each.
//!
//! This follows `spec/model/turns.py` closely. Code that waits is run again from its start with
//! what it got so far, instead of being kept in the middle: everything that it does outside of
//! itself is written down in a journal, and read from there the next time.

mod cells;
mod inputs;
mod screen;
mod services;
mod tasks;
mod turns;
mod views;

use crate::ast::*;
use crate::eval::{Eval, Exit, Frame};
use crate::ui::*;
use crate::value::Value;

pub use cells::Cells;
pub(crate) use inputs::Input;
pub use screen::Item;
pub use services::bound_event;
pub use tasks::Tasks;

/// What a node, a part of a component or a block needs, and what it was made from.
pub(crate) type CellId = usize;
pub(crate) type PlaceId = usize;
pub(crate) type TaskId = usize;

/// Something shown: a view, a statement that shows views, or an instance or block with cells of its
/// own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Content {
    Node(usize),
    Spot(usize),
    Place(PlaceId),
}

/// How an instance is connected with a service or context.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Link {
    Service(PlaceId),
    Context(CellId),
    Clock,
}

/// An instance, or a block of one: cells and contents that come and go together.
pub(crate) struct Place<'p> {
    /// The instance whose code it is.
    inst: PlaceId,
    /// The block around it in the source.
    outer: Option<PlaceId>,
    /// The scope of the place where it is shown.
    scope: usize,
    cells: Vec<(Id, CellId)>,
    /// The code of its `let`s that handlers or lambdas name.
    lets: Vec<usize>,
    contents: Vec<Content>,
    is_gone: bool,
    /// Only for instances.
    instance: Option<Instance<'p>>,
}

/// What an instance has besides its cells.
pub(crate) struct Instance<'p> {
    part: usize,
    /// Handlers by the position of the event, with the block in which they are written.
    handlers: Vec<(usize, OnEvent<'p>, PlaceId)>,
    /// Live blocks of its code, wherever they are shown.
    blocks: Vec<PlaceId>,
    links: Vec<(usize, Link)>,
    slots: Vec<(Id, Slot<'p>)>,
    watches: Vec<Watch<'p>>,
    loads: Vec<Load<'p>>,
    tasks: Vec<TaskId>,
    finished_mounts: Vec<TaskId>,
    /// The code that sets its properties.
    props: Vec<usize>,
}

/// What stands in the braces of a call, and where.
type Slot<'p> = (&'p Vec<View>, PlaceId);

/// What happens at an event.
#[derive(Clone, Copy)]
pub(crate) enum OnEvent<'p> {
    /// The value is stored: `bind`.
    Store(&'p crate::ast::Place),
    /// A handler runs.
    Run(&'p Handler),
}

pub(crate) struct Watch<'p> {
    reaction: usize,
    known: Value,
    body: &'p Block,
    run: Option<TaskId>,
}

pub(crate) struct Load<'p> {
    call: &'p Expr,
    cell: CellId,
    /// `x.value`.
    last: CellId,
    is_asked: bool,
    /// What they were when the last run started: nothing for one whose code would have stopped the program.
    inputs: Vec<(CellId, Option<Value>)>,
    run: Option<TaskId>,
}

/// A piece of view code, and what it read.
pub(crate) struct Reaction<'p> {
    code: Code<'p>,
    /// The block whose names it sees.
    at: PlaceId,
    reads: Vec<(CellId, u64)>,
    is_due: bool,
    /// What gets the value.
    target: Target,
}

/// Pure code that runs again when what it read has changed.
#[derive(Clone, Copy)]
pub(crate) enum Code<'p> {
    Value(&'p Expr),
    /// Whether there is another block, too.
    If(&'p [Cond], bool),
    Match(&'p Expr, &'p [(Pat, Option<Expr>, Vec<View>)]),
    For(&'p Pat, &'p Expr, Option<&'p Expr>),
    Place(&'p crate::ast::Place),
}

/// What a piece of view code gives.
#[derive(Clone)]
pub(crate) enum Given {
    Value(Value),
    /// The branch, or nothing, and the names that it binds.
    Branch(Option<usize>, Names),
    /// For each item its key and its names.
    Items(Vec<(Value, Names)>),
}

pub(crate) type Names = Vec<(Id, Value)>;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Target {
    Cell(CellId),
    /// An argument of a node.
    Node(usize, usize),
    Spot(usize),
}

/// A view of the library.
pub(crate) struct SceneNode<'p> {
    decl: Shown<'p>,
    /// The block in which it is written.
    at: PlaceId,
    values: Vec<Value>,
    reactions: Vec<usize>,
    contents: Vec<Content>,
    is_gone: bool,
}

/// What a node shows.
#[derive(Clone, Copy)]
pub(crate) enum Shown<'p> {
    /// A text on its own.
    Text,
    Node(&'p Node),
}

/// Where blocks appear: an `if`, `match`, `for`, slot or `provide`.
pub(crate) struct Spot<'p> {
    decl: &'p View,
    at: PlaceId,
    scope: usize,
    contents: Vec<PlaceId>,
    shown: Option<usize>,
    keys: Vec<(Value, usize)>,
    reactions: Vec<usize>,
}

/// One level of provided services and contexts.
pub(crate) struct Scope {
    around: Option<usize>,
    entries: Vec<(usize, Entry)>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Entry {
    Context(CellId),
    /// An implementation, by its position in [`Screen::impls`].
    Service(usize),
}

/// A service that is made when it is first needed.
pub(crate) struct Provider<'p> {
    part: usize,
    props: &'p [Prop],
    /// The block in which the properties are written.
    at: Option<PlaceId>,
    inst: Option<PlaceId>,
    /// The spot of the `provide` in which it goes, or the top.
    spot: Option<usize>,
}

/// Everything that is there while a program with an interface runs.
#[derive(Default)]
pub struct Screen<'p> {
    pub(crate) places: Vec<Place<'p>>,
    pub(crate) nodes: Vec<SceneNode<'p>>,
    pub(crate) spots: Vec<Spot<'p>>,
    pub(crate) reactions: Vec<Reaction<'p>>,
    pub(crate) scopes: Vec<Scope>,
    pub(crate) impls: Vec<Provider<'p>>,
    /// The top of the tree: services first, then the window.
    pub(crate) services: Vec<PlaceId>,
    pub(crate) window: Option<PlaceId>,
    /// How many places, nodes and spots there were when the walk that updates the views began.
    pub(crate) there: [usize; 3],
    /// What was removed and whose code hasn't run yet, each with its nodes from last to first.
    pub(crate) ending: Vec<(PlaceId, Vec<usize>)>,
    /// Instances and nodes that wait for their first layout.
    pub(crate) fresh: Vec<Content>,
    /// See [`names_in_functions`](views::names_in_functions).
    pub(crate) named: std::cell::OnceCell<std::collections::BTreeSet<Id>>,
    /// The time of the clock of the test.
    pub(crate) time: f64,
}

/// What a program did in the end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// It is still there, or has ended by itself.
    Fine,
    /// It stopped with this code.
    Stop(&'static str),
    /// This interpreter doesn't know: it took too long.
    Unknown,
}

impl From<Exit> for End {
    fn from(exit: Exit) -> Self {
        match exit {
            Exit::Stop(code) => Self::Stop(code),
            _ => Self::Unknown,
        }
    }
}

/// Runs a test of a component without properties. Gives what it printed, and how it ended.
pub fn run(program: &Program, app: usize, script: &[Action], fuel: u64) -> (Vec<String>, End) {
    let mut eval = Eval::new(program, fuel);
    let end = eval
        .run_script(app, script)
        .map_or_else(End::from, |()| End::Fine);
    (eval.output, end)
}

impl<'p> Eval<'p> {
    fn part(&self, part: usize) -> &'p Part {
        &self.program.parts[part]
    }

    fn instance(&mut self, place: PlaceId) -> &mut Instance<'p> {
        self.screen.places[place]
            .instance
            .as_mut()
            .expect("the place is an instance")
    }

    /// The names that code sees in a block of an instance.
    fn frame_at(&self, place: PlaceId) -> Frame {
        Frame {
            this: Some(self.screen.places[place].inst),
            block: Some(place),
            ..Frame::default()
        }
    }

    fn run_script(&mut self, app: usize, script: &[Action]) -> Result<(), Exit> {
        self.start_app(app)?;
        for action in script {
            self.act(action)?;
        }
        self.close()
    }
}
