//! What is decided about a component before any of its text is written: its frames, the names and numbers of everything in them, and which
//! bits say that something changed.

use std::collections::{BTreeMap, BTreeSet};

use mosaic_abi::{EventId, Interaction};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::style::Layer;
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompUse, Component, ContextId, Handler, HandlerEvent,
    Node, PageFact, Pattern, Provided, ServiceId, View, ViewArm,
};

use super::reads::Reads;
use crate::code::Problem;
use crate::context::Cx;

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
    /// In a field that the views compute at the start of its block, whether they look at it or not. Functions read what is there.
    Kept,
    /// Only what the function gives: there are too many to remember them all, or it is a `let` that could stop the program although no view asks for it.
    Fresh,
    /// In what the window knows: the way to it, and its number.
    Around(&'static str, u32),
    /// The language and region that the person has chosen in the system.
    Locale,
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
        crate::names::frame(self.depth)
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
#[expect(clippy::large_enum_variant, reason = "most of them are nodes")]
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
    pub carry: Option<Carry<'p>>,
    /// The field that says whether it had its first layout, if someone wants to know.
    pub wait: Option<String>,
    /// The number of its [`Spot`], if it has a theme that code looks at.
    pub spot: Option<usize>,
}

/// `carry:`
#[derive(Clone, Copy, Debug)]
pub(crate) struct Carry<'p> {
    pub value: &'p Code,
    /// The number of its type, without its optional.
    pub what: i32,
    /// Only what is optional can be nothing.
    pub is_optional: bool,
}

/// A view with a theme of its own, in a program whose code looks at themes.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    /// The field for what it has around it. The one for its link has `link_` before it.
    pub field: String,
    pub frame: usize,
    /// The views in it have positions from here up to, but not including, `end`.
    pub pos: u32,
    pub end: u32,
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
    /// The targets of the program whose places can be between its items: see `carry`.
    pub places: Vec<(i32, i32, bool)>,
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
    /// A run that is outdated may still arrive, for a while.
    pub only_computes: bool,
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
    pub spots: Vec<Spot>,
    /// The spot that each block is in.
    pub spot_of: IndexVec<BlockId, Option<usize>>,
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
    /// Of the bits for computed cells of a service, those whose code can stop the program. Followers hear that such a cell may have another value, and
    /// ask for it if they need it: `if shop.stock > 0 { shop.price_of_each }`. It isn't computed for them. In `heard` is which they have heard of
    /// since it was computed last.
    pub may_stop: u32,
    /// Values that are provided by the instance itself, by position: the bit that says that they have to be computed, which is also the one in
    /// `dirty` for one that has changed. Those that depend on a `let` which the views set aren't here: the views compute them too.
    pub gives: BTreeMap<u32, u32>,
    /// What each of these depends on.
    pub gives_from: BTreeMap<u32, BTreeSet<Source>>,
    /// Names of the events.
    pub events: Vec<String>,
    /// Instances need the size of their root.
    pub uses_size: bool,
    /// Whether they use its width, and its height, as `mos_node_watch_size` takes them.
    pub sides: (bool, bool),
    /// The cells for `self.hovered` and its like, and what each asks about the root view.
    pub states: Vec<(CellId, Interaction)>,
    pub problems: Vec<Problem>,
}

/// A value that an instance computes when it is needed, and keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Remembered {
    Cell(CellId),
    /// What a `provide` at this position gives.
    Given(u32),
}

impl<'p> Plan<'p> {
    /// `page(title: …)`. A program that runs has no use for the other facts about its page.
    pub fn title(&self) -> Option<&'p Code> {
        let mut page = self.comp.page.iter();
        page.find(|(fact, _)| *fact == PageFact::Title)
            .map(|(_, title)| title)
    }

    /// The sources in what some code reads.
    pub fn sources(&self, reads: &Reads) -> BTreeSet<Source> {
        let mut found: BTreeSet<Source> = (reads.cells.iter().map(CellId::new))
            .filter(|cell| {
                let how = &self.cells[*cell].how;
                !matches!(how, How::Computed | How::Let | How::Kept | How::Fresh)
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

    /// The cells and provided values that have this bit of `stale`, if they are several. There are only so many bits.
    fn sharing(&self, bit: u32) -> Vec<Remembered> {
        let cells = (self.stale.iter()).map(|(cell, b)| (Remembered::Cell(*cell), *b));
        let given = (self.gives.iter()).map(|(pos, b)| (Remembered::Given(*pos), *b));
        let found: Vec<_> = (cells.chain(given))
            .filter(|(_, b)| *b == bit)
            .map(|(of, _)| of)
            .collect();
        if found.len() > 1 { found } else { Vec::new() }
    }

    /// How many share a bit.
    pub fn shared(&self) -> usize {
        self.sharing(1 << (super::build::BITS - 1)).len()
    }

    /// The mark of one that shares its bit: whoever finds the bit set takes it away and marks all of them.
    pub fn mark_of(&self, of: Remembered, bit: u32) -> Option<String> {
        let at = self.sharing(bit).iter().position(|o| *o == of)?;
        Some(format!("self->is_old[{at}]"))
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

    /// The frame with the cells of a block. Components without views have only that of the instance.
    pub fn frame_with(&self, block: BlockId) -> usize {
        self.frame_of.raw.get(block.index()).copied().unwrap_or(0)
    }

    /// The pointer to what is around the code in a spot, or in none.
    pub fn around(&self, spot: Option<usize>) -> String {
        match spot.map(|spot| &self.spots[spot]) {
            Some(spot) => format!("{}->{}", self.frames[spot.frame].var(), spot.field),
            None => format!("self->{}", self.link(LinkTo::Around).unwrap_or("around")),
        }
    }

    /// The link to something that the instance follows.
    pub fn link(&self, to: LinkTo) -> Option<&str> {
        (self.links.iter())
            .find(|(of, _)| *of == to)
            .map(|(_, name)| name.as_str())
    }

    /// Whether it asks for the states of a root view that others make, so that it has to look for that one.
    pub fn seeks_root(&self) -> bool {
        !self.states.is_empty() && self.frames[0].yields == Yield::Many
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
pub(crate) fn waits(_: &Cx, _: CompId, code: &Code) -> bool {
    code.needs_size
}

pub(super) fn waits_any(cx: &Cx, comp: CompId, props: &[(CellId, Code)]) -> bool {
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
        View::If { then, or_else, .. } => both(
            &[Some(*then), *or_else]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
        ),
        View::Match { arms, .. } => both(&arms.iter().map(|a| a.body).collect::<Vec<_>>()),
        View::ProvideContext { value, body, .. } => match yield_of_block(cx, comp, *body, around) {
            Yield::One if waits(cx, comp, value) => Yield::Changing,
            found => found,
        },
        View::ProvideService { value, body, .. } => match yield_of_block(cx, comp, *body, around) {
            Yield::One if waits_any(cx, comp, &value.props) => Yield::Changing,
            found => found,
        },
        _ => Yield::Many,
    }
}
