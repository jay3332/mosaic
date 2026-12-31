//! Nodes and the slab they live in.

use std::num::NonZeroU32;
use std::ops::{Index, IndexMut};
use std::rc::Rc;

use mosaic_abi::{Align, EventId, Interaction, NodeKind};
use mosaic_layout::{LayoutStyle, NodeCache, Rect};

use crate::canvas::Drawing;
use crate::edit::InputNode;
use crate::layer::LayerNode;
use crate::lazy::LazyNode;
use crate::look::{Inherited, Look, origin_of};
use crate::motion::Moving;
use crate::picture::{IconNode, ImageNode};
use crate::scroll::ScrollNode;
use crate::sort::sort_by;
use crate::space::{SpaceNode, ThingNode};
use crate::text::{SpanNode, TextNode};
use crate::{Point, Size, Takes, Value};

/// Names a node. Never names another one later: after the node is gone, everything done with its id is ignored.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NodeId {
    index: u32,
    generation: NonZeroU32,
}

impl NodeId {
    /// One number, for accessibility trees and C. Never 0.
    pub fn to_u64(self) -> u64 {
        u64::from(self.generation.get()) << 32 | u64::from(self.index)
    }

    /// Where the node is while it exists.
    pub(crate) fn index(self) -> u32 {
        self.index
    }

    /// The id that [`to_u64`](Self::to_u64) was called on.
    pub fn from_u64(bits: u64) -> Option<Self> {
        Some(Self {
            index: bits as u32,
            generation: NonZeroU32::new((bits >> 32) as u32)?,
        })
    }
}

/// In place of the parent of a node that has none.
pub(crate) const NIL: u32 = u32::MAX;

/// Facts about a node.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Flags(pub u32);

impl Flags {
    /// Reachable from the root of the window.
    pub const ATTACHED: Self = Self(1);
    /// In the list of nodes whose style has to be computed.
    pub const STYLE_QUEUED: Self = Self(1 << 1);
    /// In the list of nodes to lay out again.
    pub const LAYOUT_QUEUED: Self = Self(1 << 2);
    /// Its layout style changed, not only its content.
    pub const LAYOUT_STYLE: Self = Self(1 << 3);
    /// In the list of nodes to look at before painting.
    pub const PAINT_QUEUED: Self = Self(1 << 4);
    /// What it paints itself changed. What is inside it didn't, or is marked too.
    pub const REPAINT: Self = Self(1 << 5);
    /// It moved, or everything inside it looks different: its opacity or clip changed, for example.
    pub const MOVED: Self = Self(1 << 6);
    /// Nothing was painted for it at this place yet.
    pub const FRESH: Self = Self(1 << 7);
    /// How it was when last painted is in `Scene::old`.
    pub const OLD: Self = Self(1 << 8);
    /// A text whose paragraph has to be made again.
    pub const STALE_TEXT: Self = Self(1 << 9);
    /// The program wants to know its width, so `SelfWidth` conditions inside it go by that.
    pub const WATCHED: Self = Self(1 << 10);
    /// Somebody hasn't heard of its size yet.
    pub const RESIZED: Self = Self(1 << 11);
    /// Sticks to an edge of a scroll.
    pub const STICKY: Self = Self(1 << 12);
    /// `disabled` is set on the node itself.
    pub const OWN_DISABLED: Self = Self(1 << 13);
    /// Looks at what is behind it, for a blur or an effect, and is in `Scene::backdrops`.
    pub const BACKDROP: Self = Self(1 << 14);
    /// `animate` is set, so changes of its values go through `motion`.
    pub const ANIMATED: Self = Self(1 << 15);
    /// Removed by the program, and still shown while its `exit` transition runs.
    pub const LEAVING: Self = Self(1 << 16);
    /// A scroll whose size or content may have changed.
    pub const SCROLL_CHECK: Self = Self(1 << 17);
    /// A canvas that has to be drawn again.
    pub const REDRAW: Self = Self(1 << 18);
    /// A child has a `z` that isn't 0.
    pub const HAS_Z: Self = Self(1 << 19);
    /// The slot is in use.
    pub const ALIVE: Self = Self(1 << 20);
    /// How far it paints beyond its box has to be found out again.
    pub const RECOUNT: Self = Self(1 << 21);
    /// A scroll that shows another part of what is inside than when it was last painted.
    pub const SCROLLED: Self = Self(1 << 22);
    /// A child has `LEAVING`.
    pub const HAS_LEAVING: Self = Self(1 << 23);
    /// `Children::for_layout` has to be made again.
    pub const LIST_CHANGED: Self = Self(1 << 24);
    /// In `Scene::layers` and the other lists of special nodes.
    pub const LISTED: Self = Self(1 << 25);
    /// The program wants to know whether the pointer, a press or the focus is on it.
    pub const ASKED: Self = Self(1 << 26);
    /// Not new anymore, so its `autofocus` does nothing.
    pub const MET: Self = Self(1 << 27);
    /// Something about it moves, or did a moment ago: in the list of `motion`.
    pub const MOVING: Self = Self(1 << 28);
    /// Its styles have `enter`, `exit` or `shared`.
    pub const GOES: Self = Self(1 << 29);
    /// Its children changed places, and `motion` will look at them.
    pub const REORDERED: Self = Self(1 << 30);
    /// Made because its place was scrolled to, so it was there all the time for whoever looks.
    pub const SILENT: Self = Self(1 << 31);

    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Which computed values have to be computed again. One bit per [`crate::sheet::Group`], and one for conditions.
pub(crate) mod dirty {
    pub const LAYOUT: u8 = 1;
    pub const LOOK: u8 = 1 << 1;
    pub const INHERITED: u8 = 1 << 2;
    pub const CONTENT: u8 = 1 << 3;
    pub const MEANING: u8 = 1 << 4;
    /// The conditions of rules.
    pub const RULES: u8 = 1 << 5;
    pub const ALL: u8 = (1 << 6) - 1;
}

/// The bit in [`Node::state`] of a node that is lifted out of the tree. No [`Interaction`] has it.
pub(crate) const LIFTED: u16 = 1 << 15;

/// The bit of an [`Interaction`] in [`Node::state`].
pub(crate) const fn bit(what: Interaction) -> u16 {
    1 << what as u8
}

/// What only some kinds of nodes have.
#[derive(Default)]
pub(crate) enum Content {
    #[default]
    None,
    Text(Box<TextNode>),
    Span(Box<SpanNode>),
    Input(Box<InputNode>),
    Image(ImageNode),
    Icon(Box<IconNode>),
    Scroll(Box<ScrollNode>),
    Layer(Box<LayerNode>),
    Canvas(Box<Drawing>),
    Lazy(Box<LazyNode>),
    #[cfg_attr(not(feature = "space"), allow(dead_code))]
    Space(Box<SpaceNode>),
    #[cfg_attr(not(feature = "space"), allow(dead_code))]
    Thing(Box<ThingNode>),
}

/// What few nodes have.
#[derive(Default)]
pub(crate) struct Own {
    /// Values set by the program, those of the first style layer first.
    pub slots: Box<[Value]>,
    /// What the style says, when [`Node::layout`] is something else.
    pub base: Option<Rc<LayoutStyle>>,
    /// How far it is moved to stay at an edge of its scroll.
    pub stuck: Point,
    /// Those that the program wants to know its size for, in the order in which it said so.
    pub watchers: Vec<Watcher>,
    /// The one for `resize` handlers, once there was one.
    pub listener: Option<Watcher>,
    /// Width that conditions inside it go by.
    pub width: f32,
    /// How a transition changes its look now.
    pub extra: Option<Box<Extra>>,
    /// What moves about it.
    pub motion: Option<Box<Moving>>,
    /// A theme that is used here and inside.
    pub theme: Option<u16>,
    /// Themes that calls of components give their root, which is this node: the number of the call and the theme, the outermost first.
    pub themes_around: Vec<(u32, u16)>,
    /// `inert` is set on the node itself.
    pub inert: bool,
    /// For an item of a lazy container that is far from the others that exist: where it stands, from where the first of
    /// those does.
    pub apart: Option<f32>,
    /// What it carries, what it takes, and where it is while it is carried.
    pub carry: Option<Box<Carries>>,
}

/// What a node has to do with carrying.
#[derive(Default)]
pub(crate) struct Carries {
    /// The number of the type that it carries, 0 for nothing.
    pub number: i32,
    /// What it takes.
    pub drops: Box<[Takes]>,
    /// It is lifted out of the tree.
    pub lift: Option<Lift>,
}

/// Where a node is that is lifted out of the tree: in front of everything, and cut by nothing.
#[derive(Clone, Debug)]
pub(crate) struct Lift {
    /// Its corner in the window, before its own offsets, in px.
    pub at: Point,
    /// How what it was in scaled it.
    pub scale: f32,
    /// The same for turns, in degrees.
    pub rotate: f32,
    /// How it looked before, for the picture that stays in its old place.
    pub look: Rc<Look>,
}

/// Someone who wants to know the size of a node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Watcher {
    /// The width matters.
    pub width: bool,
    /// The height matters.
    pub height: bool,
    /// The size that it heard of last.
    pub knows: Option<Size>,
    /// It heard of another size than its first in this frame.
    pub told: bool,
}

impl Watcher {
    pub const fn new(width: bool, height: bool) -> Self {
        Self {
            width,
            height,
            knows: None,
            told: false,
        }
    }

    /// Whether this is a new size for it.
    pub fn has_news(&self, size: Size) -> bool {
        self.knows.is_none_or(|knows| {
            self.width && knows.width != size.width || self.height && knows.height != size.height
        })
    }

    /// Tells it a size, unless that isn't new, or it heard of one in this frame already.
    pub fn hears(&mut self, size: Size) -> bool {
        let hears = self.has_news(size) && !self.told;
        if hears {
            self.told = self.knows.replace(size).is_some();
        }
        hears
    }
}

/// How a transition changes the look of a node and what is inside it, on top of its style. `motion` sets it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Extra {
    /// Times its opacity.
    pub opacity: f32,
    /// Moved to the right and down, in px.
    pub offset: Point,
    /// The same as parts of its own width and height, which are added.
    pub offset_part: Point,
    /// Times its size when painted.
    pub scale: f32,
    /// Turned, in degrees.
    pub rotate: f32,
    /// Part of its height, in a column, or of its width, in a row, that it takes up. 1 is all of it. What is inside is
    /// laid out as if it had all of it, and cut.
    pub room: f32,
    /// Times its width and height when painted, from its top left corner.
    pub stretch: (f32, f32),
}

impl Default for Extra {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            offset: Point::default(),
            offset_part: Point::default(),
            scale: 1.0,
            rotate: 0.0,
            room: 1.0,
            stretch: (1.0, 1.0),
        }
    }
}

/// The children of a node. One word without any.
#[derive(Default)]
pub(crate) struct Children(Option<Box<Kids>>);

struct Kids {
    list: Vec<u32>,
    /// How many at the start of the list were removed. Moving the rest each time would take long when thousands of
    /// views are removed one after the other.
    gone: usize,
    /// Those that take part in layout, when some don't because they are leaving.
    staying: Option<Vec<u32>>,
    /// The axis along which they come one after the other, if there are many.
    order: Order,
    /// The most any child paints before or after its own box along that axis.
    reach: f32,
}

impl Default for Kids {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            gone: 0,
            staying: None,
            order: Order::Unknown,
            reach: 0.0,
        }
    }
}

impl Kids {
    fn all(&self) -> &[u32] {
        self.list.get(self.gone..).unwrap_or_default()
    }
}

/// How the boxes of many children are sorted, so that painting can skip to the first visible one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Order {
    /// Not at all, or nobody looked.
    Unknown,
    /// From top to bottom.
    Down,
    /// From left to right.
    Right,
}

impl Children {
    /// All of them, in the order they are painted in, unless they have a `z`.
    pub fn as_slice(&self) -> &[u32] {
        self.0.as_ref().map_or(&[], |kids| kids.all())
    }

    /// Those that layout works with.
    pub fn for_layout(&self) -> &[u32] {
        self.0
            .as_ref()
            .map_or(&[], |kids| kids.staying.as_deref().unwrap_or(kids.all()))
    }

    pub fn insert(&mut self, at: usize, child: u32) {
        let kids = self.0.get_or_insert_default();
        kids.order = Order::Unknown;
        if at == 0 && kids.gone > 0 {
            kids.gone -= 1;
            kids.list[kids.gone] = child;
        } else {
            kids.list.insert(kids.gone + at, child);
        }
    }

    pub fn remove(&mut self, at: usize) {
        let Some(kids) = &mut self.0 else { return };
        kids.order = Order::Unknown;
        if at > 0 {
            kids.list.remove(kids.gone + at);
            return;
        }
        kids.gone += 1;
        if kids.gone * 2 >= kids.list.len() {
            kids.list.drain(..kids.gone);
            kids.gone = 0;
        }
    }

    /// Sets what layout works with, if that isn't all.
    pub fn set_staying(&mut self, staying: Option<Vec<u32>>) {
        if staying.is_some() {
            // One without children can have room for something that is carried.
            self.0.get_or_insert_default().staying = staying;
        } else if let Some(kids) = &mut self.0 {
            kids.staying = None;
        }
    }

    /// Whether layout works with other children than all of them.
    pub fn has_others_for_layout(&self) -> bool {
        self.0.as_ref().is_some_and(|kids| kids.staying.is_some())
    }

    /// The same, and gives what was set before.
    pub fn replace_staying(&mut self, staying: Option<Vec<u32>>) -> Option<Vec<u32>> {
        match staying {
            Some(list) => self.0.get_or_insert_default().staying.replace(list),
            None => self.0.as_mut()?.staying.take(),
        }
    }

    pub fn order(&self) -> (Order, f32) {
        self.0
            .as_ref()
            .map_or((Order::Unknown, 0.0), |kids| (kids.order, kids.reach))
    }

    pub fn set_order(&mut self, order: Order, reach: f32) {
        if let Some(kids) = &mut self.0 {
            kids.order = order;
            kids.reach = reach;
        }
    }
}

/// One node.
pub(crate) struct Node {
    pub generation: NonZeroU32,
    /// [`NIL`] without one.
    pub parent: u32,
    /// Its styles, in `Sheets`.
    pub stack: u32,
    pub flags: Flags,
    /// Events the program listens to, one bit per [`EventId`].
    pub events: u32,
    /// Which rules of its styles hold.
    pub rules: u32,
    pub kind: NodeKind,
    /// One bit per [`Interaction`].
    pub state: u16,
    /// See [`dirty`].
    pub dirty: u8,
    /// Whose tokens it uses, in `Scene::themes`.
    pub theme: u16,
    /// How far it and everything inside it paint beyond its box, in px: top, right, bottom, left. Never less than
    /// that, but maybe more.
    pub over: [u16; 4],
    pub children: Children,
    /// What layout works with. Shared by nodes with the same style as long as they use no slots for it.
    pub layout: Rc<LayoutStyle>,
    pub look: Rc<Look>,
    pub inherited: Rc<Inherited>,
    pub content: Content,
    pub own: Option<Box<Own>>,
    pub cache: NodeCache,
    /// Its box when it was last painted, [`NOWHERE`] if the `layout` it is in didn't place it.
    pub shown: Rect,
}

/// Where a view was that couldn't be seen.
const NOWHERE: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: -1.0,
    height: -1.0,
};

impl Node {
    pub fn has(&self, flags: Flags) -> bool {
        self.flags.0 & flags.0 == flags.0
    }

    /// Whether one of the flags is set.
    pub fn any(&self, flags: Flags) -> bool {
        self.flags.0 & flags.0 != 0
    }

    pub fn set(&mut self, flags: Flags) {
        self.flags.0 |= flags.0;
    }

    pub fn clear(&mut self, flags: Flags) {
        self.flags.0 &= !flags.0;
    }

    pub fn put(&mut self, flags: Flags, on: bool) {
        if on {
            self.set(flags);
        } else {
            self.clear(flags);
        }
    }

    pub fn listens(&self, event: EventId) -> bool {
        self.events & 1 << event as u32 != 0
    }

    pub fn is(&self, what: Interaction) -> bool {
        self.state & bit(what) != 0
    }

    /// Whether it is lifted out of the tree. The program still has it where it was.
    pub fn is_lifted(&self) -> bool {
        self.state & LIFTED != 0
    }

    pub fn lift(&self) -> Option<&Lift> {
        self.own.as_ref()?.carry.as_ref()?.lift.as_ref()
    }

    /// Lifts it out of the tree, or puts it back.
    pub fn set_lift(&mut self, lift: Option<Lift>) {
        self.state = match lift {
            Some(_) => self.state | LIFTED,
            None => self.state & !LIFTED,
        };
        if lift.is_some() || self.lift().is_some() {
            self.own().carry.get_or_insert_default().lift = lift;
        }
    }

    /// Whether it isn't painted with what it is in: a layer, or a view that is carried.
    pub fn is_apart(&self) -> bool {
        self.is_layer() || self.is_lifted()
    }

    /// The number of what it carries, 0 for nothing.
    pub fn carried(&self) -> i32 {
        let carries = self.own.as_ref().and_then(|own| own.carry.as_ref());
        carries.map_or(0, |carries| carries.number)
    }

    /// What it takes, if the program said so with [`Scene::set_drops`](crate::Scene::set_drops).
    pub fn takes(&self) -> &[Takes] {
        let carries = self.own.as_ref().and_then(|own| own.carry.as_ref());
        carries.map_or(&[], |carries| &carries.drops)
    }

    /// The themes that begin here, each on those before it.
    pub fn own_themes(&self) -> impl Iterator<Item = u16> {
        let around = self.own.iter().flat_map(|own| &own.themes_around);
        let own = self.own.iter().filter_map(|own| own.theme);
        around.map(|(_, theme)| *theme).chain(own)
    }

    pub fn has_theme(&self) -> bool {
        self.own_themes().next().is_some()
    }

    pub fn slots(&self) -> &[Value] {
        self.own.as_ref().map_or(&[], |own| &own.slots)
    }

    pub fn own(&mut self) -> &mut Own {
        self.own.get_or_insert_default()
    }

    pub fn stuck(&self) -> Point {
        self.own.as_ref().map_or(Point::default(), |own| own.stuck)
    }

    /// Whether it is an icon that is painted the other way round.
    pub fn is_mirrored(&self) -> bool {
        matches!(&self.content, Content::Icon(icon) if icon.mirrored)
    }

    /// Whether `inert` is set on the node itself.
    pub fn is_inert(&self) -> bool {
        self.own.as_ref().is_some_and(|own| own.inert)
    }

    pub fn extra(&self) -> Option<&Extra> {
        self.own.as_ref()?.extra.as_deref()
    }

    /// Whether it is moved by a part of its own size, so that everything in it moves when that changes.
    pub fn follows_size(&self) -> bool {
        let is_moved = |by: Point| by != Point::default();
        let extra = self.extra();
        is_moved(self.look.offset_part) || extra.is_some_and(|extra| is_moved(extra.offset_part))
    }

    /// What the style says about layout, without what the scene adds to it.
    pub fn base_layout(&self) -> &Rc<LayoutStyle> {
        self.own
            .as_ref()
            .and_then(|own| own.base.as_ref())
            .unwrap_or(&self.layout)
    }

    /// Which point of its picture lies on the same point of an `Image`, as parts of the width and height from the left and top.
    pub fn picture_at(&self) -> (f32, f32) {
        origin_of(self.layout.align.unwrap_or(Align::Center), self.is_rtl())
    }

    pub fn is_layer(&self) -> bool {
        self.kind == NodeKind::Layer
    }

    /// Whether a ring is painted around it because it has the keyboard focus.
    pub fn has_ring(&self) -> bool {
        self.is(Interaction::FocusVisible) && self.inherited.focus_ring & 0xff != 0
    }

    /// Cuts what is inside it at its edge.
    pub fn clips(&self) -> bool {
        self.layout.clip || self.kind == NodeKind::Scroll || self.folds()
    }

    /// Part of the room it needs that it takes up. Not 1 while it comes or goes, more only if a spring swings.
    pub fn room(&self) -> f32 {
        self.extra().map_or(1.0, |extra| extra.room)
    }

    /// See [`Own::apart`].
    pub fn apart(&self) -> Option<f32> {
        self.own.as_ref().and_then(|own| own.apart)
    }

    /// Whether what a program shows in it goes by one of its sides.
    pub fn is_watched(&self, side: impl Fn(&Watcher) -> bool) -> bool {
        self.own
            .as_ref()
            .is_some_and(|own| own.watchers.iter().any(side))
    }

    /// Whether it takes up less room than it needs.
    pub fn folds(&self) -> bool {
        self.room() < 1.0
    }

    /// Its box, its edges included. Relative to its parent's.
    pub fn rect(&self) -> Rect {
        self.cache.rect()
    }

    /// Whether the `layout` it is in placed it when it was last painted.
    pub fn was_placed(&self) -> bool {
        self.shown.width >= 0.0
    }

    /// Notes that it is painted where it is now.
    pub fn is_painted(&mut self) {
        self.shown = match self.cache.is_hidden() {
            true => NOWHERE,
            false => self.rect(),
        };
    }

    /// Whether start is at its right side, in it and for everything that it says about itself. Where it stands goes by
    /// what is around it.
    pub fn is_rtl(&self) -> bool {
        self.inherited.rtl
    }

    /// The box that its content is made for: that of layout, but with all the [`room`](Self::room) it needs.
    pub fn full_rect(&self) -> Rect {
        let mut rect = self.rect();
        if self.room() != 1.0 {
            let size = self.cache.full_size();
            // Lines start at the right then, and that is the side that stays.
            if self.is_rtl() {
                rect.x += rect.width - size.width;
            }
            (rect.width, rect.height) = (size.width, size.height);
        }
        rect
    }

    pub fn scroll(&self) -> Option<&ScrollNode> {
        match &self.content {
            Content::Scroll(scroll) => Some(scroll),
            _ => None,
        }
    }

    pub fn scroll_mut(&mut self) -> Option<&mut ScrollNode> {
        match &mut self.content {
            Content::Scroll(scroll) => Some(scroll),
            _ => None,
        }
    }

    pub fn layer(&self) -> Option<&LayerNode> {
        match &self.content {
            Content::Layer(layer) => Some(layer),
            _ => None,
        }
    }

    pub fn layer_mut(&mut self) -> Option<&mut LayerNode> {
        match &mut self.content {
            Content::Layer(layer) => Some(layer),
            _ => None,
        }
    }

    /// Whether it shows a drawing that sees what is behind it.
    pub fn is_effect(&self) -> bool {
        matches!(&self.content, Content::Canvas(drawing) if drawing.sees_behind())
    }

    pub fn lazy(&self) -> Option<&LazyNode> {
        match &self.content {
            Content::Lazy(lazy) => Some(lazy),
            _ => None,
        }
    }

    pub fn lazy_mut(&mut self) -> Option<&mut LazyNode> {
        match &mut self.content {
            Content::Lazy(lazy) => Some(lazy),
            _ => None,
        }
    }
}

/// What every new node shares.
#[derive(Default)]
pub(crate) struct Defaults {
    pub layout: Rc<LayoutStyle>,
    pub look: Rc<Look>,
    pub inherited: Rc<Inherited>,
}

/// All nodes, in slots that are used again.
#[derive(Default)]
pub(crate) struct Nodes {
    all: Vec<Node>,
    free: Vec<u32>,
    /// Slots of removed nodes that lists may still mention.
    freed: Vec<u32>,
    defaults: Defaults,
}

impl Nodes {
    pub fn add(&mut self, kind: NodeKind, stack: u32) -> u32 {
        let node = Node {
            generation: NonZeroU32::MIN,
            parent: NIL,
            stack,
            flags: Flags::ALIVE,
            events: 0,
            rules: 0,
            kind,
            state: 0,
            dirty: dirty::ALL,
            theme: 0,
            over: [0; 4],
            children: Children::default(),
            layout: self.defaults.layout.clone(),
            look: self.defaults.look.clone(),
            inherited: self.defaults.inherited.clone(),
            content: Content::None,
            own: None,
            cache: NodeCache::default(),
            shown: Rect::default(),
        };
        if let Some(ix) = self.free.pop() {
            let old = &mut self[ix];
            let generation = old.generation;
            *old = Node { generation, ..node };
            return ix;
        }
        self.all.push(node);
        self.all.len() as u32 - 1
    }

    /// Frees everything the node owns. Ids of the node stop working. The slot can be used again after
    /// [`recycle`](Self::recycle).
    pub fn free(&mut self, ix: u32) {
        let defaults = &self.defaults;
        let node = &mut self.all[ix as usize];
        node.flags = Flags::default();
        node.parent = NIL;
        node.children = Children::default();
        node.content = Content::None;
        node.own = None;
        node.layout = defaults.layout.clone();
        node.look = defaults.look.clone();
        node.inherited = defaults.inherited.clone();
        // After four billion uses the slot is left alone, so that an old id never names a new node.
        if let Some(next) = node.generation.checked_add(1) {
            node.generation = next;
            self.freed.push(ix);
        }
    }

    /// How many slots wait for [`recycle`](Self::recycle).
    pub fn waiting(&self) -> usize {
        self.freed.len()
    }

    /// Lets the slots of freed nodes be used again. No list of nodes may mention them anymore.
    pub fn recycle(&mut self) {
        self.free.append(&mut self.freed);
    }

    /// Where a node is, unless it is gone or leaving.
    pub fn find(&self, id: NodeId) -> Option<u32> {
        let node = self.all.get(id.index as usize)?;
        (node.generation == id.generation && node.has(Flags::ALIVE) && !node.has(Flags::LEAVING))
            .then_some(id.index)
    }

    /// The same for nodes that are leaving, too.
    pub fn find_any(&self, id: NodeId) -> Option<u32> {
        let node = self.all.get(id.index as usize)?;
        (node.generation == id.generation && node.has(Flags::ALIVE)).then_some(id.index)
    }

    pub fn id(&self, ix: u32) -> NodeId {
        NodeId {
            index: ix,
            generation: self[ix].generation,
        }
    }

    pub fn parent(&self, ix: u32) -> Option<u32> {
        let parent = self[ix].parent;
        (parent != NIL).then_some(parent)
    }

    /// Whether a node is another one or in it.
    pub fn is_in(&self, ix: u32, around: u32) -> bool {
        std::iter::successors(Some(ix), |&at| self.parent(at)).any(|at| at == around)
    }

    pub fn children(&self, ix: u32) -> &[u32] {
        self[ix].children.as_slice()
    }

    /// The children of a node that are painted inside of it: all but layers and what is carried.
    pub fn inside(&self, ix: u32) -> impl Iterator<Item = u32> + '_ {
        let children = self.children(ix).iter().copied();
        children.filter(|&child| !self[child].is_apart())
    }

    /// Whether a node is a box with nothing in it but its color, like the filled part of a progress bar. In a terminal
    /// it ends where it should, between cells too.
    pub fn is_bar(&self, ix: u32) -> bool {
        let node = &self[ix];
        node.kind == NodeKind::Box
            && !node.look.background.is_clear()
            && self.inside(ix).next().is_none()
    }

    /// The id of the node at an index, if there is one.
    #[cfg(feature = "accesskit")]
    pub fn id_at(&self, ix: u32) -> Option<NodeId> {
        let there = self.all.get(ix as usize)?.has(Flags::ALIVE);
        there.then(|| self.id(ix))
    }

    /// Every node in use, attached or not, in no particular order.
    pub fn alive(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.all.len() as u32).filter(|&ix| self[ix].has(Flags::ALIVE))
    }

    pub fn len(&self) -> usize {
        self.all.len() - self.free.len() - self.freed.len()
    }

    /// More than the index of any node.
    pub fn slots(&self) -> usize {
        self.all.len()
    }

    /// Puts nodes in the order in which they are painted.
    pub fn sort_by_z(&self, list: &mut [u32]) {
        sort_by(list, |&ix| self[ix].look.z);
    }

    /// Calls `f` for a node and everything inside it, parents before children, children in order.
    pub fn walk(&mut self, from: u32, work: &mut Vec<u32>, mut f: impl FnMut(&mut Self, u32)) {
        let floor = work.len();
        work.push(from);
        while work.len() > floor
            && let Some(ix) = work.pop()
        {
            f(self, ix);
            work.extend(self.children(ix).iter().rev());
        }
    }
}

// `Index` remembers for every use where it is, for the message when there is no such node: 50 bytes each, and more code.
// These don't.
impl Nodes {
    #[inline]
    fn at(&self, ix: u32) -> &Node {
        &self.all[ix as usize]
    }

    #[inline]
    fn at_mut(&mut self, ix: u32) -> &mut Node {
        &mut self.all[ix as usize]
    }
}

impl Index<u32> for Nodes {
    type Output = Node;
    #[inline]
    fn index(&self, ix: u32) -> &Node {
        self.at(ix)
    }
}

impl IndexMut<u32> for Nodes {
    #[inline]
    fn index_mut(&mut self, ix: u32) -> &mut Node {
        self.at_mut(ix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_nodes_are_small() {
        assert!(size_of::<Node>() <= 176, "{}", size_of::<Node>());
        assert_eq!(size_of::<Option<NodeId>>(), 8);
    }

    #[test]
    fn ids_never_name_another_node() {
        let mut nodes = Nodes::default();
        let first = nodes.add(NodeKind::Box, 0);
        let id = nodes.id(first);
        assert_eq!(nodes.find(id), Some(first));
        nodes.free(first);
        assert_eq!(nodes.find(id), None);
        nodes.recycle();
        let second = nodes.add(NodeKind::Row, 0);
        assert_eq!(second, first);
        assert_eq!(nodes.find(id), None);
        assert_ne!(nodes.id(second), id);
        assert_eq!(NodeId::from_u64(id.to_u64()), Some(id));
        assert_eq!(NodeId::from_u64(7), None);
        assert_eq!(nodes.len(), 1);
    }
}
