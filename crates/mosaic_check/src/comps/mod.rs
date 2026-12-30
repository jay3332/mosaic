//! Components, services, layouts, drawings and platform views: what they declare, and what is known of each while its code
//! is checked.
//!
//! [`Checker::component_signatures`] makes an entry for everything with instances, and a [`ViewSig`] for everything that a
//! view can call. [`Checker::component_bodies`] then checks the members, and [`crate::body`] lowers the views. Rules
//! that need to know what every function does come last, in [`rules`].

mod events;
mod gesture;
mod kinds;
mod members;
mod platform;
pub(crate) mod rules;
pub(crate) mod services;
mod signature;
pub(crate) mod specs;

use std::sync::Arc;

use gesture::Phase;
use mosaic_abi::{EventId, Interaction, NodeKind};
use mosaic_base::{BitSet, Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::{
    BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, Component, Expr, ExprKind, FuncId,
    ServiceId, TyId, TypeTable, ViewKind,
};
use mosaic_syntax::ast::{self, Ident};

use crate::checker::Checker;
use crate::decl::{ModuleId, Needed, OtherId, Sig, TypeParams};
use crate::effects::Effect;
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::members::Env;
use crate::templates::TemplateId;

/// A component, service, layout, drawing or platform view as its callers see it.
#[derive(Clone, Debug)]
pub(crate) struct ViewSig {
    /// Its type parameters and properties, as parameters of a call.
    pub sig: Arc<Sig>,
    /// The definition of each property.
    pub prop_defs: Vec<DefinitionId>,
    /// The cells of the properties, for what has instances.
    pub cells: Vec<CellId>,
    pub events: Vec<EventSig>,
    pub def: DefinitionId,
    pub target: ViewTarget,
}

/// An event as handlers see it.
#[derive(Clone, Debug)]
pub(crate) struct EventSig {
    pub sig: Arc<Sig>,
    pub optional: bool,
    pub def: DefinitionId,
}

/// What a call makes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ViewTarget {
    /// A node of the scene.
    Node(NodeKind),
    /// An instance.
    Comp(CompId),
    /// A node with an instance that draws, arranges or shows it.
    Canvas(CompId, NodeKind),
    /// Nothing that is shown: a gesture, which `use` attaches to a view.
    Gesture(CompId),
    /// Nothing: this only declares what every view takes.
    Every,
}

impl ViewTarget {
    /// The event of the scene that a node calls `name`, for those that only its kind has. To the scene, `change` is something that a person can
    /// always do to a field, whatever else happens, and the one of a `Scroll` is another.
    pub fn own_event(self, name: &str) -> Option<EventId> {
        match name {
            "change" if self == Self::Node(NodeKind::Scroll) => Some(EventId::Scroll),
            name => EventId::from_name(name),
        }
    }
}

impl ViewSig {
    /// Where it can stand.
    pub fn shows(&self) -> ViewKind {
        ViewKind::of(self.sig.ret).unwrap_or_default()
    }
    /// The same for something that can stand elsewhere.
    fn with_kind(&self, kind: ViewKind) -> Self {
        let sig = Sig {
            ret: kind.ty(),
            ..(*self.sig).clone()
        };
        Self {
            sig: Arc::new(sig),
            ..self.clone()
        }
    }
    /// The place of a property.
    pub fn prop(&self, name: Symbol) -> Option<usize> {
        self.sig.params.iter().position(|p| p.name == name)
    }
    /// The place of an event.
    pub fn event(&self, name: Symbol) -> Option<usize> {
        self.events.iter().position(|e| e.sig.name == name)
    }
    /// The component behind it.
    pub fn comp(&self) -> Option<CompId> {
        match self.target {
            ViewTarget::Comp(comp) | ViewTarget::Canvas(comp, _) | ViewTarget::Gesture(comp) => {
                Some(comp)
            }
            _ => None,
        }
    }
}

/// What a name among the members of a component stands for.
#[derive(Clone, Debug)]
pub(crate) struct InstanceName {
    pub def: DefinitionId,
    pub kind: InstanceKind,
    /// The module that keeps it to itself.
    pub private_in: Option<ModuleId>,
}

impl InstanceName {
    pub fn new(def: DefinitionId, kind: InstanceKind) -> Self {
        Self {
            def,
            kind,
            private_in: None,
        }
    }
}

/// The kinds of [`InstanceName`].
#[derive(Clone, Debug)]
pub(crate) enum InstanceKind {
    Cell(CellId, Change),
    Func(FuncId),
    /// An event, with its number.
    Event(u32, Arc<Sig>),
}

/// How the value of a cell changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Change {
    /// With something that it is computed from, or by the parent.
    Derived,
    /// The same, for a property.
    Property,
    /// By assignments, which code can do. The word is what it is declared with: `state`.
    Assigned,
}

/// What something with instances is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Sort {
    Component,
    /// An implementation of a service.
    Service(ServiceId),
    /// `layout`, `draw` or `platform`.
    Primitive,
    Gesture,
    /// Made for a function outside of components that returns a view.
    Made,
    /// The shape of a template.
    Template(TemplateId),
}

/// A service or context that a component consumes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Consumed {
    pub name: Ident,
    pub what: Needed,
    pub used: bool,
    /// The cell of a context.
    pub cell: Option<CellId>,
    /// All code of the component can name it. Otherwise only a function that has it in its `needs`.
    pub is_everywhere: bool,
}

/// Code of a component that isn't the body of a function, for the rules that are checked when all code is there.
#[derive(Clone, Debug)]
pub(crate) struct Noted {
    pub role: CodeRole,
    pub span: Span,
    /// Mistakes in it are reported elsewhere.
    pub quiet: bool,
    pub effects: Vec<Effect>,
    pub closures: Vec<FuncId>,
}

/// What a piece of code is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CodeRole {
    /// The default of a property.
    Default,
    /// The first value of a state.
    State,
    Computed,
    /// The call of an `async computed`.
    Load,
    /// The value after `watch`.
    Watch,
    /// Anything in the views.
    View,
    /// A statement in a `spec`.
    Spec,
}

/// What is known of a component, next to [`mosaic_ir::Component`].
#[derive(Clone)]
pub(crate) struct CompInfo<'a> {
    pub sort: Sort,
    pub name: Symbol,
    pub def: Option<DefinitionId>,
    pub module: ModuleId,
    pub env: Env,
    pub names: TypeParams,
    pub members: Arc<Map<Symbol, InstanceName>>,
    pub consumed: Vec<Consumed>,
    pub cells: IndexVec<CellId, CellInfo<'a>>,
    /// Cells for facts about the window and the instance, by their names.
    pub facts: Map<&'static str, CellId>,
    /// Cells for what a consumed service offers.
    pub service_cells: Map<(ServiceId, u32), CellId>,
    /// Cells whose code is being checked, the last one innermost, each with the use that asked for it.
    pub open: Vec<(CellId, Span)>,
    /// Members that some code names.
    pub used: Set<Symbol>,
    pub codes: Vec<Noted>,
    /// Members in the order in which they are written.
    pub written: Vec<Written<'a>>,
    /// The specs of a layout or drawing, whose members aren't in `written`.
    pub specs: &'a [ast::Spec],
    /// Cells that need themselves, which was reported.
    pub circles: Set<CellId>,
    /// Where `self.width` or `self.height` is used first.
    pub sizes: Vec<(Symbol, Span)>,
    /// The phases of a gesture.
    pub phases: Vec<Phase<'a>>,
    /// Loops over views without a `key`.
    pub loops: Vec<Loop>,
    /// Services and contexts that were reported as missing, with the fix that adds them.
    pub missing: Set<Symbol>,
    /// Services and contexts that its code uses without saying so, and where.
    pub undeclared: Vec<(Symbol, Span)>,
    /// It is a copy of this one, in which mistakes are reported.
    pub copy_of: Option<CompId>,
    /// The function that it was made for.
    pub made_for: Option<FuncId>,
    /// For what was made for a function: whether it has one root view, if somebody has asked.
    pub has_root: Option<bool>,
    /// Whether its outermost view is a `Span`, so that it is a part of a `Text`, if somebody has asked.
    pub in_text: Option<bool>,
    /// Its properties of the type `TextPart`.
    pub parts: Vec<CellId>,
    /// Problems were reported that make rules about the whole component pointless.
    pub is_broken: bool,
    /// Where its root statement shows another kind of view than the component is, which was reported.
    pub both_kinds: Vec<Span>,
    /// The things among its root statements, if these are several and of both kinds.
    pub things: Vec<Span>,
    /// It shows something that nobody knows, so nobody knows what kind of view it is.
    pub is_unclear: bool,
}

/// A `for` over views without a `key`, which is an error if something in it has a memory.
#[derive(Clone, Debug)]
pub(crate) struct Loop {
    pub body: BlockId,
    /// Everything before the block.
    pub head: Span,
    /// The names in the pattern, with their types.
    pub names: Vec<(Symbol, TyId)>,
    pub module: ModuleId,
}

/// A member with the module that it is written in, which for a service can be another one.
#[derive(Clone, Copy)]
pub(crate) struct Written<'a> {
    pub member: &'a ast::Member,
    pub module: ModuleId,
    /// Mistakes are reported elsewhere: it is a member that an implementation takes over from its service.
    pub quiet: bool,
}

/// How far a cell has been checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CellState {
    New,
    /// Its code is being checked, which is where its type can come from.
    Open,
    Done,
}

/// What is known of a cell, next to [`mosaic_ir::Cell`].
#[derive(Clone)]
pub(crate) struct CellInfo<'a> {
    pub state: CellState,
    /// Its code.
    pub value: Option<&'a ast::Expr>,
    /// The type is written.
    pub typed: bool,
    pub module: ModuleId,
    pub quiet: bool,
    pub def: Option<DefinitionId>,
}

impl CellInfo<'_> {
    /// For a cell without code, or whose code is there already.
    pub fn done(module: ModuleId) -> Self {
        Self {
            state: CellState::Done,
            value: None,
            typed: true,
            module,
            quiet: false,
            def: None,
        }
    }
}

/// The error about a member with the name of another one.
pub(crate) fn second_member(of: &str, name: Ident, first: Span) -> Diagnostic {
    let text = format!("this {of} already has a member `{}`", name.name);
    let diagnostic = Diagnostic::error("component.duplicate_member", name.span, text);
    diagnostic.label(first, "the first one is here")
}

/// Code that is replaced later, or stays after a mistake.
pub(crate) fn no_code(span: Span) -> Code {
    Code::constant(Expr::new(ExprKind::Error, TypeTable::ERROR, span))
}

impl<'a> Checker<'a> {
    /// Makes room for something with instances.
    pub fn new_comp(
        &mut self,
        name: Ident,
        module: ModuleId,
        sort: Sort,
        kind: CompKind,
        env: Env,
        names: TypeParams,
    ) -> CompId {
        let path = format!("{}.{}", self.modules[module].path, name.name);
        let id = self.program.comps.push(Component {
            name: name.name,
            path: Symbol::new(&path),
            kind,
            shows: ViewKind::Flat,
            pixel: None,
            exported: false,
            generics: env.generics.to_vec(),
            cells: IndexVec::new(),
            props: Vec::new(),
            events: Vec::new(),
            consumes: Vec::new(),
            funcs: Vec::new(),
            watches: Vec::new(),
            mounts: Vec::new(),
            page: Vec::new(),
            blocks: IndexVec::new(),
            implements: None,
            specs: Vec::new(),
            uses_size: None,
            kept: BitSet::new(),
            span: name.span,
        });
        let same = self.comps.push(CompInfo {
            sort,
            name: name.name,
            def: None,
            module,
            env,
            names,
            members: Arc::default(),
            consumed: Vec::new(),
            cells: IndexVec::new(),
            facts: Map::default(),
            service_cells: Map::default(),
            open: Vec::new(),
            used: Set::default(),
            codes: Vec::new(),
            written: Vec::new(),
            specs: &[],
            circles: Set::default(),
            sizes: Vec::new(),
            phases: Vec::new(),
            loops: Vec::new(),
            missing: Set::default(),
            undeclared: Vec::new(),
            copy_of: None,
            made_for: None,
            has_root: None,
            in_text: None,
            parts: Vec::new(),
            is_broken: false,
            both_kinds: Vec::new(),
            things: Vec::new(),
            is_unclear: false,
        });
        debug_assert_eq!(id, same);
        id
    }

    /// Adds a cell to a component.
    pub fn new_cell(&mut self, comp: CompId, cell: Cell, info: CellInfo<'a>) -> CellId {
        let id = self.program.comps[comp].cells.push(cell);
        let same = self.comps[comp].cells.push(info);
        debug_assert_eq!(id, same);
        id
    }

    /// The cell for a fact about the window or the size of the instance, made when it is first used.
    pub fn fact_cell(&mut self, comp: CompId, name: &'static str) -> CellId {
        if let Some(cell) = self.comps[comp].facts.get(name) {
            return *cell;
        }
        let (kind, ty) = match name {
            "self.width" => (CellKind::SelfWidth, TypeTable::PX),
            "self.height" => (CellKind::SelfHeight, TypeTable::PX),
            "self.hovered" => (CellKind::SelfIs(Interaction::Hovered), TypeTable::BOOL),
            "self.pressed" => (CellKind::SelfIs(Interaction::Pressed), TypeTable::BOOL),
            "self.focused" => (CellKind::SelfIs(Interaction::Focused), TypeTable::BOOL),
            "dark" | "reduced_motion" | "can_hover" | "window.visible" | "window.active"
            | "window.full_screen" => (CellKind::Environment(Symbol::new(name)), TypeTable::BOOL),
            "direction" => {
                let ty = self.enum_called("TextDirection");
                let kind = CellKind::Environment(Symbol::new(name));
                (kind, ty.unwrap_or(TypeTable::ERROR))
            }
            _ => (CellKind::Environment(Symbol::new(name)), TypeTable::PX),
        };
        let module = self.comps[comp].module;
        let cell = Cell {
            name: Symbol::new(name),
            ty,
            kind,
            block: None,
            span: self.program.comps[comp].span,
        };
        let id = self.new_cell(comp, cell, CellInfo::done(module));
        self.comps[comp].facts.insert(name, id);
        id
    }

    /// The cell for a state or computed value of a service that a component uses.
    pub fn service_cell(&mut self, comp: CompId, service: ServiceId, index: u32) -> CellId {
        if let Some(cell) = self.comps[comp].service_cells.get(&(service, index)) {
            return *cell;
        }
        let of = &self.program.services[service];
        let (name, ty) = of.cells[index as usize];
        let cell = Cell {
            name: Symbol::new(&format!("{}.{name}", of.name)),
            ty,
            kind: CellKind::Service(service, index),
            block: None,
            span: self.program.comps[comp].span,
        };
        let module = self.comps[comp].module;
        let id = self.new_cell(comp, cell, CellInfo::done(module));
        self.comps[comp].service_cells.insert((service, index), id);
        id
    }

    /// The type of a cell, for which its code may have to be checked first.
    pub fn cell_type(&mut self, comp: CompId, cell: CellId, asked: Span) -> TyId {
        if !self.comps[comp].cells[cell].typed
            && self.comps[comp].cells[cell].state == CellState::New
        {
            self.cell_code(comp, cell, asked);
        }
        self.program.comps[comp].cells[cell].ty
    }

    /// The signature of something that views can call.
    pub fn view_sig(&self, id: OtherId) -> Option<Arc<ViewSig>> {
        self.views.get(&id).cloned()
    }

    /// Whether a component has something for code that needs a service or context. It counts as used then.
    pub fn comp_has(&mut self, comp: CompId, what: Needed) -> bool {
        let found = self.comps[comp]
            .consumed
            .iter_mut()
            .find(|c| c.what == what);
        found.map(|c| c.used = true).is_some()
    }

    /// `a component`, `a service`: for messages.
    pub fn comp_word(&self, comp: CompId) -> &'static str {
        match self.comps[comp].sort {
            Sort::Service(_) => "service",
            Sort::Gesture => "gesture",
            _ => "component",
        }
    }
}
