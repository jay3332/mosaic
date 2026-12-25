//! Instances of components, and where code finds the values of cells.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use mosaic_ir::{BlockId, CellId, CompId, ContextId, Handler, ServiceId};
use mosaic_solver::Term;

use crate::boxes::NodeId;
use crate::exec::{Computed, InForce};
use crate::value::Value;

/// An instance of a component.
#[derive(Debug)]
pub struct Instance {
    /// Which component.
    pub comp: CompId,
    /// Names it in paths: empty for the component that is looked at, or `Button#3` for one inside.
    pub path: Rc<str>,
    /// What is provided around it.
    pub around: Rc<Surroundings>,
    /// Handlers for its events, and the scope they were written in.
    pub handlers: Vec<(Handler, Option<Scope>)>,
    /// Its root nodes, once they are made. More than one if conditions choose between them.
    pub roots: RefCell<Vec<NodeId>>,
    /// Width and height that the root was given, if code asked for them.
    pub size: [OnceCell<Term>; 2],
}

impl Instance {
    /// An instance without handlers for its events.
    pub fn new(comp: CompId, path: &str, around: Rc<Surroundings>) -> Self {
        Self {
            comp,
            path: path.into(),
            around,
            handlers: Vec::new(),
            roots: RefCell::default(),
            size: Default::default(),
        }
    }

    /// How its width or height is called in paths.
    pub(crate) fn size_name(&self, sideways: bool) -> String {
        let member = if sideways { "width" } else { "height" };
        if self.path.is_empty() {
            format!("self.{member}")
        } else {
            self.name(member)
        }
    }

    /// How something of the instance is called in paths.
    pub fn name(&self, member: &str) -> String {
        if self.path.is_empty() {
            member.to_owned()
        } else {
            format!("{}.{member}", self.path)
        }
    }
}

/// Contexts, services and theme for a part of the interface.
#[derive(Clone, Debug, Default)]
pub struct Surroundings {
    /// Contexts that something around provides.
    pub contexts: HashMap<ContextId, Value>,
    /// Services that something around provides.
    pub services: HashMap<ServiceId, CompId>,
    /// The theme in force, if it isn't that of the window.
    pub(crate) theme: InForce,
}

/// An instance of a block, which knows the cells of the blocks around it.
#[derive(Clone, Debug)]
pub struct Scope(pub(crate) Rc<ScopeData>);

/// See [`Scope`].
#[derive(Debug)]
pub struct ScopeData {
    /// The instance it belongs to.
    pub instance: Rc<Instance>,
    /// The block.
    pub block: BlockId,
    /// The block around it.
    pub parent: Option<Scope>,
    /// The theme in force where the block is shown.
    pub(crate) theme: InForce,
    /// Values that were given or already computed, with what went wrong while computing them.
    pub(crate) values: RefCell<HashMap<CellId, Computed>>,
}

impl Scope {
    /// An instance of the root block.
    pub fn root(instance: Rc<Instance>, block: BlockId) -> Self {
        let theme = instance.around.theme.clone();
        Self(Rc::new(ScopeData {
            instance,
            block,
            parent: None,
            theme,
            values: RefCell::default(),
        }))
    }

    /// An instance of a block inside this one, shown where this theme is in force.
    pub(crate) fn inside(&self, block: BlockId, theme: &InForce) -> Self {
        Self(Rc::new(ScopeData {
            instance: self.0.instance.clone(),
            block,
            parent: Some(self.clone()),
            theme: theme.clone(),
            values: RefCell::default(),
        }))
    }

    /// The instance it belongs to.
    pub fn instance(&self) -> &Rc<Instance> {
        &self.0.instance
    }

    /// The scope whose block introduces a cell, or that of the whole instance.
    pub fn home(&self, block: Option<BlockId>) -> Self {
        let mut scope = self;
        while let Some(parent) = &scope.0.parent {
            if block == Some(scope.0.block) {
                break;
            }
            scope = parent;
        }
        scope.clone()
    }

    /// Gives a cell of this scope a value.
    pub fn set(&self, cell: CellId, value: Value) {
        self.0
            .values
            .borrow_mut()
            .insert(cell, (value, Rc::default()));
    }

    /// The value of a cell of this scope, if it is known.
    pub fn get(&self, cell: CellId) -> Option<Value> {
        self.0.values.borrow().get(&cell).map(|(v, _)| v.clone())
    }

    /// Identifies the scope as long as it exists.
    pub fn id(&self) -> usize {
        Rc::as_ptr(&self.0) as usize
    }
}
