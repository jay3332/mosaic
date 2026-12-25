//! What is decided about a component before any of its text is written: its frames, the names and numbers of everything in them, and which
//! bits say that something changed.

use std::collections::{BTreeMap, BTreeSet};

use mosaic_abi::{EventId, PropId};
use mosaic_base::{Idx, IndexVec, Symbol};
use mosaic_ir::style::{Layer, Styles};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompKind, CompUse, Component, ContextId, Handler,
    HandlerEvent, Node, Pattern, Provided, ServiceId, View, ViewArm,
};

use super::reads::{self, Reads};
use crate::code::Problem;
use crate::context::Cx;
use crate::maps::HashSet;
use crate::names::{self, Names};

/// Something whose value changes by itself, so that what is made from it has to be looked at again.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Source {
    /// A cell that is stored somewhere.
    Cell(CellId),
    /// Anything in a service, for code that calls its functions.
    Service(ServiceId),
    /// The theme, for code that reads its values.
    Theme,
    /// The width of the instance.
    Width,
}

/// Where the value of a cell is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum How {
    /// In a field.
    Stored,
    /// In a field, after the function for it was called, which computes it when it has to.
    Computed,
    /// A property that the parent can leave out, with a default that changes: as `Computed` unless this bit of `given` is set.
    Given(u32),
    /// In a field that the views compute before they look at it. Other code calls a function that computes it.
    Let,
    /// Only what the function gives: there are too many to remember them all.
    Fresh,
    /// In what the window knows: the way to it, and its number.
    Around(&'static str, u32),
    /// The value of a context.
    Context(ContextId),
    /// A cell of a service.
    Service(ServiceId, u32),
}

/// A cell of a component.
#[derive(Clone, Debug)]
pub(crate) struct CellPlan {
    /// The frame that has it.
    pub frame: usize,
    /// Its field.
    pub field: String,
    pub how: How,
    /// The function that computes it.
    pub get: String,
    /// The function with which a parent gives it another value.
    pub set: String,
}

/// What an instance follows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum LinkTo {
    Around,
    Context(ContextId),
    Service(ServiceId),
}

/// What a frame is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FrameKind {
    /// An instance.
    Inst,
    /// An item of a `for`.
    Item,
    /// A block that is shown through a view value.
    Shown,
}

/// How many outermost nodes something has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Yield {
    /// Always the same one.
    One,
    /// One or none, and it can be another one later.
    Changing,
    /// Any number.
    Many,
}

/// What comes and goes as one.
#[derive(Clone, Debug)]
pub(crate) struct Frame<'p> {
    pub kind: FrameKind,
    /// The one around it in the source. The instance has itself.
    pub up: usize,
    /// How many are around it.
    pub depth: usize,
    /// Its struct in C, and the start of the names of its functions.
    pub name: String,
    /// The block, if there are views.
    pub block: Option<BlockId>,
    pub views: Vec<Piece<'p>>,
    pub yields: Yield,
}

impl Frame<'_> {
    /// The name of the pointer to it.
    pub fn var(&self) -> &'static str {
        crate::code::function::FRAMES[self.depth.min(7)]
    }
    /// The way from its struct to its `mos_frame`.
    pub fn header(&self) -> &'static str {
        match self.kind {
            FrameKind::Inst => "inst.frame",
            FrameKind::Item => "block.frame",
            FrameKind::Shown => "shown.block.frame",
        }
    }
    /// `&self->inst.frame`
    pub fn as_frame(&self) -> String {
        format!("&{}->{}", self.var(), self.header())
    }
}

/// A view, or something that makes views.
#[derive(Clone, Debug)]
pub(crate) enum Piece<'p> {
    Node(NodePiece<'p>),
    Comp(UsePiece<'p>),
    Choice(ChoicePiece<'p>),
    For(ForPiece<'p>),
    Slot(SlotPiece<'p>),
    Provide(ProvidePiece<'p>),
}

/// A node.
#[derive(Clone, Debug)]
pub(crate) struct NodePiece<'p> {
    /// Its field or variable, as in `text_77`.
    pub name: String,
    pub node: &'p Node,
    pub layer: LayerPiece<'p>,
    /// The `draw` or `layout` behind it.
    pub inner: Option<UsePiece<'p>>,
    pub children: Vec<Piece<'p>>,
    /// Its position, if it has handlers for `appear` or `disappear`.
    pub pos: u32,
}

/// What a node, or the use of a component, puts on a node.
#[derive(Clone, Debug)]
pub(crate) struct LayerPiece<'p> {
    /// The start of the names of its tables and functions, as in `App_62`.
    pub name: String,
    pub made: Layer<'p>,
    pub handlers: &'p [Handler],
    pub gestures: Vec<UsePiece<'p>>,
    pub theme: Option<&'p Code>,
    /// The field that says whether it had its first layout, if someone wants to know.
    pub wait: Option<String>,
}

impl LayerPiece<'_> {
    /// The handler for an event of the scene.
    pub fn handler(&self, event: EventId) -> Option<&Handler> {
        self.handlers
            .iter()
            .find(|h| h.event == HandlerEvent::Scene(event))
    }
}

/// The use of a component.
#[derive(Clone, Debug)]
pub(crate) struct UsePiece<'p> {
    /// Its field.
    pub name: String,
    pub pos: u32,
    pub usage: &'p CompUse,
    /// What it adds to the root of the component.
    pub outer: Option<LayerPiece<'p>>,
    /// A property depends on a size that isn't known at first.
    pub waits: bool,
}

/// `if` and `match`, and what waits for a size.
#[derive(Clone, Debug)]
pub(crate) struct ChoicePiece<'p> {
    /// The field with the number of the branch, which is 0 when there is none.
    pub name: String,
    pub pos: u32,
    pub on: On<'p>,
    /// Branch 1, 2 and so on.
    pub branches: Vec<Branch<'p>>,
    pub waits: bool,
    /// The box that is there instead of the root view while the size isn't known.
    pub stand_in: Option<String>,
    pub line: mosaic_base::Span,
}

/// What decides about the branch.
#[derive(Clone, Copy, Debug)]
pub(crate) enum On<'p> {
    If(&'p Code),
    Match(&'p Code, &'p [ViewArm]),
    /// It has one branch, which is there when the size is known.
    Size,
}

/// One branch.
#[derive(Clone, Debug)]
pub(crate) struct Branch<'p> {
    pub block: Option<BlockId>,
    pub views: Vec<Piece<'p>>,
}

/// `for`
#[derive(Clone, Debug)]
pub(crate) struct ForPiece<'p> {
    pub name: String,
    pub pos: u32,
    pub iter: &'p Code,
    pub range: Option<bool>,
    pub pattern: &'p Pattern,
    pub key: Option<&'p Code>,
    /// The frame of its items.
    pub frame: usize,
    /// Only the items exist that can be seen.
    pub lazy: bool,
    pub waits: bool,
    pub line: mosaic_base::Span,
}

/// A view value.
#[derive(Clone, Debug)]
pub(crate) struct SlotPiece<'p> {
    pub name: String,
    pub pos: u32,
    pub value: &'p Code,
    pub waits: bool,
}

/// `provide`
#[derive(Clone, Debug)]
pub(crate) struct ProvidePiece<'p> {
    pub name: String,
    /// The views in it have positions from here up to, but not including, `end`.
    pub pos: u32,
    pub end: u32,
    pub what: Provides<'p>,
    pub block: BlockId,
    pub views: Vec<Piece<'p>>,
}

/// An `async computed`.
#[derive(Clone, Debug)]
pub(crate) struct LoadPlan {
    pub cell: CellId,
    /// The cell with the last value that arrived.
    pub last: Option<CellId>,
    /// The start of the names of its fields.
    pub name: String,
    pub inputs: Vec<CellId>,
    pub waits: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Provides<'p> {
    Context(ContextId, &'p Code),
    Service(ServiceId, &'p Provided),
}

/// Everything about a component.
#[derive(Clone, Debug)]
pub(crate) struct Plan<'p> {
    pub id: CompId,
    pub comp: &'p Component,
    /// Its struct in C, and the start of the names of its functions.
    pub name: String,
    /// The function that makes an instance.
    pub new: String,
    /// The instance is the first one.
    pub frames: Vec<Frame<'p>>,
    /// The frame that has the cells of a block.
    pub frame_of: IndexVec<BlockId, usize>,
    pub cells: IndexVec<CellId, CellPlan>,
    pub links: Vec<(LinkTo, String)>,
    /// The field with the last value of each `watch`. The one for its task has `_run` behind it.
    pub watches: Vec<String>,
    /// What loads.
    pub loads: Vec<LoadPlan>,
    /// The use of the component can give a function that its root is given to.
    pub is_dressed: bool,
    /// Sources that `watch` and `async computed` look at.
    pub seen: BTreeSet<Source>,
    /// The bit of each source that views look at.
    pub dirty: BTreeMap<Source, u32>,
    /// The bit of each computed cell that is remembered.
    pub stale: BTreeMap<CellId, u32>,
    /// The sources that each of those depends on.
    pub from: BTreeMap<CellId, BTreeSet<Source>>,
    /// For cells of a service that others read: what `dirty` gets when it has another value. For a service, the first bits are for the cells of its
    /// interface in their order, and the next one says that anything has changed.
    pub tells: BTreeMap<CellId, u32>,
    /// Values that are provided by the instance itself, by position: the bit that says that they have to be computed, which is also the one in
    /// `dirty` for one that has changed.
    pub gives: BTreeMap<u32, u32>,
    /// What each of these depends on.
    pub gives_from: BTreeMap<u32, BTreeSet<Source>>,
    /// Names of the events.
    pub events: Vec<String>,
    /// Instances need the size of their root.
    pub uses_size: bool,
    pub problems: Vec<Problem>,
}

impl<'p> Plan<'p> {
    /// The sources in what some code reads.
    pub fn sources(&self, reads: &Reads) -> BTreeSet<Source> {
        let mut found: BTreeSet<Source> = (reads.cells.iter().map(CellId::new))
            .filter(|cell| {
                !matches!(self.cells[*cell].how, How::Computed | How::Let | How::Fresh)
            })
            .map(|cell| match self.comp.cells[cell].kind {
                CellKind::SelfWidth => Source::Width,
                _ => Source::Cell(cell),
            })
            .collect();
        if reads.width {
            found.insert(Source::Width);
        }
        found.extend(reads.services.iter().copied().map(Source::Service));
        if reads.theme {
            found.insert(Source::Theme);
        }
        found
    }

    /// The bits of what some code reads.
    pub fn bits(&self, reads: &Reads) -> u32 {
        (self.sources(reads).iter())
            .filter_map(|s| self.dirty.get(s))
            .fold(0, |all, bit| all | bit)
    }

    /// The bits of the computed cells and provided values that depend on a source.
    pub fn stales(&self, source: Source) -> u32 {
        let cells = (self.from.iter())
            .filter(|(_, from)| from.contains(&source))
            .filter_map(|(cell, _)| self.stale.get(cell));
        let given = (self.gives_from.iter())
            .filter(|(_, from)| from.contains(&source))
            .filter_map(|(pos, _)| self.gives.get(pos));
        cells.chain(given).fold(0, |all, bit| all | bit)
    }

    /// Every bit of computed cells and provided values.
    pub fn all_stale(&self) -> u32 {
        (self.stale.values().chain(self.gives.values())).fold(0, |all, bit| all | bit)
    }

    /// Bits in a condition behind `dirty &`.
    pub fn bit_set(&self, bits: u32) -> String {
        self.bit_names(bits)
    }

    /// The bits that the code in a frame looks at, with that in the frames inside of it.
    pub fn bits_in(&self, cx: &Cx, frame: usize) -> u32 {
        let mut all = 0;
        for (at, of) in self.frames.iter().enumerate() {
            let mut up = at;
            while up != frame && up != 0 {
                up = self.frames[up].up;
            }
            if up == frame {
                let mut look = |reads: &Reads| all |= self.bits(reads);
                super::codes::in_frame(cx, self, at, &of.views, &mut look);
            }
        }
        all
    }

    /// The link to something that the instance follows.
    pub fn link(&self, to: LinkTo) -> Option<&str> {
        (self.links.iter())
            .find(|(of, _)| *of == to)
            .map(|(_, name)| name.as_str())
    }

    /// Whether the value of a property can be left out by whoever makes an instance.
    pub fn given(&self, cell: CellId) -> Option<u32> {
        match self.cells[cell].how {
            How::Given(bit) => Some(bit),
            _ => None,
        }
    }
}

/// Whether some code of a component can only run when the size of the instance is known.
pub(crate) fn waits(cx: &Cx, comp: CompId, code: &Code) -> bool {
    reads::of(cx.program, comp, &code.expr)
        .cells
        .iter()
        .any(|cell| {
            matches!(
                cx.program.comps[comp].cells[CellId::new(cell)].kind,
                CellKind::SelfWidth | CellKind::SelfHeight
            )
        })
}

fn waits_any(cx: &Cx, comp: CompId, props: &[(CellId, Code)]) -> bool {
    props.iter().any(|(_, code)| waits(cx, comp, code))
}

/// How many outermost nodes the instances of a component have.
pub(crate) fn yield_of(cx: &Cx, comp: CompId, around: &mut Vec<CompId>) -> Yield {
    let of = &cx.program.comps[comp];
    if of.blocks.is_empty() || around.contains(&comp) {
        return Yield::Many;
    }
    around.push(comp);
    let found = yield_of_block(cx, comp, BlockId::new(0), around);
    around.pop();
    found
}

pub(crate) fn yield_of_block(
    cx: &Cx,
    comp: CompId,
    block: BlockId,
    around: &mut Vec<CompId>,
) -> Yield {
    let view = match cx.program.comps[comp].blocks[block].views.as_slice() {
        [] => return Yield::Changing,
        [view] => view,
        _ => return Yield::Many,
    };
    let mut both = |blocks: &[BlockId]| {
        let is_one = |b: &BlockId| yield_of_block(cx, comp, *b, around) != Yield::Many;
        if blocks.iter().all(is_one) {
            Yield::Changing
        } else {
            Yield::Many
        }
    };
    match view {
        View::Node(node) => match &node.comp {
            Some(inner) if waits_any(cx, comp, &inner.props) => Yield::Changing,
            _ => Yield::One,
        },
        View::Comp(usage) => match yield_of(cx, usage.comp, around) {
            Yield::One if waits_any(cx, comp, &usage.props) => Yield::Changing,
            found => found,
        },
        View::If { then, or_else, .. } => {
            both(&[Some(*then), *or_else].into_iter().flatten().collect::<Vec<_>>())
        }
        View::Match { arms, .. } => both(&arms.iter().map(|a| a.body).collect::<Vec<_>>()),
        View::ProvideContext { value, body, .. } => {
            match yield_of_block(cx, comp, *body, around) {
                Yield::One if waits(cx, comp, value) => Yield::Changing,
                found => found,
            }
        }
        View::ProvideService { value, body, .. } => {
            match yield_of_block(cx, comp, *body, around) {
                Yield::One if waits_any(cx, comp, &value.props) => Yield::Changing,
                found => found,
            }
        }
        _ => Yield::Many,
    }
}

/// Makes the plan of a component.
pub(crate) fn plan<'p>(
    cx: &Cx<'p>,
    styles: &mut Styles,
    names: &mut Names,
    id: CompId,
    name: String,
    facts: &Facts,
) -> Plan<'p> {
    let program = cx.program;
    let comp = &program.comps[id];
    let mut fields = Names::default();
    for name in [
        "inst", "block", "shown", "shows", "on", "cx", "given", "dress", "dress_cx", "source",
        "calls", "has_size", "size",
    ] {
        fields.reserve(name);
    }
    let mut builder = Builder {
        cx,
        styles,
        names,
        fields,
        id,
        comp,
        frames: Vec::new(),
        frame_of: comp.blocks.iter().map(|_| usize::MAX).collect(),
        pos: 1,
        frame: 0,
        problems: Vec::new(),
    };
    builder.frames.push(Frame {
        kind: FrameKind::Inst,
        up: 0,
        depth: 0,
        name: name.clone(),
        block: None,
        views: Vec::new(),
        yields: Yield::Many,
    });
    // The fields of cells come first, so that they keep the names of the program.
    let mut cells: IndexVec<CellId, CellPlan> = (comp.cells.iter())
        .map(|cell| CellPlan {
            frame: 0,
            field: match &cell.kind {
                CellKind::Context(_) | CellKind::Service(..) | CellKind::Environment(_) => {
                    String::new()
                }
                CellKind::SelfWidth => "size.width".into(),
                CellKind::SelfHeight => "size.height".into(),
                _ => builder.field(cell.name.as_str()),
            },
            how: How::Stored,
            get: String::new(),
            set: String::new(),
        })
        .collect();
    let links = builder.links();
    let watches = (comp.watches.iter())
        .map(|w| builder.piece_name("watch", w.value.expr.span))
        .collect();
    let mut loads: Vec<LoadPlan> = Vec::new();
    for (cell, of) in comp.cells.iter_enumerated() {
        let CellKind::Async { call, text, .. } = &of.kind else {
            continue;
        };
        let known;
        let text = match text {
            Some(text) => &**text,
            None => {
                known = mosaic_ir::text::load(program, id, &call.expr);
                &known
            }
        };
        loads.push(LoadPlan {
            cell,
            last: (comp.cells.iter_enumerated())
                .find(|(_, c)| matches!(c.kind, CellKind::LastValue(of) if of == cell))
                .map(|(last, _)| last),
            name: builder.field(&format!("{}_load", names::plain(of.name.as_str()))),
            inputs: text.inputs.clone(),
            waits: text.waits,
        });
    }
    if !comp.blocks.is_empty() {
        let root = BlockId::new(0);
        let views = builder.block(root, 0);
        builder.frames[0].block = Some(root);
        builder.frames[0].views = views;
        builder.frames[0].yields = yield_of(cx, id, &mut Vec::new());
        if builder.frames[0].yields == Yield::Changing {
            let mut views = std::mem::take(&mut builder.frames[0].views);
            builder.stand_ins(&mut views);
            builder.frames[0].views = views;
        }
        builder.shown_blocks();
    }
    let uses_size = builder.uses_size();
    let Builder {
        names,
        frames,
        frame_of,
        problems,
        ..
    } = builder;
    let mut given = 0;
    for (cell, of) in comp.cells.iter_enumerated() {
        cells[cell].frame = of.block.map_or(0, |b| frame_of[b]);
        cells[cell].how = match &of.kind {
            CellKind::Computed(_) => How::Computed,
            CellKind::Let(_) if cells[cell].frame == 0 => How::Computed,
            CellKind::Let(_) => How::Let,
            CellKind::Prop
                if facts.omitted.contains(&(id, cell))
                    && reads::changing_default(program, id, cell).is_some() =>
            {
                given += 1;
                How::Given(1 << (given - 1))
            }
            CellKind::Context(context) => How::Context(*context),
            CellKind::Service(service, n) => How::Service(*service, *n),
            CellKind::Environment(name) => around(name.as_str()),
            _ => How::Stored,
        };
        let field = cells[cell].field.clone();
        if matches!(cells[cell].how, How::Computed | How::Given(_) | How::Let) {
            let start = &frames[cells[cell].frame].name;
            cells[cell].get = names.unique(format!("{start}_{field}"));
        }
        if matches!(of.kind, CellKind::Prop) {
            cells[cell].set = names.unique(format!("{name}_set_{field}"));
        }
    }
    let new = names.unique(format!("{name}_new"));
    let mut plan = Plan {
        id,
        comp,
        name,
        new,
        frames,
        frame_of,
        cells,
        links,
        watches,
        loads,
        is_dressed: facts.dressed.contains(&id),
        seen: BTreeSet::new(),
        dirty: BTreeMap::new(),
        stale: BTreeMap::new(),
        from: BTreeMap::new(),
        tells: BTreeMap::new(),
        gives: BTreeMap::new(),
        gives_from: BTreeMap::new(),
        events: crate::types::layout::members(comp.events.iter().map(|e| e.name.as_str())),
        uses_size,
        problems,
    };
    number(cx, &mut plan);
    plan
}

/// Where a fact about the window is.
fn around(name: &str) -> How {
    match name {
        "window.width" => How::Around("window_width", 0),
        "window.height" => How::Around("window_height", 1),
        "dark" => How::Around("dark", 2),
        "reduced_motion" => How::Around("reduced_motion", 3),
        _ => How::Around("right_to_left", 4),
    }
}

/// Most bits that a component uses for what changes. The next one is [`NOTED`](super::inst::NOTED), and all 32 together mean that a frame is new.
const BITS: u32 = 30;

/// Gives numbers to what changes.
fn number(cx: &Cx, plan: &mut Plan) {
    let (program, id) = (cx.program, plan.id);
    let bit = |n: usize| 1u32 << n.min(BITS as usize - 1);
    // The cells of a service have the numbers of its interface, for those who follow it.
    let interface = plan.comp.implements.as_ref().map_or(&[][..], |i| &i.cells);
    let mut next = 0;
    if plan.comp.implements.is_some() {
        let any = bit(interface.len());
        for (cell, _) in plan.comp.cells.iter_enumerated() {
            let own = (interface.iter().position(|c| *c == cell)).map_or(0, bit);
            match plan.cells[cell].how {
                How::Stored => _ = plan.dirty.insert(Source::Cell(cell), own | any),
                How::Computed if own != 0 => {
                    plan.stale.insert(cell, own);
                    plan.tells.insert(cell, own);
                }
                _ => {}
            }
        }
        next = interface.len() + 1;
    }
    // Computed cells that are remembered. Few components have more of them than there are bits.
    let mut provided = Vec::new();
    super::codes::each_provided(&plan.frames[0].views, &mut |pos, code| {
        provided.push((pos, reads::of(program, id, &code.expr)));
    });
    for (pos, reads) in provided {
        plan.gives.insert(pos, bit(next));
        plan.gives_from.insert(pos, plan.sources(&reads));
        next += 1;
    }
    for (cell, _) in plan.comp.cells.iter_enumerated() {
        if !matches!(plan.cells[cell].how, How::Computed | How::Given(_))
            || plan.stale.contains_key(&cell)
        {
            continue;
        }
        if next >= BITS as usize && plan.cells[cell].how == How::Computed {
            plan.cells[cell].how = How::Fresh;
            continue;
        }
        plan.stale.insert(cell, bit(next));
        next += 1;
    }
    plan.from = (plan.stale.keys())
        .map(|cell| {
            let reads = reads::of_cell(program, id, *cell);
            let mut from = plan.sources(&reads);
            if !matches!(plan.cells[*cell].how, How::Given(_)) {
                from.remove(&Source::Cell(*cell));
            }
            (*cell, from)
        })
        .collect();
    for watch in &plan.comp.watches {
        plan.seen
            .extend(plan.sources(&reads::of(program, id, &watch.value.expr)));
    }
    for load in plan.loads.clone() {
        for cell in load.inputs {
            plan.seen
                .extend(plan.sources(&reads::of_cell(program, id, cell)));
        }
    }
    if plan.comp.implements.is_some() {
        return;
    }
    // What views look at. When there are too many, those that are looked at least often share a bit. Values that are provided have bits of their own,
    // which must not mean anything else.
    let mut counts: BTreeMap<Source, usize> = BTreeMap::new();
    super::codes::each_shown(cx, plan, &mut |reads| {
        for source in plan.sources(reads) {
            *counts.entry(source).or_default() += 1;
        }
    });
    let start = plan.gives.len();
    let room = BITS as usize - start.min(16);
    let mut order: Vec<(Source, usize)> = counts.into_iter().collect();
    if order.len() > room {
        order.sort_by_key(|(source, count)| (std::cmp::Reverse(*count), *source));
        let shared = order.split_off(room - 1);
        order.sort();
        order.extend(shared);
    }
    for (i, (source, _)) in order.into_iter().enumerate() {
        plan.dirty.insert(source, bit(start + i));
    }
}

struct Builder<'a, 'c, 'p> {
    cx: &'c Cx<'p>,
    styles: &'a mut Styles,
    names: &'a mut Names,
    fields: Names,
    id: CompId,
    comp: &'p Component,
    frames: Vec<Frame<'p>>,
    frame_of: IndexVec<BlockId, usize>,
    /// The next position in the frame.
    pos: u32,
    frame: usize,
    problems: Vec<Problem>,
}

impl<'p> Builder<'_, '_, 'p> {
    /// A field with this name, or one like it.
    fn field(&mut self, name: &str) -> String {
        self.fields.unique(names::member(name))
    }

    /// A field for something in the source: `text_77`.
    fn piece_name(&mut self, kind: &str, span: mosaic_base::Span) -> String {
        let line = self.cx.line(span).map_or(0, |(_, line)| line);
        self.field(&format!("{kind}_{line}"))
    }

    /// A new global name that starts with that of the component.
    fn global(&mut self, name: &str) -> String {
        let name = format!("{}_{name}", self.frames[0].name);
        self.names.unique(name)
    }

    /// Everything that the instance follows.
    fn links(&mut self) -> Vec<(LinkTo, String)> {
        let program = self.cx.program;
        let mut found = BTreeSet::new();
        for cell in &self.comp.cells {
            match &cell.kind {
                CellKind::Context(context) => _ = found.insert(LinkTo::Context(*context)),
                CellKind::Service(service, _) => _ = found.insert(LinkTo::Service(*service)),
                CellKind::Environment(_) | CellKind::SelfWidth | CellKind::SelfHeight => {
                    found.insert(LinkTo::Around);
                }
                _ => {}
            }
        }
        if self.uses_size() {
            found.insert(LinkTo::Around);
        }
        let uses = super::codes::uses_of(self.cx, self.id);
        found.extend(uses.services.into_iter().map(LinkTo::Service));
        if uses.theme {
            found.insert(LinkTo::Around);
        }
        found
            .into_iter()
            .map(|to| {
                let name = match to {
                    LinkTo::Around => "around".to_owned(),
                    LinkTo::Context(id) => program.contexts[id].name.as_str().to_owned(),
                    LinkTo::Service(id) => program.services[id].name.as_str().to_owned(),
                };
                let mut name = self.field(name.rsplit('.').next().unwrap_or(""));
                // Its link has the same name with something before it.
                while self.fields.unique(format!("link_{name}")) != format!("link_{name}") {
                    name = self.field(&name);
                }
                (to, name)
            })
            .collect()
    }

    fn uses_size(&self) -> bool {
        self.styles.uses_size(self.id)
    }

    /// Puts a box in the place of each root view that waits for the size.
    fn stand_ins(&mut self, views: &mut [Piece<'p>]) {
        for piece in views {
            match piece {
                Piece::Choice(choice) => {
                    if choice.waits {
                        choice.stand_in = Some(self.piece_name("waiting", choice.line));
                    }
                    for branch in &mut choice.branches {
                        self.stand_ins(&mut branch.views);
                    }
                }
                Piece::Provide(provide) => self.stand_ins(&mut provide.views),
                _ => {}
            }
        }
    }

    /// Takes a position, and a second one if the nodes there can change.
    fn position(&mut self, changes: bool) -> u32 {
        let pos = self.pos;
        self.pos += 1 + u32::from(changes);
        pos
    }

    /// The views of a block that belongs to a frame.
    fn block(&mut self, block: BlockId, frame: usize) -> Vec<Piece<'p>> {
        self.frame_of[block] = frame;
        let comp = self.comp;
        self.list(&comp.blocks[block].views)
    }

    fn list(&mut self, views: &'p [View]) -> Vec<Piece<'p>> {
        views.iter().map(|view| self.view(view)).collect()
    }

    fn view(&mut self, view: &'p View) -> Piece<'p> {
        let (cx, id) = (self.cx, self.id);
        match view {
            View::Node(node) => {
                let does_wait = (node.comp.as_ref()).is_some_and(|c| waits_any(cx, id, &c.props));
                if does_wait {
                    return self.after_size(node.span, |b| Piece::Node(b.node(node)));
                }
                Piece::Node(self.node(node))
            }
            View::Comp(usage) => {
                if waits_any(cx, id, &usage.props) {
                    return self.after_size(usage.span, |b| Piece::Comp(b.usage(usage, true)));
                }
                Piece::Comp(self.usage(usage, true))
            }
            View::If {
                cond,
                then,
                or_else,
                span,
            } => {
                let (name, pos) = (self.piece_name("if", *span), self.position(true));
                let blocks: Vec<BlockId> = [Some(*then), *or_else].into_iter().flatten().collect();
                self.choice(name, pos, On::If(cond), &blocks, waits(cx, id, cond), *span)
            }
            View::Match { value, arms, span } => {
                let (name, pos) = (self.piece_name("match", *span), self.position(true));
                let blocks: Vec<BlockId> = arms.iter().map(|a| a.body).collect();
                let waits = waits(cx, id, value)
                    || arms
                        .iter()
                        .filter_map(|a| a.guard.as_ref())
                        .any(|g| waits(cx, id, g));
                self.choice(name, pos, On::Match(value, arms), &blocks, waits, *span)
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                span,
            } => {
                let name = self.piece_name("for", *span);
                let pos = self.position(true);
                let frame = self.new_frame(FrameKind::Item, *body, *span);
                Piece::For(ForPiece {
                    name,
                    pos,
                    iter,
                    range: *range,
                    pattern,
                    key: key.as_ref(),
                    frame,
                    lazy: false,
                    waits: waits(cx, id, iter) || key.as_ref().is_some_and(|k| waits(cx, id, k)),
                    line: *span,
                })
            }
            View::Slot { value, span } => Piece::Slot(SlotPiece {
                name: self.piece_name("slot", *span),
                pos: self.position(true),
                value,
                waits: waits(cx, id, value),
            }),
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                let name = cx.program.contexts[*context].name.as_str();
                self.provide(
                    name,
                    Provides::Context(*context, value),
                    *body,
                    waits(cx, id, value),
                    value.expr.span,
                )
            }
            View::ProvideService {
                service,
                value,
                body,
            } => {
                let name = cx.program.services[*service].name.as_str();
                let span = cx.program.comps[value.comp].span;
                self.provide(
                    name,
                    Provides::Service(*service, value),
                    *body,
                    waits_any(cx, id, &value.props),
                    span,
                )
            }
        }
    }

    /// Something that is only made when the size is known, because it depends on it.
    fn after_size(
        &mut self,
        span: mosaic_base::Span,
        make: impl FnOnce(&mut Self) -> Piece<'p>,
    ) -> Piece<'p> {
        let (name, pos) = (self.piece_name("sized", span), self.position(true));
        let views = vec![make(self)];
        Piece::Choice(ChoicePiece {
            name,
            pos,
            on: On::Size,
            branches: vec![Branch { block: None, views }],
            waits: true,
            stand_in: None,
            line: span,
        })
    }

    fn provide(
        &mut self,
        name: &str,
        what: Provides<'p>,
        body: BlockId,
        waits: bool,
        span: mosaic_base::Span,
    ) -> Piece<'p> {
        if waits {
            return self.after_size(span, |b| b.provide(name, what, body, false, span));
        }
        let name = name.rsplit('.').next().unwrap_or("").to_owned();
        let name = self.field(&name);
        let pos = self.position(false);
        let views = self.block(body, self.frame);
        Piece::Provide(ProvidePiece {
            name,
            pos,
            end: self.pos,
            what,
            block: body,
            views,
        })
    }

    fn choice(
        &mut self,
        name: String,
        pos: u32,
        on: On<'p>,
        blocks: &[BlockId],
        waits: bool,
        line: mosaic_base::Span,
    ) -> Piece<'p> {
        let branches = blocks
            .iter()
            .map(|block| Branch {
                block: Some(*block),
                views: self.block(*block, self.frame),
            })
            .collect();
        Piece::Choice(ChoicePiece {
            name,
            pos,
            on,
            branches,
            waits,
            stand_in: None,
            line,
        })
    }

    /// The use of a component. `has_nodes` is false for gestures and what is behind a node.
    fn usage(&mut self, usage: &'p CompUse, has_nodes: bool) -> UsePiece<'p> {
        let of = &self.cx.program.comps[usage.comp];
        let kind = names::plain(of.name.as_str()).to_lowercase();
        let name = self.piece_name(&kind, usage.span);
        let is_one = yield_of(self.cx, usage.comp, &mut Vec::new()) == Yield::One;
        let pos = self.position(has_nodes && !is_one);
        let program = self.cx.program;
        let outer = match self.styles.outer(program, usage) {
            Ok(Some(made)) => {
                let base = self.piece_name(&format!("{kind}_outer"), usage.span);
                Some(self.layer(
                    &base,
                    made,
                    &usage.outer_handlers,
                    &usage.outer_gestures,
                    theme_of(&usage.outer),
                ))
            }
            Ok(None) => None,
            Err(e) => {
                self.problems.push(Problem {
                    span: e.span,
                    text: e.to_string(),
                });
                None
            }
        };
        UsePiece {
            name,
            pos,
            usage,
            outer,
            waits: waits_any(self.cx, self.id, &usage.props),
        }
    }

    fn layer(
        &mut self,
        name: &str,
        made: Layer<'p>,
        handlers: &'p [Handler],
        gestures: &'p [CompUse],
        theme: Option<&'p Code>,
    ) -> LayerPiece<'p> {
        let sees = |event: EventId| {
            handlers
                .iter()
                .any(|h| h.event == HandlerEvent::Scene(event))
        };
        let wait = (sees(EventId::Appear) || sees(EventId::Disappear))
            .then(|| self.field(&format!("{name}_seen")));
        LayerPiece {
            name: self.global(name),
            made,
            handlers,
            gestures: gestures.iter().map(|g| self.usage(g, false)).collect(),
            theme,
            wait,
        }
    }

    fn node(&mut self, node: &'p Node) -> NodePiece<'p> {
        let kind = names::plain(node.kind.name()).to_lowercase();
        let name = self.piece_name(&kind, node.span);
        let program = self.cx.program;
        let pos = if node.handlers.iter().any(|h| {
            matches!(
                h.event,
                HandlerEvent::Scene(EventId::Appear | EventId::Disappear)
            )
        }) {
            self.position(false)
        } else {
            0
        };
        let inner = node.comp.as_ref().map(|usage| self.usage(usage, false));
        let made = match self.styles.node(program, node) {
            Ok(made) => made,
            Err(e) => {
                self.problems.push(Problem {
                    span: e.span,
                    text: e.to_string(),
                });
                Layer {
                    style: mosaic_ir::style::StyleId::new(0),
                    slots: Vec::new(),
                    events: Default::default(),
                }
            }
        };
        let layer = self.layer(
            &name,
            made,
            &node.handlers,
            &node.gestures,
            theme_of(&node.attrs),
        );
        let mut children = self.list(&node.children);
        let is_lazy = node.kind == mosaic_abi::NodeKind::Column
            && node.attrs.iter().any(|a| a.prop == PropId::Lazy && is_true(&a.value.expr));
        if let ([Piece::For(piece)], true) = (children.as_mut_slice(), is_lazy) {
            let body = self.frames[piece.frame].views.as_slice();
            let is_list = matches!(
                self.cx.program.types.get(self.cx.layouts.base(piece.iter.expr.ty)),
                mosaic_ir::Ty::List(_)
            );
            piece.lazy = (piece.range.is_some() || is_list)
                && matches!(body, [Piece::Node(_) | Piece::Comp(_)])
                && self.frames[piece.frame].yields == Yield::One;
        }
        NodePiece {
            name,
            node,
            layer,
            inner,
            children,
            pos,
        }
    }

    /// A frame of its own for a block.
    fn new_frame(&mut self, kind: FrameKind, block: BlockId, span: mosaic_base::Span) -> usize {
        let line = self.cx.line(span).map_or(0, |(_, line)| line);
        let up = self.frame;
        let frame = self.frames.len();
        let name = self.global(&line.to_string());
        self.frames.push(Frame {
            kind,
            up,
            depth: self.frames[up].depth + 1,
            name,
            block: Some(block),
            views: Vec::new(),
            yields: yield_of_block(self.cx, self.id, block, &mut vec![self.id]),
        });
        let pos = std::mem::replace(&mut self.pos, 1);
        self.frame = frame;
        self.frames[frame].views = self.block(block, frame);
        self.frame = up;
        self.pos = pos;
        frame
    }

    /// Blocks that no view has are values that code gives away.
    fn shown_blocks(&mut self) {
        let comp = self.comp;
        loop {
            let mut found = false;
            for (block, of) in comp.blocks.iter_enumerated() {
                let up = of.parent.map_or(0, |p| self.frame_of[p]);
                if self.frame_of[block] != usize::MAX || up == usize::MAX {
                    continue;
                }
                found = true;
                self.frame = up;
                let span = first_span(comp, block).unwrap_or(comp.span);
                self.new_frame(FrameKind::Shown, block, span);
            }
            if !found {
                break;
            }
        }
        // Blocks that nothing can show any more.
        for frame in &mut self.frame_of.raw {
            if *frame == usize::MAX {
                *frame = 0;
            }
        }
    }
}

/// Where the first view of a block is.
fn first_span(comp: &Component, block: BlockId) -> Option<mosaic_base::Span> {
    Some(match comp.blocks[block].views.first()? {
        View::Node(node) => node.span,
        View::Comp(usage) => usage.span,
        View::If { span, .. }
        | View::Match { span, .. }
        | View::For { span, .. }
        | View::Slot { span, .. } => *span,
        View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
            return first_span(comp, *body);
        }
    })
}

fn theme_of(attrs: &[mosaic_ir::Attr]) -> Option<&Code> {
    attrs
        .iter()
        .find(|a| a.prop == PropId::Theme)
        .map(|a| &a.value)
}

/// Whether the component is one that has no views of its own.
pub(crate) fn has_views(comp: &Component) -> bool {
    matches!(comp.kind, CompKind::View)
}

/// The names of all themes and other things that the program refers to by a symbol.
pub(crate) fn plain_symbol(name: Symbol) -> String {
    names::plain(name.as_str())
}

fn is_true(e: &mosaic_ir::Expr) -> bool {
    match &e.kind {
        mosaic_ir::ExprKind::Const(mosaic_ir::Const::Bool(on)) => *on,
        mosaic_ir::ExprKind::Some(of) => is_true(of),
        _ => false,
    }
}

/// What the uses of components need of them.
#[derive(Default)]
pub(crate) struct Facts {
    /// Properties that somebody leaves out.
    pub omitted: HashSet<(CompId, CellId)>,
    /// Components whose use wants to know the root view as soon as it is there. See [`is_dressed`].
    pub dressed: HashSet<CompId>,
}

/// Whether what a use adds to the root view needs a function, because the root view can be another one later, or because something happens in it
/// that has a place in the order.
pub(crate) fn needs_dress(cx: &Cx, usage: &CompUse) -> bool {
    let is_one = yield_of(cx, usage.comp, &mut Vec::new()) == Yield::One;
    let has_outer = !usage.outer.is_empty()
        || !usage.outer_rules.is_empty()
        || !usage.outer_handlers.is_empty()
        || !usage.outer_gestures.is_empty();
    let hears_end = (usage.outer_handlers.iter())
        .any(|h| h.event == HandlerEvent::Scene(EventId::Disappear));
    has_outer && (!is_one || hears_end || !usage.outer_gestures.is_empty())
}

/// Looks at the uses of all components.
pub(crate) fn facts(cx: &Cx) -> Facts {
    use mosaic_ir::visit::{Visitor, read};
    struct Find<'c, 'p>(&'c Cx<'p>, Facts);
    impl Find<'_, '_> {
        fn look(&mut self, comp: CompId, props: impl Iterator<Item = CellId>) {
            let given: Vec<CellId> = props.collect();
            for prop in &self.0.program.comps[comp].props {
                if !given.contains(&prop.cell) {
                    self.1.omitted.insert((comp, prop.cell));
                }
            }
        }
    }
    impl Visitor for Find<'_, '_> {
        fn comp_use(&mut self, u: &CompUse) {
            self.look(u.comp, u.props.iter().map(|(cell, _)| *cell));
            if needs_dress(self.0, u) {
                self.1.dressed.insert(u.comp);
            }
            read::walk_comp_use(self, u);
        }
        fn provided(&mut self, p: &Provided) {
            self.look(p.comp, p.props.iter().map(|(cell, _)| *cell));
            read::walk_provided(self, p);
        }
        fn expr(&mut self, e: &mosaic_ir::Expr) {
            if let mosaic_ir::ExprKind::MakeService(comp, props) = &e.kind {
                self.look(*comp, props.iter().map(|(cell, _)| *cell));
            }
            read::walk_expr(self, e);
        }
    }
    let program = cx.program;
    let mut find = Find(cx, Facts::default());
    read::walk_program(&mut find, program);
    // Services of the whole program and the main components of windows are made without anyone who gives something.
    for service in &program.services {
        if let Some(comp) = service.default {
            find.look(comp, std::iter::empty());
        }
    }
    let mut facts = find.1;
    // The root view of a component can be another component. Whoever is told of the first one has to hear of the second one.
    loop {
        let before = facts.dressed.len();
        for (id, comp) in program.comps.iter_enumerated() {
            if comp.blocks.is_empty() {
                continue;
            }
            let changes = yield_of(cx, id, &mut Vec::new()) == Yield::Changing;
            let is_dressed = facts.dressed.contains(&id);
            for root in root_uses(comp) {
                let is_one = yield_of(cx, root, &mut Vec::new()) == Yield::One;
                if is_dressed || changes && !is_one {
                    facts.dressed.insert(root);
                }
            }
        }
        if facts.dressed.len() == before {
            return facts;
        }
    }
}

/// The components that can be the root view of a component.
fn root_uses(comp: &Component) -> Vec<CompId> {
    let mut found = Vec::new();
    let mut blocks = vec![BlockId::new(0)];
    while let Some(block) = blocks.pop() {
        for view in &comp.blocks[block].views {
            match view {
                View::Comp(usage) => found.push(usage.comp),
                View::If { then, or_else, .. } => {
                    blocks.push(*then);
                    blocks.extend(*or_else);
                }
                View::Match { arms, .. } => blocks.extend(arms.iter().map(|a| a.body)),
                View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                    blocks.push(*body);
                }
                _ => {}
            }
        }
    }
    found
}
