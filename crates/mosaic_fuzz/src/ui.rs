//! Components, services and what they show.

use std::rc::Rc;

use crate::ast::{Block, Cond, Expr, Field, Id, Pat, Place, Type};

/// A component, service or context.
#[derive(Clone, Debug)]
pub struct Part {
    /// Its name.
    pub name: Id,
    /// What it is.
    pub kind: PartKind,
    /// Its properties.
    pub props: Vec<Field>,
    /// Its events.
    pub events: Vec<Event>,
    /// What it consumes.
    pub consumes: Vec<Used>,
    /// Everything else, in the order in which it is written.
    pub members: Vec<Member>,
    /// Its root block.
    pub root: Vec<View>,
}

/// Kinds of parts.
#[derive(Clone, Debug)]
pub enum PartKind {
    /// `component`.
    Component,
    /// `service`, and the one that it implements.
    Service(Option<usize>),
    /// `context`, with its type and its value.
    Context(Type, Expr),
}

/// What a component or service consumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Used {
    /// The clock of the library.
    Clock,
    /// A service or context of the program, by its position in the parts.
    Part(usize),
}

/// An event.
#[derive(Clone, Debug)]
pub struct Event {
    /// Its name.
    pub name: Id,
    /// Whether it can be without a handler.
    pub is_optional: bool,
    /// What it brings.
    pub params: Vec<(Id, Type)>,
}

/// A member of a component or service.
#[derive(Clone, Debug)]
pub enum Member {
    /// `state`.
    State(Id, Option<Type>, Expr),
    /// `computed`.
    Computed(Id, Option<Type>, Expr),
    /// `async computed`, with a call of an async function.
    Load(Id, Option<Type>, Expr),
    /// `watch`.
    Watch(Expr, Block),
    /// `mount`.
    Mount(Block),
    /// A function.
    Func(usize),
    /// Any text.
    Raw(Rc<str>),
}

/// A statement of a view block.
#[derive(Clone, Debug)]
pub enum View {
    /// A view of the library.
    Node(Node),
    /// A component of the program.
    Use(Use),
    /// A text.
    Text(Expr),
    /// `let`.
    Let(Pat, Expr),
    /// `if`.
    If(Vec<Cond>, Vec<View>, Option<Vec<View>>),
    /// `match`.
    Match(Expr, Vec<(Pat, Option<Expr>, Vec<View>)>),
    /// `for`, with its key. With `_` for the item of a list of one, it is `key value { … }`.
    For(Pat, Expr, Option<Expr>, Vec<View>),
    /// `provide` of a context, or of a service with an implementation and its properties.
    Provide(usize, Provided, Vec<View>),
    /// A slot.
    Slot(Id),
    /// Any text.
    Raw(Rc<str>),
}

/// What is provided.
#[derive(Clone, Debug)]
pub enum Provided {
    /// The value of a context.
    Value(Expr),
    /// A new instance of a service.
    Service(usize, Vec<Prop>),
}

/// A view of the library.
#[derive(Clone, Debug)]
pub struct Node {
    /// Its name.
    pub name: &'static str,
    /// Its arguments, the first perhaps without a name.
    pub args: Vec<(Option<&'static str>, NodeArg)>,
    /// Its handlers.
    pub handlers: Vec<Handler>,
    /// What is in it.
    pub children: Option<Vec<View>>,
}

/// An argument of a view of the library.
#[derive(Clone, Debug)]
pub enum NodeArg {
    /// A value.
    Value(Expr),
    /// `bind`.
    Bind(Place),
    /// Text that has no influence on what the program prints.
    Raw(Rc<str>),
}

/// A call of a component.
#[derive(Clone, Debug)]
pub struct Use {
    /// Which one.
    pub part: usize,
    /// Its properties, in the order in which they are written.
    pub props: Vec<Prop>,
    /// Its handlers.
    pub handlers: Vec<Handler>,
    /// Arguments for its root view.
    pub extra: Vec<(&'static str, NodeArg)>,
    /// What stands in its braces.
    pub children: Option<Vec<View>>,
}

/// A property with its value.
#[derive(Clone, Debug)]
pub struct Prop {
    /// Which one.
    pub prop: usize,
    /// Whether the name is written.
    pub named: bool,
    /// The value.
    pub value: PropValue,
}

/// What a property gets.
#[derive(Clone, Debug)]
pub enum PropValue {
    /// A value.
    Value(Expr),
    /// `bind t`.
    Bind(Place),
}

/// `on event(a, b) => …`.
#[derive(Clone, Debug)]
pub struct Handler {
    /// The event: one of the library, or of the component.
    pub event: EventName,
    /// Names for what it brings.
    pub params: Vec<Option<Id>>,
    /// Which key it is for, in a handler for `key`.
    pub key: Option<OfKey>,
    /// What it does.
    pub body: Block,
}

/// `if k.is(.f2), count > 3`, the condition of a handler for `key`. Without the key, it takes all that are left.
#[derive(Clone, Debug)]
pub struct OfKey {
    /// The key.
    pub named: Option<&'static str>,
    /// What has to hold besides.
    pub conds: Vec<Cond>,
}

/// The name of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventName {
    /// One of the library.
    Library(&'static str),
    /// One of the program: its position in the events of the component.
    Own(usize),
}

/// Something that a test does.
#[derive(Clone, Debug)]
pub enum Action {
    /// A click on what has this role and label.
    Click(&'static str, String),
    /// A click on one of all that have this role.
    ClickAt(&'static str, usize),
    /// Types into the text field with this label.
    Type(String, String),
    /// Lets this much time pass, in milliseconds.
    Advance(f64),
    /// Gives the window another size.
    Resize(f64, f64),
    /// Prints all text.
    Text,
    /// Prints what a screen reader says.
    Spoken,
    /// Presses a key.
    Press(&'static str),
    /// Prints the value of the text field with this label.
    Value(String),
    /// Any statements. They can use `view`.
    Raw(Rc<str>),
    /// Not a step: the app gets this implementation of a service, which the statements know by the name of the service. The first counts if
    /// there are two for the same.
    Given(&'static str, Rc<str>),
}
