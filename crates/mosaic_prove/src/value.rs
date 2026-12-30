//! Values that aren't known.
//!
//! A [`Value`] has the shape of a value of the language, with terms and formulas in place of numbers and conditions. What comes from outside
//! is a [`Later`]: it gets its shape when code looks at it, so a program with recursive types or many properties costs only what is used.

use std::cell::OnceCell;
use std::fmt;
use std::rc::Rc;

use mosaic_ir::{BlockId, CompUse, FuncId, TyId};
use mosaic_solver::{Formula, Term};

use crate::boxes::NodeId;
use crate::scope::Scope;
use crate::text::Text;

/// A value, or all that is known about one.
#[derive(Clone, Debug)]
pub enum Value {
    /// Nothing.
    Void,
    /// `bool`
    Bool(Formula),
    /// Every kind of number: integers, floats, dimensions, and `char` and `Color` by their bits.
    Num(Term),
    /// `string`
    Str(Text),
    /// An enum or an optional, where `none` is case 0 and `some` is case 1.
    Cases(Rc<Vec<Case>>),
    /// The parts of a struct or tuple.
    Parts(Rc<Vec<Value>>),
    /// A list. A set is the list of its items.
    List(List),
    /// A map with these entries.
    Map(Rc<Vec<(Value, Value)>>),
    /// A function.
    Func(Rc<Function>),
    /// A piece of interface.
    View(Rc<Fragment>),
    /// A node, in a spec.
    Node(NodeId),
    /// A list of nodes of which it isn't known which are there.
    Nodes(Rc<crate::spec::NodeList>),
    /// States and turns of a component, in a spec.
    Time(Time),
    /// Something that isn't looked into, such as an image or a task. Equal numbers are the same thing.
    Opaque(u32),
    /// A value from outside that nobody has looked at.
    Later(Rc<Later>),
    /// The first if the condition holds, otherwise the second.
    Either(Rc<Choice>),
}

/// States and turns of a component. What the numbers mean is up to [`crate::spec::MoreFacts`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Time {
    /// `self.states`
    States,
    /// `self.transitions`
    Transitions,
    /// A state.
    State(u32),
    /// A turn.
    Transition(u32),
}

/// One of two values. See [`Value::Either`].
#[derive(Debug)]
pub struct Choice {
    /// When it is the first.
    pub when: Formula,
    /// The first.
    pub then: Value,
    /// The second.
    pub otherwise: Value,
    /// Both as one, once someone looked. `None` if they can't be one, such as lists of different lengths.
    pub joined: OnceCell<Option<Value>>,
    /// How often such a choice is inside of another one.
    depth: u32,
    /// How many values it can be, if none of them are the same.
    leaves: u32,
}

impl Choice {
    /// One of two values, which are only made one when someone looks, or never.
    pub fn new(when: Formula, then: Value, otherwise: Value, can_join: bool) -> Self {
        let depth = 1 + then.depth().max(otherwise.depth());
        let leaves = then.leaves().saturating_add(otherwise.leaves());
        Self {
            when,
            then,
            otherwise,
            joined: if can_join {
                OnceCell::new()
            } else {
                OnceCell::from(None)
            },
            depth,
            leaves,
        }
    }
}

/// One case that an enum value may be. The conditions of all cases of a value exclude each other, and one holds.
#[derive(Clone, Debug)]
pub struct Case {
    /// When it is this case.
    pub when: Formula,
    /// The number of the case.
    pub tag: u32,
    /// Its payload.
    pub parts: Vec<Value>,
}

/// A list.
#[derive(Clone, Debug)]
pub enum List {
    /// With these items.
    Known(Rc<Vec<Value>>),
    /// With a number of items that isn't known.
    Unknown(Rc<UnknownList>),
}

/// A list of which only the items that were looked at are known.
#[derive(Debug)]
pub struct UnknownList {
    /// How many items.
    pub count: Term,
    /// The type of an item.
    pub item: TyId,
    /// What it is called.
    pub path: Rc<str>,
    /// When it exists.
    pub exists: Formula,
    /// The model knows less about it than the program does.
    pub loose: Option<crate::math::LooseId>,
    /// Items by position.
    pub items: std::cell::RefCell<Vec<(Term, Value)>>,
    /// The list whose items these are, each with its position before it.
    pub(crate) numbered: Option<Rc<UnknownList>>,
    /// What is known about every item.
    pub(crate) laws: std::cell::RefCell<Vec<Rc<crate::spec::Law>>>,
}

/// A value from outside.
pub struct Later {
    /// Its type.
    pub ty: TyId,
    /// What it is called, as in source: `person.name`.
    pub path: Rc<str>,
    /// When it exists: the payload of a case only does if the value is that case.
    pub exists: Formula,
    /// The model knows less about it than the program does.
    pub loose: Option<crate::math::LooseId>,
    /// It is a property of the component that is looked at, or a part of one.
    pub is_input: bool,
    /// Its shape.
    pub value: OnceCell<Value>,
}

impl fmt::Debug for Later {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)
    }
}

/// Something that can be called.
#[derive(Debug)]
pub enum Function {
    /// A function of the program with what it captured.
    Closure(FuncId, Vec<Value>, Option<Scope>),
    /// A view block with parameters.
    Block(BlockId, Scope),
    /// It isn't known what it does. Equal numbers are the same function.
    Unknown {
        /// The number.
        id: u32,
        /// What it is called.
        path: Rc<str>,
        /// It may be one of the program that can change its state. Otherwise it comes from outside.
        is_ours: bool,
    },
}

/// An instance that code asks for.
#[derive(Debug)]
pub struct Made {
    /// Its name in paths.
    pub name: String,
    /// The component and what it gets.
    pub usage: CompUse,
    /// The locals of the function that made it.
    pub locals: Vec<Option<Value>>,
    /// The instance whose function that was.
    pub scope: Option<Scope>,
}

/// A piece of interface.
#[derive(Debug)]
pub enum Fragment {
    /// A block of a component, with values for its parameters.
    Block(BlockId, Scope, Vec<Value>),
    /// An instance of a component, made in a function.
    Instance(Rc<Made>),
    /// A text.
    Text(Text),
    /// Any number of views of any size, given by whoever uses the component.
    Unknown(Rc<str>),
}

impl Value {
    /// `false` or `true`.
    pub fn truth(value: bool) -> Self {
        Self::Bool(Formula::from(value))
    }

    /// `none`
    pub fn none() -> Self {
        Self::case(0, Vec::new())
    }

    /// `some(value)`
    pub fn some(value: Self) -> Self {
        Self::case(1, vec![value])
    }

    /// `some(value)` if the condition holds.
    pub fn some_if(when: Formula, value: Self) -> Self {
        match when {
            Formula::Const(true) => Self::some(value),
            Formula::Const(false) => Self::none(),
            when => Self::Cases(Rc::new(vec![
                Case {
                    when: !&when,
                    tag: 0,
                    parts: Vec::new(),
                },
                Case {
                    when,
                    tag: 1,
                    parts: vec![value],
                },
            ])),
        }
    }

    /// A case of an enum.
    pub fn case(tag: u32, parts: Vec<Self>) -> Self {
        Self::Cases(Rc::new(vec![Case {
            when: Formula::TRUE,
            tag,
            parts,
        }]))
    }

    /// A struct or tuple.
    pub fn parts(parts: Vec<Self>) -> Self {
        Self::Parts(Rc::new(parts))
    }

    /// A list of these items.
    pub fn list(items: Vec<Self>) -> Self {
        Self::List(List::Known(Rc::new(items)))
    }

    /// A string.
    pub fn string(text: &str) -> Self {
        Self::Str(Text::constant(text))
    }

    /// How often one [`Choice`] is inside of another one.
    pub fn depth(&self) -> u32 {
        match self {
            Self::Either(both) => both.depth,
            Self::Str(text) => text.depth(),
            _ => 0,
        }
    }

    /// How many values it can be, see [`Value::Either`].
    pub(crate) fn leaves(&self) -> u32 {
        match self {
            Self::Either(both) => both.leaves,
            _ => 1,
        }
    }

    /// Certainly the same value as another one. `false` says nothing.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Void, Self::Void) => true,
            (Self::Bool(a), Self::Bool(b)) => same_formula(a, b),
            (Self::Num(a), Self::Num(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a.is_same(b),
            (Self::Cases(a), Self::Cases(b)) => {
                Rc::ptr_eq(a, b)
                    || (a.len() == 1
                        && b.len() == 1
                        && a[0].tag == b[0].tag
                        && all_same(&a[0].parts, &b[0].parts))
            }
            (Self::Parts(a), Self::Parts(b)) => Rc::ptr_eq(a, b) || all_same(a, b),
            (Self::List(List::Known(a)), Self::List(List::Known(b))) => {
                Rc::ptr_eq(a, b) || all_same(a, b)
            }
            (Self::List(List::Unknown(a)), Self::List(List::Unknown(b))) => Rc::ptr_eq(a, b),
            (Self::Map(a), Self::Map(b)) => Rc::ptr_eq(a, b),
            (Self::Func(a), Self::Func(b)) => Rc::ptr_eq(a, b),
            (Self::View(a), Self::View(b)) => Rc::ptr_eq(a, b),
            (Self::Node(a), Self::Node(b)) => a == b,
            (Self::Nodes(a), Self::Nodes(b)) => Rc::ptr_eq(a, b),
            (Self::Opaque(a), Self::Opaque(b)) => a == b,
            (Self::Time(a), Self::Time(b)) => a == b,
            (Self::Later(a), Self::Later(b)) => Rc::ptr_eq(a, b),
            (Self::Either(a), Self::Either(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

fn all_same(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_same(b))
}

/// Certainly the same formula. `false` says nothing.
pub(crate) fn same_formula(a: &Formula, b: &Formula) -> bool {
    use std::sync::Arc;
    match (a, b) {
        (Formula::Const(a), Formula::Const(b)) => a == b,
        (Formula::Bool(a), Formula::Bool(b)) => a == b,
        (Formula::Linear(a), Formula::Linear(b)) => {
            Arc::ptr_eq(a, b) || (a.relation == b.relation && a.term == b.term)
        }
        (Formula::Not(a), Formula::Not(b)) => Arc::ptr_eq(a, b) || same_formula(a, b),
        (Formula::And(a), Formula::And(b)) | (Formula::Or(a), Formula::Or(b)) => Arc::ptr_eq(a, b),
        (Formula::Iff(a), Formula::Iff(b)) => Arc::ptr_eq(a, b),
        (Formula::Ite(a), Formula::Ite(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}
