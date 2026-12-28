//! What blocks show: nodes of the scene, instances of components, and places where other blocks come and go.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use mosaic_abi::EventId;
use mosaic_ir::FuncId;
use mosaic_scene::{NodeId, PointerKind};

use crate::Value;
use crate::instance::{Level, Provided, Scope};
use crate::plan::{LayerPlan, NodePlan, UsePlan};

/// A component with values for its properties, made by a function that gives a view.
pub struct Made {
    pub(crate) usage: Rc<UsePlan>,
    /// Where its handlers belong.
    pub(crate) scope: Option<Rc<Scope>>,
    /// The values of its codes.
    pub(crate) given: Box<[Value]>,
}

/// What a view of a block has become. The items of a block are in the order of its views.
#[derive(Default)]
pub(crate) enum Item {
    /// Waits for the size of the instance, maybe with a box in its place.
    #[default]
    Waiting,
    StandIn(Rc<NodeView>),
    Node(Rc<NodeView>),
    Comp(Rc<Scope>),
    /// `if` and `match`: which block is shown, counted in the plan, and its instance.
    Choice(Option<u32>, Option<Rc<Scope>>),
    For(Box<Items>),
    Slot(Shown),
    /// A block for which something is provided.
    Provide(Rc<Scope>, Option<Rc<Provided>>),
}

/// The blocks of a `for`.
#[derive(Default)]
pub(crate) struct Items {
    /// The key of each, if there are keys.
    pub keys: Vec<Value>,
    pub blocks: Vec<Rc<Scope>>,
    /// For a lazy column, in which `blocks` has only some of the items.
    pub lazy: Option<Lazy>,
}

impl Items {
    /// The key of the item that a block shows, if there are keys.
    pub fn key_of(&self, block: usize) -> Option<&Value> {
        let at = match &self.lazy {
            Some(lazy) => *lazy.places.get(block)?,
            None => block,
        };
        self.keys.get(at)
    }
}

/// The items of a lazy column.
pub(crate) struct Lazy {
    /// All of them.
    pub values: Vec<Value>,
    /// Which one each block shows.
    pub places: Vec<usize>,
    /// The column.
    pub node: NodeId,
}

/// What a slot shows.
#[derive(Default)]
pub(crate) enum Shown {
    #[default]
    Nothing,
    Text(Rc<NodeView>),
    Block(Rc<Scope>),
    Comp(Rc<Scope>, Rc<Made>),
}

/// A node of the scene with the code that belongs to it.
pub(crate) struct NodeView {
    pub id: NodeId,
    /// The block that it is written in.
    pub scope: Rc<Scope>,
    /// Nothing for text in a slot, and for what stands in for a view.
    pub plan: Option<Rc<NodePlan>>,
    pub children: RefCell<Vec<Item>>,
    /// What draws it or places its children.
    pub inner: Option<Rc<Scope>>,
    pub gestures: RefCell<Vec<Rc<Scope>>>,
    /// The components of which this is the root view, from the inside out.
    pub root: Option<Rc<Root>>,
    /// The instances that know their size from this node.
    pub sized: RefCell<Vec<Rc<Scope>>>,
    /// The instances that know from this node whether the pointer, a press or the focus is in them.
    pub asking: RefCell<Vec<Rc<Scope>>>,
    /// For what is in it, if it has another theme.
    pub level: Option<Rc<Level>>,
    /// It didn't have its `appear` yet.
    pub is_fresh: Cell<bool>,
    /// Pointers that went down on it and aren't up yet.
    pub presses: RefCell<Vec<Rc<Press>>>,
}

/// A pointer that is down.
pub(crate) struct Press {
    pub pointer: (PointerKind, i32),
    /// How many of the gestures have heard that it went down. One more means the handlers too.
    pub reached: Cell<usize>,
    /// The gesture that has it for itself.
    pub claimed: RefCell<Option<Rc<Scope>>>,
    /// The others have heard that it is claimed.
    pub told: Cell<bool>,
    pub is_over: Cell<bool>,
}

impl Press {
    /// Whether this gesture has claimed it.
    pub(crate) fn is_of(&self, gesture: &Rc<Scope>) -> bool {
        self.claimed
            .borrow()
            .as_ref()
            .is_some_and(|claimed| Rc::ptr_eq(claimed, gesture))
    }
}

/// What an instance of a component is at the place where it is shown: what the call there adds to its root view.
pub(crate) struct Root {
    pub instance: RefCell<Weak<Scope>>,
    pub usage: Option<Rc<UsePlan>>,
    /// Where the code of the call belongs.
    pub site: Option<Rc<Scope>>,
    pub given: RefCell<Option<Rc<Made>>>,
    /// The component around it, if this is its root view too.
    pub next: Option<Rc<Root>>,
    /// The root view, while there is one.
    pub node: Cell<Option<NodeId>>,
    /// The style layer there with what the call adds.
    pub layer: Cell<u8>,
    pub gestures: RefCell<Vec<Rc<Scope>>>,
}

/// Where views are made.
#[derive(Clone)]
pub(crate) struct Place {
    pub level: Rc<Level>,
    /// The components whose root view this is.
    pub root: Option<Rc<Root>>,
    pub window: u32,
    /// What is directly in the same node has changed.
    pub moved: Rc<Cell<bool>>,
}

impl Place {
    /// Whether the view here is all that a window shows, which nothing in the program has called.
    pub(crate) fn is_all_of_a_window(&self) -> bool {
        let mut root = self.root.as_ref();
        while let Some(next) = root.and_then(|root| root.next.as_ref()) {
            root = Some(next);
        }
        root.is_some_and(|root| root.usage.is_none())
    }
}

impl Root {
    pub(crate) fn new(
        usage: Option<Rc<UsePlan>>,
        site: Option<Rc<Scope>>,
        given: Option<Rc<Made>>,
        next: Option<Rc<Self>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            instance: RefCell::default(),
            usage,
            site,
            given: RefCell::new(given),
            next,
            node: Cell::new(None),
            layer: Cell::new(0),
            gestures: RefCell::default(),
        })
    }

    /// What the call adds, if anything.
    pub(crate) fn outer(&self) -> Option<&LayerPlan> {
        self.usage.as_ref()?.outer.as_ref()
    }

    /// This and the components around it whose root view is the same.
    pub(crate) fn chain(self: &Rc<Self>) -> impl Iterator<Item = &Rc<Self>> {
        std::iter::successors(Some(self), |root| root.next.as_ref())
    }

    /// The value that a function gave with a view.
    pub(crate) fn given(&self, index: u16) -> Value {
        self.given
            .borrow()
            .as_ref()
            .map_or(Value::Void, |made| made.given[index as usize].clone())
    }
}

impl NodeView {
    /// The gestures of the node: its own, then those that calls add.
    pub(crate) fn all_gestures(&self) -> Vec<Rc<Scope>> {
        let mut all = self.gestures.borrow().clone();
        for root in self.root.iter().flat_map(|root| root.chain()) {
            all.extend(root.gestures.borrow().iter().cloned());
        }
        all
    }

    /// What is known about a pointer that is down on the node. A new one is noted if this says so.
    pub(crate) fn press(&self, pointer: (PointerKind, i32), is_new: bool) -> Option<Rc<Press>> {
        let mut presses = self.presses.borrow_mut();
        let known = presses
            .iter()
            .find(|press| press.pointer == pointer)
            .cloned();
        known.or_else(|| {
            is_new.then(|| {
                let press = Rc::new(Press {
                    pointer,
                    reached: Cell::new(0),
                    claimed: RefCell::new(None),
                    told: Cell::new(false),
                    is_over: Cell::new(false),
                });
                presses.push(press.clone());
                press
            })
        })
    }

    /// Calls `f` for what is written on the node, then for what calls add, with where their code belongs.
    pub(crate) fn each_layer(&self, f: &mut dyn FnMut(&LayerPlan, Option<&Rc<Scope>>)) {
        if let Some(plan) = &self.plan {
            f(&plan.layer, Some(&self.scope));
        }
        for root in self.root.iter().flat_map(|root| root.chain()) {
            if let Some(outer) = root.outer() {
                f(outer, root.site.as_ref());
            }
        }
    }

    /// The handlers of an event, and where they belong: those of the node, then those that calls add.
    pub(crate) fn handlers(&self, event: EventId) -> Vec<(FuncId, Option<Rc<Scope>>)> {
        let mut found = Vec::new();
        self.each_layer(&mut |layer, scope| {
            let matching = layer.handlers.iter().filter(|(e, _)| *e == event);
            found.extend(matching.map(|(_, func)| (*func, scope.cloned())));
        });
        found
    }

    /// Whether it, a call or a gesture has a handler for the event.
    pub(crate) fn listens(&self, event: EventId) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|plan| plan.layer.events.contains(event))
            || self
                .root
                .iter()
                .flat_map(|root| root.chain())
                .filter_map(|root| root.outer())
                .any(|layer| layer.events.contains(event))
    }
}

impl Item {
    /// Calls `f` for each node that is directly in the node around the item.
    pub(crate) fn nodes(&self, f: &mut impl FnMut(NodeId)) {
        match self {
            Self::Waiting | Self::Choice(_, None) | Self::Slot(Shown::Nothing) => {}
            Self::Node(node) | Self::StandIn(node) | Self::Slot(Shown::Text(node)) => f(node.id),
            Self::Comp(scope)
            | Self::Choice(_, Some(scope))
            | Self::Slot(Shown::Block(scope) | Shown::Comp(scope, _))
            | Self::Provide(scope, _) => {
                nodes_of(&scope.contents.borrow(), f);
            }
            Self::For(items) => items
                .blocks
                .iter()
                .for_each(|block| nodes_of(&block.contents.borrow(), f)),
        }
    }

    /// Calls `f` for each instance and block instance directly in it, in the order of the tree.
    pub(crate) fn scopes(&self, f: &mut impl FnMut(&Rc<Scope>)) {
        match self {
            Self::Waiting | Self::Choice(_, None) | Self::Slot(Shown::Nothing) => {}
            Self::Node(node) | Self::StandIn(node) | Self::Slot(Shown::Text(node)) => {
                node.inner.iter().for_each(&mut *f);
                node.all_gestures().iter().for_each(&mut *f);
                node.children
                    .borrow()
                    .iter()
                    .for_each(|item| item.scopes(f));
            }
            Self::Comp(scope)
            | Self::Choice(_, Some(scope))
            | Self::Slot(Shown::Block(scope) | Shown::Comp(scope, _)) => f(scope),
            Self::For(items) => items.blocks.iter().for_each(f),
            Self::Provide(scope, provided) => {
                if let Some(service) = provided.as_ref().and_then(|p| p.instance.get()) {
                    f(service);
                }
                f(scope);
            }
        }
    }

    /// Forgets everything that could hold on to it.
    pub(crate) fn dissolve(&self) {
        self.scopes(&mut |scope| scope.dissolve());
        if let Self::Node(node) = self {
            for item in node.children.take() {
                item.dissolve();
            }
            node.sized.take();
            node.asking.take();
            node.gestures.take();
        }
    }
}

/// Calls `f` for the outermost nodes of some items.
pub(crate) fn nodes_of(items: &[Item], f: &mut impl FnMut(NodeId)) {
    items.iter().for_each(|item| item.nodes(f));
}

/// Instances and block instances directly in something, in the order of the tree.
pub(crate) fn scopes_in(scope: &Scope) -> Vec<Rc<Scope>> {
    let mut found = Vec::new();
    add_scopes_in(scope, &mut found);
    found
}

/// The same, behind others.
pub(crate) fn add_scopes_in(scope: &Scope, found: &mut Vec<Rc<Scope>>) {
    let mut add = |inner: &Rc<Scope>| found.push(inner.clone());
    let items = scope.contents.borrow();
    items.iter().for_each(|item| item.scopes(&mut add));
}

impl Place {
    /// The same place, for something that isn't the root view of anything.
    pub(crate) fn inside(level: &Rc<Level>, window: u32) -> Self {
        Self {
            level: level.clone(),
            root: None,
            window,
            moved: Rc::default(),
        }
    }

    /// The same place with another level.
    pub(crate) fn with(&self, level: Rc<Level>) -> Self {
        Self {
            level,
            ..self.clone()
        }
    }
}
