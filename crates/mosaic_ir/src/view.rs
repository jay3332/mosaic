//! Components and views.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId};
use mosaic_base::{BitSet, Span, Symbol, index::IndexVec};

use crate::{
    BlockId, CellId, Code, ContextId, Expr, Func, FuncId, GenericParam, Implements, Pattern,
    Provided, ServiceId, TyId, TypeTable,
};

/// Anything with instances.
#[derive(Clone, Debug)]
pub struct Component {
    /// Its name.
    pub name: Symbol,
    /// Dotted module path and name, unique in the program: `cards.track_row.TrackRow`.
    pub path: Symbol,
    /// Which kind of thing it is.
    pub kind: CompKind,
    /// Where it can stand: the kind of its root view.
    pub shows: ViewKind,
    /// How a drawing gives the color at each position, if it is written so.
    pub pixel: Option<Pixel>,
    /// `export`
    pub exported: bool,
    /// Type parameters. Empty after `mono`.
    pub generics: Vec<GenericParam>,
    /// Values owned by an instance.
    pub cells: IndexVec<CellId, Cell>,
    /// Properties in declaration order.
    pub props: Vec<Prop>,
    /// Events in declaration order.
    pub events: Vec<Event>,
    /// Services it uses.
    pub consumes: Vec<ServiceId>,
    /// Functions, for tools. Handlers are not included.
    pub funcs: Vec<(Symbol, FuncId)>,
    /// `watch` members.
    pub watches: Vec<Watch>,
    /// `mount` members: async functions without parameters.
    pub mounts: Vec<FuncId>,
    /// What it says about the page that it is shown on, with `page(…)`: each fact at most once.
    pub page: Vec<(PageFact, Code)>,
    /// View blocks. The first is the root, for kinds that have views.
    pub blocks: IndexVec<BlockId, Block>,
    /// The service it implements.
    pub implements: Option<Implements>,
    /// Specs.
    pub specs: Vec<Spec>,
    /// The sides of its size that its text names. An instance is told its size after the first layout if there is one, and later when one
    /// of these has changed. There after `mono`; `None` says that nothing in the component is written down yet (see [`crate::text`]).
    pub uses_size: Option<Sides>,
    /// The `let`s of its blocks that a function names. Such a cell keeps the value that the views were last updated with, and everybody reads
    /// that, while the others of the kind [`CellKind::Let`] are computed when a view reads them. There after `mono` too, with `uses_size`.
    pub kept: BitSet,
    /// Where it is declared.
    pub span: Span,
}

/// Kinds of views, by where they can stand. Nothing makes one kind out of another. After `mono` all have the type of flat ones.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ViewKind {
    /// Among flat views, with the type `View`.
    #[default]
    Flat,
    /// Among things in space, with the type `ScenePart`.
    Thing,
}

impl ViewKind {
    /// Every kind.
    pub const ALL: [Self; 2] = [Self::Flat, Self::Thing];

    /// The name of the type of such views. The library also has what all of them take under it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Flat => "View",
            Self::Thing => "ScenePart",
        }
    }

    /// The type that views of this kind have.
    pub const fn ty(self) -> TyId {
        match self {
            Self::Flat => TypeTable::VIEW,
            Self::Thing => TypeTable::SCENE_PART,
        }
    }

    /// The kind of views with this type, if it is one of views.
    pub fn of(ty: TyId) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.ty() == ty)
    }

    /// The kind of a node.
    pub const fn of_node(node: NodeKind) -> Self {
        if node.is_thing() {
            Self::Thing
        } else {
            Self::Flat
        }
    }

    /// The kind of what stands in a node.
    pub const fn in_node(node: NodeKind) -> Self {
        if node.is_thing() && !node.is_laid_out_alone() || matches!(node, NodeKind::SceneView) {
            Self::Thing
        } else {
            Self::Flat
        }
    }
}

/// Something that a page says about itself. Of all components that are shown, the last one that says it counts, in the order of the tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PageFact {
    /// `string`: the title of the window too, on every target.
    Title,
    /// `string`
    Description,
    /// `image?`: what is shown where people link to it.
    Picture,
    /// `bool`: whether search engines may list it.
    Listed,
    /// `Json?`: structured data.
    About,
    /// `List<string>`: addresses of other forms of it.
    Also,
}

impl PageFact {
    /// All of them.
    pub const ALL: [Self; 6] = [
        Self::Title,
        Self::Description,
        Self::Picture,
        Self::Listed,
        Self::About,
        Self::Also,
    ];

    /// Its name in the program.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Description => "description",
            Self::Picture => "picture",
            Self::Listed => "listed",
            Self::About => "about",
            Self::Also => "also",
        }
    }

    /// The one with this name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|fact| fact.name() == name)
    }
}

/// Sides of a size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Sides {
    /// `self.width`
    pub width: bool,
    /// `self.height`
    pub height: bool,
}

impl Sides {
    /// Whether it is one of them or both.
    pub const fn any(self) -> bool {
        self.width || self.height
    }
}

/// Kinds of [`Component`].
#[derive(Clone, Debug)]
pub enum CompKind {
    /// Has views.
    View,
    /// Implements a service. Its cells can be read by consumers.
    Service,
    /// Recognizes input. `phase` holds the number of the current phase; handlers are per phase.
    Gesture {
        /// The cell holding the phase number.
        phase: CellId,
        /// Handlers of each phase.
        phases: Vec<Vec<Handler>>,
    },
    /// Places children with `arrange(children, limits) -> Size`.
    Layout(FuncId),
    /// Paints with `paint(canvas, size)`. With a [`Component::pixel`], this asks it for the colors, which is slow, and an effect paints
    /// nothing.
    Draw(FuncId),
    /// A native view, with its implementation per target.
    Platform(Vec<(Symbol, String)>),
}

/// A drawing as a function from a position to a color, which can run on a graphics card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pixel {
    /// `pixel(at, size) -> Color`, and for an effect `pixel(at, size, behind) -> Color`.
    pub func: FuncId,
    /// Whether it is an effect, which sees what is behind it.
    pub behind: bool,
}

/// A value owned by an instance, or by an instance of one of its blocks.
#[derive(Clone, Debug)]
pub struct Cell {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// Where its value comes from.
    pub kind: CellKind,
    /// The block that introduces it; `None` for members.
    pub block: Option<BlockId>,
    /// Where it is declared.
    pub span: Span,
}

/// Where a cell's value comes from.
#[derive(Clone, Debug)]
pub enum CellKind {
    /// Given by the parent.
    Prop,
    /// Starts with this value, then assigned by functions of the component.
    State(Code),
    /// Always equal to this pure code.
    Computed(Code),
    /// A `Load`, from running this async call again whenever its dependencies change. `value` is the cell holding the last ready value.
    Async {
        /// The call.
        call: Code,
        /// `Load` case that holds the result type, and whether the call gives a `Result`.
        fallible: bool,
        /// What the text of the program says about it. There after `mono`.
        text: Option<Box<LoadText>>,
    },
    /// The last `ready` value of an [`CellKind::Async`] cell, as an optional.
    LastValue(CellId),
    /// A context.
    Context(ContextId),
    /// A cell of a consumed service: which service, and which of its [`crate::Service::cells`].
    Service(ServiceId, u32),
    /// An item of a `for`, or something bound by its pattern.
    Item,
    /// Bound by a view `match` or `if let`.
    Bound,
    /// `let` in a view block. If a function names it, it is in [`Component::kept`]: then its code runs when its block is made and updated, after
    /// the cells of the blocks around and those before it, and before the views of its block. If none does, only views and other `let`s read it,
    /// and it is computed when one of them needs it, like a computed value.
    Let(Code),
    /// A parameter of a slot.
    SlotParam,
    /// Width the root view was last given.
    SelfWidth,
    /// Height the root view was last given.
    SelfHeight,
    /// Whether the pointer, a press or the focus is somewhere in the component: what this is for its root view. `self.hovered`,
    /// `self.pressed` and `self.focused`, and none of the others.
    SelfIs(Interaction),
    /// A fact about the surroundings: `window.width`, `window.height`, `window.visible`, `window.active`, `window.full_screen`, `dark`, `reduced_motion`, `can_hover`,
    /// `direction`. A component that implements a service can have `window.visible`, `window.active` and `window.full_screen` too: there they are true if they are for
    /// any window.
    Environment(Symbol),
}

/// What decides when an `async computed` runs, besides [`Code::needs_size`] of its call. It comes from the text of the program (see
/// [`crate::text`]), so it can't be found out again once the call has been optimized.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LoadText {
    /// Its inputs, in the order of the cells: it runs again when the value of one differs from the one that it had when the last run started.
    pub inputs: Vec<CellId>,
    /// Cells that its text names, but that aren't inputs because it can write them.
    pub written: BitSet,
    /// What the computed values among these are made from by the text. The call can have the code of one in it that was folded elsewhere since.
    pub sources: BitSet,
    /// It waits for nothing but [`ExprKind::Background`](crate::ExprKind::Background), calls no service and writes no state. Then a run whose inputs
    /// have changed may go on for a while ([`OUTDATED_FOR`]) before the next one begins, and if it ends by then, its result is the last value,
    /// while the cell stays `loading`.
    pub only_computes: bool,
}

/// For how long, in ms, a run of an `async computed` that [only computes](LoadText::only_computes) may go on, counted from the first change of an
/// input since it began.
pub const OUTDATED_FOR: f64 = 250.0;

/// A property.
#[derive(Clone, Debug)]
pub struct Prop {
    /// Its cell.
    pub cell: CellId,
    /// Used when the parent leaves it out. `None` means required.
    pub default: Option<Code>,
}

/// An event.
#[derive(Clone, Debug)]
pub struct Event {
    /// Its name.
    pub name: Symbol,
    /// Parameters.
    pub params: Vec<(Symbol, TyId)>,
    /// May be left unhandled.
    pub optional: bool,
    /// Where it is declared.
    pub span: Span,
}

/// `watch e { … }`
#[derive(Clone, Debug)]
pub struct Watch {
    /// The value watched.
    pub value: Code,
    /// Async function without parameters.
    pub func: FuncId,
}

/// `spec { … }`
#[derive(Clone, Debug)]
pub struct Spec {
    /// Conditions on inputs.
    pub givens: Vec<Code>,
    /// What must be proved.
    pub asserts: Vec<Code>,
    /// What is measured: condition and device profile.
    pub budgets: Vec<(Code, Option<Symbol>)>,
    /// Where it is.
    pub span: Span,
}

/// Views that come and go together.
#[derive(Clone, Debug)]
pub struct Block {
    /// The block it is nested in. `None` for the root.
    pub parent: Option<BlockId>,
    /// Cells set by whoever makes an instance: `for` items, bound names, slot parameters.
    pub params: Vec<CellId>,
    /// `let` cells, in order.
    pub lets: Vec<CellId>,
    /// Views in order.
    pub views: Vec<View>,
}

/// One view, or something that produces views.
// Views are held in short vectors and mostly are the two boxed cases, so boxing codes would only cost.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum View {
    /// A node of the scene.
    Node(Box<Node>),
    /// An instance of a component.
    Comp(Box<CompUse>),
    /// `if`
    If {
        /// A `bool`, or a pattern test that binds cells of `then`.
        cond: Code,
        /// Shown when it holds.
        then: BlockId,
        /// Shown otherwise.
        or_else: Option<BlockId>,
        /// Where it is.
        span: Span,
    },
    /// `match`
    Match {
        /// The value examined.
        value: Code,
        /// Patterns bind cells of their block.
        arms: Vec<ViewArm>,
        /// Where it is.
        span: Span,
    },
    /// `for`
    For {
        /// The items: a list, set, map or range (as [`crate::Iter`]).
        iter: Code,
        /// `Some((exclusive))` when `iter` is a `(start, end)` tuple describing a range.
        range: Option<bool>,
        /// Binds each item to cells of the block.
        pattern: Pattern,
        /// Identity of an item, evaluated with the block's cells set. Without one, position is the identity.
        key: Option<Code>,
        /// Shown for each item.
        body: BlockId,
        /// Where it is.
        span: Span,
    },
    /// A `View` value: `children`, a slot, or the result of a function.
    Slot {
        /// An expression of type `View`.
        value: Code,
        /// Where it is.
        span: Span,
    },
    /// `provide context = e { … }`
    ProvideContext {
        /// The context.
        context: ContextId,
        /// Its value.
        value: Code,
        /// Where it applies.
        body: BlockId,
    },
    /// `provide service = Impl() { … }`
    ProvideService {
        /// The service.
        service: ServiceId,
        /// The implementation.
        value: Provided,
        /// Where it applies.
        body: BlockId,
    },
}

/// One arm of a view `match`.
#[derive(Clone, Debug)]
pub struct ViewArm {
    /// What it matches.
    pub pattern: Pattern,
    /// Extra condition.
    pub guard: Option<Code>,
    /// Shown when it matches.
    pub body: BlockId,
}

/// A node of the scene.
#[derive(Clone, Debug)]
pub struct Node {
    /// What it is.
    pub kind: NodeKind,
    /// The implementation, for `Canvas`, `Custom` and `Platform` nodes.
    pub comp: Option<Box<CompUse>>,
    /// Property values. Each property appears once; the checker has applied precedence.
    pub attrs: Vec<Attr>,
    /// `when` rules, later ones winning. They never repeat a property that a stronger source sets.
    pub rules: Vec<Rule>,
    /// Handlers.
    pub handlers: Vec<Handler>,
    /// Gestures attached with `use`.
    pub gestures: Vec<CompUse>,
    /// This is the component's root, and takes [`CompUse::outer`] attributes, rules and handlers.
    pub is_root: bool,
    /// Children.
    pub children: Vec<View>,
    /// Where it is.
    pub span: Span,
}

/// A property and its value.
#[derive(Clone, Debug)]
pub struct Attr {
    /// Which property.
    pub prop: PropId,
    /// Its value, encoded as [`PropId::kind`] says: lengths are `float`-like, enums are the abi enum of the same name,
    /// `Label.decorative` becomes `hidden`. Of an optional type, `none` leaves the property to what is below: earlier rules, the
    /// node's own value, then the default.
    pub value: Code,
}

/// `when c { … }`
#[derive(Clone, Debug)]
pub struct Rule {
    /// When it applies.
    pub cond: StyleCond,
    /// Values while it does.
    pub attrs: Vec<Attr>,
}

/// The condition of a [`Rule`].
#[derive(Clone, Debug)]
pub enum StyleCond {
    /// Checked by the runtime.
    Interaction(Interaction),
    /// Dark theme in use.
    Dark,
    /// The user asked for less motion.
    ReducedMotion,
    /// The main pointer can be over something without pressing it.
    CanHover,
    /// The width the component was given is in this range, in px: at least, below. Backends may use container queries.
    SelfWidth(Option<f64>, Option<f64>),
    /// Same for the window.
    WindowWidth(Option<f64>, Option<f64>),
    /// Any other `bool`.
    Code(Code),
    /// Doesn't hold.
    Not(Box<StyleCond>),
    /// All hold.
    All(Vec<StyleCond>),
    /// One holds.
    Any(Vec<StyleCond>),
}

/// An event handler.
#[derive(Clone, Debug)]
pub struct Handler {
    /// The event.
    pub event: HandlerEvent,
    /// Takes the event's parameters. May be async, which starts a task.
    pub func: FuncId,
    /// Where it is.
    pub span: Span,
}

/// Which event a [`Handler`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerEvent {
    /// Sent by the runtime.
    Scene(EventId),
    /// Declared by the component, by position in [`Component::events`].
    Comp(u32),
}

/// An instance of a component in a view.
#[derive(Clone, Debug)]
pub struct CompUse {
    /// The component.
    pub comp: crate::CompId,
    /// Type arguments. Empty after `mono`.
    pub type_args: Vec<TyId>,
    /// Values of properties. One that isn't here has its default.
    pub props: Vec<(CellId, Code)>,
    /// Handlers of its events.
    pub handlers: Vec<Handler>,
    /// Universal attributes given at the call site, applied to the root node over its own.
    pub outer: Vec<Attr>,
    /// `when` rules given at the call site.
    pub outer_rules: Vec<Rule>,
    /// Built-in event handlers given at the call site, added to the root node.
    pub outer_handlers: Vec<Handler>,
    /// Gestures attached at the call site.
    pub outer_gestures: Vec<CompUse>,
    /// Where it is.
    pub span: Span,
}

impl Component {
    /// The cell with this name among the members.
    pub fn member(&self, name: Symbol) -> Option<CellId> {
        self.cells
            .iter_enumerated()
            .find(|(_, c)| c.block.is_none() && c.name == name)
            .map(|(id, _)| id)
    }

    /// Whether tests put it in the place of `clock` or `random`, also of a program that doesn't name it.
    pub fn is_stand_in(&self) -> bool {
        self.implements.is_some() && matches!(self.name.as_str(), "TestClock" | "TestRandom")
    }
}

impl View {
    /// Whether it shows nothing until the size of the instance that it belongs to is known.
    pub fn waits(&self) -> bool {
        match self {
            Self::If { cond: code, .. }
            | Self::Slot { value: code, .. }
            | Self::ProvideContext { value: code, .. } => code.needs_size,
            Self::Match { value, arms, .. } => {
                let mut guards = arms.iter().flat_map(|arm| &arm.guard);
                value.needs_size || guards.any(|guard| guard.needs_size)
            }
            Self::For { iter, key, .. } => {
                iter.needs_size || key.as_ref().is_some_and(|key| key.needs_size)
            }
            Self::Node(node) => node.comp.as_ref().is_some_and(|inner| inner.waits()),
            Self::Comp(usage) => usage.waits(),
            Self::ProvideService { value, .. } => {
                value.props.iter().any(|(_, code)| code.needs_size)
            }
        }
    }
}

impl CompUse {
    /// Whether a property is given something that needs the size of the instance that the call belongs to.
    pub fn waits(&self) -> bool {
        self.props.iter().any(|(_, code)| code.needs_size)
    }
}

impl Func {
    /// Reads any of these cells.
    pub fn reads_any(&self, cells: &BitSet) -> bool {
        self.reads.intersects(cells)
    }
}

impl StyleCond {
    /// Calls `f` for every code and expression inside.
    pub fn visit_code(&self, f: &mut dyn FnMut(&Code)) {
        match self {
            Self::Code(code) => f(code),
            Self::Not(c) => c.visit_code(f),
            Self::All(cs) | Self::Any(cs) => cs.iter().for_each(|c| c.visit_code(f)),
            _ => {}
        }
    }
    /// True when the runtime can decide it without program code.
    pub fn is_native(&self) -> bool {
        match self {
            Self::Code(_) => false,
            Self::Not(c) => c.is_native(),
            Self::All(cs) | Self::Any(cs) => cs.iter().all(Self::is_native),
            _ => true,
        }
    }
}

/// Convenience for building attributes.
impl Attr {
    /// Makes an attribute from an expression without dependencies.
    pub fn constant(prop: PropId, expr: Expr) -> Self {
        Self {
            prop,
            value: Code::constant(expr),
        }
    }
}
