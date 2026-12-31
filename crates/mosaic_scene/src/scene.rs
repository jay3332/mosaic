//! The scene: what programs call.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::{Address, EventId, Interaction, NodeKind, PropId};
use mosaic_layout::{Layout, NodeCache, Rect};
use mosaic_paint::IRect;
use mosaic_text::FontDb;

use crate::cells::CellStyles;
use crate::damage::Damage;
use crate::edit::EditState;
use crate::geometry::{Geometry, Old, When};
use crate::glyphs::{Glyphs, QuickMap};
use crate::input::InputState;
use crate::look::whole;
use crate::motion::MotionState;
use crate::node::{Content, Flags, NIL, Nodes, Watcher, bit, dirty};
use crate::picture::{Pictures, Shows};
use crate::place::Grid;
use crate::sheet::{Sheets, StyleId};
use crate::space::{Spaces, Step};
use crate::theme::{Laid, Theme};
use crate::{
    Ask, EventData, ImageRef, NodeId, Picture, Point, Size, StyleDef, System, Value, access, fill,
};

/// The window a scene is in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Window {
    /// In px.
    pub size: Size,
    /// Device pixels per px.
    pub scale: f32,
    /// Parts covered by the system: top, right, bottom, left.
    pub insets: [f32; 4],
}

impl Window {
    /// All of it in device pixels.
    pub fn pixels(&self) -> IRect {
        let side = |v: f32| (v * self.scale + 0.5).floor().clamp(0.0, 1e6) as i32;
        IRect::new(0, 0, side(self.size.width), side(self.size.height))
    }
}

/// How many slots of nodes that are gone may wait for the next frame.
const MOST_WAITING: usize = if cfg!(test) { 6 } else { 4096 };

/// The nodes of one window, and everything that needs no program code.
///
/// The methods are in the modules of what they are about. What belongs to one frame is in the order in which
/// [`Scene::frame`] uses it.
pub struct Scene {
    pub(crate) nodes: Nodes,
    pub(crate) root: u32,
    pub(crate) window: Window,
    /// What positions on the screen are rounded to.
    pub(crate) grid: Grid,
    /// Only for terminals.
    pub(crate) cells: CellStyles,
    pub(crate) sheets: Sheets,
    /// The first is that of the window.
    pub(crate) themes: Vec<Theme>,
    pub(crate) laid: Laid,
    pub(crate) reduced_motion: bool,
    pub(crate) can_hover: bool,
    pub(crate) rtl: bool,
    pub(crate) system: System,
    /// Fills the window behind everything, as `0xRRGGBBAA`, if anything does.
    pub(crate) backdrop: Option<u32>,
    /// In a cell because text is measured while layout reads the tree, and shared with every [`Ruler`](crate::Ruler). Nothing borrows it while
    /// the program runs.
    pub(crate) fonts: Rc<RefCell<FontDb>>,
    pub(crate) pictures: Pictures,
    pub(crate) glyphs: Glyphs,
    pub(crate) layout: Layout<u32>,
    /// Time of the current or last frame, in ms.
    pub(crate) now: f64,
    /// A frame is being made, which has lists of nodes of its own.
    pub(crate) in_frame: bool,

    // Nodes in the tree with something special. They may contain nodes that are gone until `sweep` runs.
    /// In the order they are painted in: by `z`, and equal ones as they came.
    pub(crate) layers: Vec<u32>,
    /// By what `layers` are sorted: the `z` of each, and a number that is larger for those that came later.
    layer_order: QuickMap<u32, (i32, u64)>,
    /// How many of those numbers there are.
    layers_came: u64,
    /// The `z` of a layer is another one than `layers` are sorted by.
    layers_unsorted: bool,
    pub(crate) scrolls: Vec<u32>,
    pub(crate) lazies: Vec<u32>,
    pub(crate) stickies: Vec<u32>,
    pub(crate) backdrops: Vec<u32>,
    pub(crate) lists_stale: bool,

    // What has to be done. A flag of each node tells whether it is in a list already.
    pub(crate) restyle: Vec<u32>,
    pub(crate) stale_texts: Vec<u32>,
    pub(crate) relayout: Vec<u32>,
    pub(crate) repaint: Vec<u32>,
    pub(crate) redraw: Vec<u32>,
    pub(crate) resized: Vec<u32>,
    /// Nodes with someone who was told a size in this frame, which happens once in each.
    pub(crate) told: Vec<u32>,
    /// Layers have to be placed again even if nothing moved.
    pub(crate) layers_stale: bool,
    /// Something was scrolled, so views that stick and items of lazy containers may have to change.
    pub(crate) scroll_moved: bool,
    /// Lazy containers have to be looked at even if nothing moved.
    pub(crate) lazies_stale: bool,
    /// The window changed, so everything has to be laid out.
    pub(crate) window_changed: bool,
    pub(crate) old: QuickMap<u32, Old>,
    pub(crate) damage: Damage,
    /// How far any blur here has reached so far, in px.
    pub(crate) widest_blur: f32,
    /// Events for the program that wait for the next moment when it can run.
    pub(crate) raised: Vec<(NodeId, EventId, EventData)>,
    /// Nodes with [`Flags::ASKED`] for which something else holds than when the program heard of them last.
    pub(crate) changed: Vec<NodeId>,
    /// Such nodes whose states are only right again after the next look at what is under the pointer.
    pub(crate) unsure: Vec<NodeId>,
    pub(crate) asks: Vec<Ask>,

    pub(crate) input: InputState,
    pub(crate) edit: EditState,
    pub(crate) motion: MotionState,
    pub(crate) access: access::AccessState,
    /// Who keeps the things in space, if there are any.
    pub(crate) spaces: Option<Spaces>,

    // Memory that is used again.
    pub(crate) work: Vec<u32>,
    pub(crate) moved: Vec<u32>,
    pub(crate) values: Vec<(PropId, Value)>,
}

impl Scene {
    /// An empty window of no size. [`Scene::input`] with [`crate::Input::Resize`] gives it one.
    ///
    /// With [`FontDb::cells`] it is one of a terminal: all lengths are rounded to cells, and [`Scene::paint_cells`]
    /// takes the place of [`Scene::paint`].
    pub fn new(fonts: FontDb) -> Self {
        let mut nodes = Nodes::default();
        let root = nodes.add(NodeKind::Column, 0);
        let grid = crate::cells::grid(&fonts);
        let mut scene = Self {
            nodes,
            root,
            window: Window {
                size: Size::default(),
                scale: 1.0,
                insets: [0.0; 4],
            },
            grid,
            cells: CellStyles::default(),
            sheets: Sheets::default(),
            themes: vec![Theme::default()],
            laid: Laid::default(),
            reduced_motion: false,
            can_hover: true,
            rtl: false,
            system: System::default(),
            backdrop: Some(0xffff_ffff),
            fonts: Rc::new(RefCell::new(fonts)),
            pictures: Pictures::default(),
            glyphs: Glyphs::default(),
            layout: Layout::new(),
            now: 0.0,
            in_frame: false,
            layers: Vec::new(),
            layer_order: QuickMap::default(),
            layers_came: 0,
            layers_unsorted: false,
            scrolls: Vec::new(),
            lazies: Vec::new(),
            stickies: Vec::new(),
            backdrops: Vec::new(),
            lists_stale: false,
            restyle: Vec::new(),
            stale_texts: Vec::new(),
            relayout: Vec::new(),
            repaint: Vec::new(),
            redraw: Vec::new(),
            resized: Vec::new(),
            told: Vec::new(),
            layers_stale: false,
            scroll_moved: false,
            lazies_stale: false,
            window_changed: true,
            old: QuickMap::default(),
            damage: Damage::everything(),
            widest_blur: 0.0,
            raised: Vec::new(),
            changed: Vec::new(),
            unsure: Vec::new(),
            asks: Vec::new(),
            input: InputState::default(),
            edit: EditState::default(),
            motion: MotionState::default(),
            access: access::AccessState::default(),
            spaces: None,
            work: Vec::new(),
            moved: Vec::new(),
            values: Vec::new(),
        };
        // It is always as large as the window, also when its content isn't, so that views that fill or take a percentage
        // have something to go by.
        let constant = |prop, value| (prop, crate::StyleValue::Const(Value::F32(value)));
        let style = scene.define_style(StyleDef {
            base: vec![
                constant(PropId::Fill, 1.0),
                constant(PropId::MinHeight, 0.0),
            ],
            rules: Vec::new(),
        });
        scene.nodes[root].stack = scene.sheets.on_top(0, style);
        scene.attach(root);
        scene
    }

    /// The node that is always there: a column that fills the window. The views of the program go into it.
    ///
    /// The window's values of `color`, `font`, `text_align` and `focus_ring` are those of this node. The program sets
    /// them with [`add_layer`](Self::add_layer).
    pub fn root(&self) -> NodeId {
        self.nodes.id(self.root)
    }

    /// Makes a style known. Styles live as long as the scene.
    pub fn define_style(&mut self, def: StyleDef) -> StyleId {
        self.sheets.define(def)
    }

    /// Whether the person asked for less motion.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if std::mem::replace(&mut self.reduced_motion, reduced) != reduced {
            self.dirty_stacks(|_, asks| if asks.reduced_motion { dirty::RULES } else { 0 });
            crate::motion::reduced(self);
        }
    }

    /// Whether the main pointer can be over something without pressing it. It can unless somebody says that it can't. This is only for conditions: a
    /// mouse that is there hovers all the same.
    pub fn set_can_hover(&mut self, can: bool) {
        if std::mem::replace(&mut self.can_hover, can) != can {
            self.dirty_stacks(|_, asks| if asks.can_hover { dirty::RULES } else { 0 });
        }
    }

    /// Whether the language is written from right to left, so that start is on the right.
    pub fn set_rtl(&mut self, rtl: bool) {
        if std::mem::replace(&mut self.rtl, rtl) == rtl {
            return;
        }
        self.adjust_layout(self.root);
        self.window_changed = true;
        // Views take it over from the root, up to those with a direction of their own.
        self.dirty(self.root, dirty::INHERITED);
    }

    /// The kind of system the program runs on. Shortcuts and handles of selected text go by it.
    pub fn set_system(&mut self, system: System) {
        self.system = system;
    }

    /// How far nodes paint beyond their boxes has to be found out again.
    pub(crate) fn recount(&mut self) {
        let nodes: Vec<u32> = self.nodes.alive().collect();
        for ix in nodes {
            self.mark_paint(ix, Flags::RECOUNT);
            self.in_space(Step::Resized(ix));
        }
    }

    /// The color behind everything, as `0xRRGGBBAA`. White at first. If it isn't opaque, it is painted over white, or
    /// over black in a dark theme.
    pub fn set_backdrop(&mut self, color: u32) {
        if self.backdrop.replace(color) != Some(color) {
            self.damage.all();
        }
    }

    /// Paints nothing behind the views. Whoever calls [`paint`](Self::paint) has to clear the area before.
    pub fn remove_backdrop(&mut self) {
        if self.backdrop.take().is_some() {
            self.damage.all();
        }
    }

    /// The color behind everything, if there is one: see [`set_backdrop`](Self::set_backdrop).
    pub fn backdrop(&self) -> Option<u32> {
        self.backdrop
    }

    /// Makes a node that isn't in the tree yet.
    pub fn create(&mut self, kind: NodeKind, style: StyleId) -> NodeId {
        if self.nodes.waiting() > MOST_WAITING && !self.in_frame {
            self.sweep();
        }
        let stack = self.sheets.on_top(0, style);
        let ix = self.nodes.add(kind, stack);
        if kind == NodeKind::Canvas {
            self.nodes[ix].set(Flags::REDRAW);
        }
        self.in_space(Step::Made(ix));
        self.nodes.id(ix)
    }

    /// Adds a style on top of a node's others. The result is the number of the new layer, for [`set`](Self::set).
    /// The style from [`create`](Self::create) is number 0.
    pub fn add_layer(&mut self, node: NodeId, style: StyleId) -> u8 {
        let Some(ix) = self.nodes.find(node) else {
            return 0;
        };
        let stack = self.sheets.on_top(self.nodes[ix].stack, style);
        let layer = self.sheets.layers(stack) - 1;
        let node = &mut self.nodes[ix];
        node.stack = stack;
        // Bits of `rules` mean the rules of the old stack, which come first in the new one too.
        self.dirty(ix, dirty::ALL);
        layer.min(255) as u8
    }

    /// Takes off the uppermost of a node's styles, one without slots and rules. False if that is another one now.
    pub fn remove_layer(&mut self, node: NodeId, style: StyleId) -> bool {
        let Some(ix) = self.nodes.find(node) else {
            return false;
        };
        let Some(stack) = self.sheets.without(self.nodes[ix].stack, style) else {
            return false;
        };
        self.nodes[ix].stack = stack;
        self.dirty(ix, dirty::ALL);
        true
    }

    /// Sets the value of a slot of a style layer.
    pub fn set(&mut self, node: NodeId, layer: u8, slot: u8, value: Value) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        let node = &mut self.nodes[ix];
        let stack = self.sheets.stack(node.stack);
        let Some(at) = stack.slot(layer, slot) else {
            return;
        };
        let feeds = stack.feeds(at);
        let count = usize::from(stack.slots);
        let slots = &mut node.own().slots;
        if slots.len() < count {
            let mut more = std::mem::take(slots).into_vec();
            more.reserve_exact(count - more.len());
            more.resize(count, Value::Unset);
            *slots = more.into_boxed_slice();
        }
        let slot = &mut slots[usize::from(at)];
        if *slot != value {
            *slot = value;
            self.dirty(ix, feeds);
        }
    }

    /// Sends an event to the program from now on when it happens to this node.
    pub fn listen(&mut self, node: NodeId, event: EventId) {
        if let Some(ix) = self.nodes.find(node) {
            if event == EventId::Shortcut && !self.nodes[ix].listens(event) {
                self.note_commands(node);
            }
            self.nodes[ix].events |= 1 << event as u32;
            access::changed(self, ix);
        }
    }

    /// Calls [`crate::Host::resized`] when this node has a new size for an instance that uses its width, its height or both.
    /// A change of the other side alone is none. For the root node of a component, once for each instance that has it
    /// as its root: their numbers are 0, 1 and so on.
    ///
    /// What is in the node has no say in that side of it from then on, so that the size comes to rest: see [`mosaic_layout::Tree::uses_width`].
    ///
    /// `SelfWidth` conditions inside the node are about its width then, if one uses that.
    pub fn watch_size(&mut self, node: NodeId, width: bool, height: bool) {
        self.watch(node, Watcher::new(width, height));
    }

    /// [`watch_size`](Self::watch_size) for an instance that knows a size already, because its root was another node before. The size of
    /// this one is no first size for it then. If it was `told` of one in this frame, it hears of this one in the next.
    pub fn watch_size_after(
        &mut self,
        node: NodeId,
        width: bool,
        height: bool,
        knows: Size,
        told: bool,
    ) {
        let mut watcher = Watcher::new(width, height);
        (watcher.knows, watcher.told) = (Some(knows), told && self.in_frame);
        if let Some(ix) = self.nodes.find(node).filter(|_| watcher.told) {
            self.told.push(ix);
        }
        self.watch(node, watcher);
    }

    /// Whether one of the instances of [`watch_size`](Self::watch_size) heard of another size than its first in this frame.
    pub fn was_told(&self, node: NodeId, watcher: usize) -> bool {
        let own = self
            .nodes
            .find(node)
            .and_then(|ix| self.nodes[ix].own.as_ref());
        own.is_some_and(|own| {
            own.watchers
                .get(watcher)
                .is_some_and(|watcher| watcher.told)
        })
    }

    fn watch(&mut self, node: NodeId, watcher: Watcher) {
        if let Some(ix) = self.nodes.find(node) {
            let width = watcher.width;
            self.nodes[ix].own().watchers.push(watcher);
            self.mark_layout(ix, true);
            if width && !self.nodes[ix].has(Flags::WATCHED) {
                // What the conditions were about so far.
                self.nodes[ix].own().width = self.component_width(ix);
                self.nodes[ix].set(Flags::WATCHED);
            }
            self.component_resized(ix);
        }
    }

    /// Puts a node into another, before one of its children or at the end. A node that is somewhere already moves.
    ///
    /// Nothing happens if a node is gone, or if the child contains the parent.
    pub fn insert(&mut self, parent: NodeId, child: NodeId, before: Option<NodeId>) {
        let (Some(parent), Some(child)) = (self.nodes.find(parent), self.nodes.find(child)) else {
            return;
        };
        let before = before
            .and_then(|id| self.nodes.find(id))
            .filter(|&b| self.nodes[b].parent == parent);
        if before == Some(child) || child == self.root || self.contains(child, parent) {
            return;
        }
        let same = self.nodes[child].parent == parent;
        if same {
            let list = self.nodes.children(parent);
            let at = position(list, child);
            // Those that are leaving don't count.
            let after = at.and_then(|at| list.get(at + 1..)).unwrap_or(&[]);
            let next = after
                .iter()
                .find(|&&ix| !self.nodes[ix].has(Flags::LEAVING));
            let next = next.copied();
            if next == before {
                return;
            }
            if let Some(at) = at {
                self.nodes[parent].children.remove(at);
            }
            self.mark_paint(child, Flags::MOVED);
        } else if self.nodes[child].parent != NIL {
            // What was leaving inside of it doesn't come along.
            for ix in self.take_out(child) {
                self.remove_now(ix);
            }
        }
        let list = self.nodes.children(parent);
        // Most views are added at the end.
        let at = before.and_then(|b| position(list, b)).unwrap_or(list.len());
        self.nodes[parent].children.insert(at, child);
        self.nodes[child].parent = parent;
        if self.nodes[child].look.z != 0 {
            self.nodes[parent].set(Flags::HAS_Z);
        }
        self.children_changed(parent);
        if !same && self.nodes[parent].has(Flags::ATTACHED) {
            self.attach(child);
        }
    }

    /// Whether `outer` is `inner` or around it.
    pub(crate) fn contains(&self, outer: u32, inner: u32) -> bool {
        if self.nodes.children(outer).is_empty() {
            return outer == inner;
        }
        let mut at = inner;
        while at != outer {
            at = self.nodes[at].parent;
            if at == NIL {
                return false;
            }
        }
        true
    }

    /// Notes that a node got or lost children, or their order changed.
    pub(crate) fn children_changed(&mut self, ix: u32) {
        if self.in_space(Step::Arranged(ix)) {
            return;
        }
        access::changed(self, ix);
        self.note_reorder(ix, 0.0);
        let node = &mut self.nodes[ix];
        if node.has(Flags::HAS_LEAVING) || node.children.has_others_for_layout() {
            node.set(Flags::LIST_CHANGED);
        }
        match node.kind {
            NodeKind::Text => self.stale_text(ix),
            _ => self.mark_layout(ix, false),
        }
        let node = &self.nodes[ix];
        let see_through =
            node.look.opacity < 1.0 || node.extra().is_some_and(|extra| extra.opacity < 1.0);
        // Its opacity is painted in another way with children than without, which rounds differently. In a terminal, one
        // without children can end between cells.
        let repaint = (see_through || self.in_cells()) && self.nodes.inside(ix).nth(1).is_none();
        self.mark_paint(
            ix,
            if repaint {
                Flags::REPAINT
            } else {
                Flags::RECOUNT
            },
        );
    }

    /// Takes a node and everything in it out of the tree. Their ids stop working.
    ///
    /// If it has an `exit` transition, it stays on the screen until that is over, but doesn't react to anything.
    pub fn remove(&mut self, node: NodeId) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        if ix == self.root {
            return;
        }
        let is_let_go = crate::input::is_being_dropped(self, ix);
        if crate::motion::leave(self, ix, is_let_go) {
            access::changed(self, ix);
        } else {
            self.remove_now(ix);
        }
    }

    /// Takes a node and everything in it out of the tree and forgets it.
    pub(crate) fn remove_now(&mut self, ix: u32) {
        self.take_out(ix);
        let mut work = std::mem::take(&mut self.work);
        let floor = work.len();
        work.push(ix);
        while work.len() > floor
            && let Some(ix) = work.pop()
        {
            work.extend_from_slice(self.nodes.children(ix));
            self.in_space(Step::Gone(ix));
            self.nodes.free(ix);
            self.pictures.forget_node(ix);
        }
        self.work = work;
    }

    /// Takes a node out of its parent. The result is what is leaving inside of it, which nothing would remove anymore.
    fn take_out(&mut self, ix: u32) -> Vec<u32> {
        let leaving = match self.nodes[ix].has(Flags::ATTACHED) {
            true => self.detach(ix),
            false => Vec::new(),
        };
        let parent = std::mem::replace(&mut self.nodes[ix].parent, NIL);
        if parent != NIL {
            if let Some(at) = position(self.nodes.children(parent), ix) {
                self.nodes[parent].children.remove(at);
            }
            self.children_changed(parent);
        }
        leaving
    }

    /// Everything inside `ix` is now in the window.
    fn attach(&mut self, ix: u32) {
        let mut work = std::mem::take(&mut self.work);
        let mut special = Vec::new();
        self.nodes.walk(ix, &mut work, |nodes, ix| {
            let node = &mut nodes[ix];
            node.set(Flags::ATTACHED.and(Flags::FRESH));
            node.clear(Flags::STYLE_QUEUED.and(Flags::SILENT));
            // Nothing that layout knew about it helps in the new place.
            node.cache = NodeCache::default();
            node.shown = Rect::default();
            if node.is_boxless() {
                node.cache = NodeCache::hidden();
                node.is_painted();
            }
            if node.has(Flags::WATCHED) {
                // The conditions inside it are about that until it is laid out.
                node.own().width = 0.0;
            }
            node.dirty = dirty::ALL;
            node.set(Flags::STYLE_QUEUED);
            self.restyle.push(ix);
            if !node.has(Flags::PAINT_QUEUED) {
                node.set(Flags::PAINT_QUEUED);
                self.repaint.push(ix);
            }
            if node.has(Flags::STALE_TEXT) {
                self.stale_texts.push(ix);
            }
            if node.has(Flags::REDRAW) {
                self.redraw.push(ix);
            }
            if node.has(Flags::LIST_CHANGED) {
                node.set(Flags::LAYOUT_QUEUED);
                self.relayout.push(ix);
            }
            if matches!(node.kind, NodeKind::Layer | NodeKind::Scroll)
                || node.any(Flags::STICKY.and(Flags::BACKDROP))
                || node.lazy().is_some()
                || node.is_pin()
            {
                special.push(ix);
            }
        });
        self.work = work;
        // `list` also runs when styles are computed, but a node that was in the tree before may have the same ones.
        for ix in special {
            self.list(ix);
        }
    }

    /// Everything inside `ix` is about to leave the window. The result is what is leaving inside of it.
    fn detach(&mut self, ix: u32) -> Vec<u32> {
        self.damage_now(ix);
        let mut leaving = Vec::new();
        let mut work = std::mem::take(&mut self.work);
        let floor = work.len();
        work.push(ix);
        while work.len() > floor
            && let Some(ix) = work.pop()
        {
            work.extend_from_slice(self.nodes.children(ix));
            if self.nodes[ix].kind == NodeKind::Layer {
                self.damage_now(ix);
            }
            let node = &self.nodes[ix];
            if node.has(Flags::LEAVING)
                && node.parent != NIL
                && !self.nodes[node.parent].has(Flags::LEAVING)
            {
                leaving.push(ix);
            }
            let node = &mut self.nodes[ix];
            if node.has(Flags::OLD) {
                self.old.remove(&ix);
            }
            self.lists_stale |= node.has(Flags::LISTED);
            node.clear(
                Flags::ATTACHED
                    .and(Flags::STYLE_QUEUED)
                    .and(Flags::LAYOUT_QUEUED)
                    .and(Flags::PAINT_QUEUED)
                    .and(Flags::OLD)
                    .and(Flags::LISTED)
                    .and(Flags::RESIZED),
            );
            if let Some(scroll) = node.scroll_mut() {
                // Nothing would let it go back.
                scroll.pull = Point::default();
            }
            if node.state != 0 || node.kind == NodeKind::TextInput || self.edit.watches(ix) {
                crate::input::detached(self, ix);
                crate::edit::detached(self, ix);
            }
            if crate::motion::has_motion(self, ix) {
                crate::motion::detached(self, ix);
            }
        }
        self.work = work;
        leaving
    }

    /// Puts a node with something special into the lists for that. Nodes that have it no longer are taken out by
    /// [`sweep`](Self::sweep).
    pub(crate) fn list(&mut self, ix: u32) {
        let node = &mut self.nodes[ix];
        if !node.has(Flags::ATTACHED) {
            return;
        }
        let sticky = node.has(Flags::STICKY);
        let backdrop = node.has(Flags::BACKDROP);
        let lazy = matches!(node.content, Content::Lazy(_));
        let kind = node.kind;
        // It may have to leave a list.
        self.lists_stale |= node.has(Flags::LISTED);
        node.set(Flags::LISTED);
        let maybe_there = self.lists_stale;
        let add = |list: &mut Vec<u32>, yes: bool| {
            if yes && !(maybe_there && list.contains(&ix)) {
                list.push(ix);
            }
        };
        add(&mut self.scrolls, kind == NodeKind::Scroll);
        add(&mut self.lazies, lazy);
        add(&mut self.stickies, sticky);
        add(&mut self.backdrops, backdrop);
        if kind == NodeKind::Layer {
            self.list_layer(ix);
        }
        if self.nodes[ix].is_pin() {
            self.pin_came(ix);
        }
    }

    /// Puts a layer above all others with its `z`. One that was only moved to another place in the tree stays where it
    /// was among them, unless that is now below the layer it is in.
    fn list_layer(&mut self, ix: u32) {
        let before = self.layer_order.get(&ix).copied();
        let around = self.nodes.parent(ix).and_then(|p| self.layer_of(p));
        let around = around.and_then(|around| self.layer_order.get(&around));
        let (z, after) = around.copied().unwrap_or((i32::MIN, 0));
        let came = match before {
            Some((_, came)) if came > after => came,
            _ => {
                self.layers_came += 1;
                self.layers_came
            }
        };
        // The one around it may have another `z` by now, and keeps its place until all are sorted.
        let now = (self.z_of_layer(ix).max(z), came);
        if before == Some(now) {
            return;
        }
        let place = |scene: &Self, order: (i32, u64)| {
            let others = &scene.layer_order;
            scene.layers.partition_point(|ix| others[ix] < order)
        };
        if let Some(before) = before {
            self.layers.remove(place(self, before));
            self.layer_moved(ix);
        }
        self.layers.insert(place(self, now), ix);
        self.layer_order.insert(ix, now);
        self.layers_stale = true;
    }

    /// Notes that a layer has another `z`. They are sorted again before the next layout, once for all that changed.
    pub(crate) fn order_layers(&mut self) {
        self.layers_unsorted = true;
    }

    /// Sorts the layers of the window again if the `z` of any has changed.
    pub(crate) fn sort_layers(&mut self) {
        if !std::mem::take(&mut self.layers_unsorted) {
            return;
        }
        let mut order = Vec::with_capacity(self.layers.len());
        for &ix in &self.layers {
            let came = self.layer_order[&ix].1;
            order.push((self.z_of_layer(ix), came, ix));
        }
        order.sort_unstable();
        for &(z, came, ix) in &order {
            self.layer_order.insert(ix, (z, came));
        }
        let old = std::mem::take(&mut self.layers);
        self.layers.extend(order.iter().map(|&(_, _, ix)| ix));
        let moved = self.layers.iter().zip(&old).filter(|(now, old)| now != old);
        let moved: Vec<u32> = moved.map(|(now, _)| *now).collect();
        self.layers_stale |= !moved.is_empty();
        for ix in moved {
            self.layer_moved(ix);
        }
    }

    /// A layer looks different where it is on top of others now, or below them.
    fn layer_moved(&mut self, ix: u32) {
        if self.nodes[ix].has(Flags::ATTACHED) {
            self.remember(ix);
            self.mark_paint(ix, Flags::MOVED);
            access::changed(self, ix);
        }
    }

    /// The `z` that a layer has among all others. One inside of another is never behind that.
    pub(crate) fn z_of_layer(&self, ix: u32) -> i32 {
        let mut z = i32::MIN;
        let mut at = Some(ix);
        while let Some(layer) = at {
            let node = &self.nodes[layer];
            z = z.max(if node.dirty & (dirty::LOOK | dirty::RULES) == 0 {
                node.look.z
            } else {
                // It may have changed since styles were computed.
                whole(&self.value(layer, PropId::Z))
            });
            at = self.nodes.parent(layer).and_then(|p| self.layer_of(p));
        }
        z
    }

    /// Takes nodes that are gone or changed out of all lists, so that their slots can be used again.
    pub(crate) fn sweep(&mut self) {
        if !self.lists_stale && self.nodes.waiting() == 0 {
            return;
        }
        let nodes = &self.nodes;
        let there = |ix: u32| nodes[ix].has(Flags::ATTACHED);
        self.layers.retain(|&ix| there(ix));
        self.layer_order.retain(|&ix, _| there(ix));
        self.scrolls.retain(|&ix| there(ix));
        self.lazies
            .retain(|&ix| there(ix) && nodes[ix].lazy().is_some());
        self.stickies
            .retain(|&ix| there(ix) && nodes[ix].has(Flags::STICKY));
        self.backdrops
            .retain(|&ix| there(ix) && nodes[ix].has(Flags::BACKDROP));
        self.restyle
            .retain(|&ix| nodes[ix].has(Flags::STYLE_QUEUED));
        self.stale_texts
            .retain(|&ix| nodes[ix].has(Flags::STALE_TEXT));
        self.relayout
            .retain(|&ix| nodes[ix].has(Flags::LAYOUT_QUEUED));
        self.repaint
            .retain(|&ix| nodes[ix].has(Flags::PAINT_QUEUED));
        self.redraw.retain(|&ix| nodes[ix].has(Flags::REDRAW));
        self.resized.retain(|&ix| nodes[ix].has(Flags::RESIZED));
        self.motion.sweep(nodes);
        self.lists_stale = false;
        self.nodes.recycle();
    }

    /// Notes that a node has to be laid out again: because its style changed, or only its content.
    pub(crate) fn mark_layout(&mut self, ix: u32, style: bool) {
        let node = &mut self.nodes[ix];
        if style {
            node.set(Flags::LAYOUT_STYLE);
        }
        // New nodes are laid out anyway, and what isn't in the tree is new once it is.
        if node.has(Flags::ATTACHED) && !node.has(Flags::LAYOUT_QUEUED) {
            node.set(Flags::LAYOUT_QUEUED);
            self.relayout.push(ix);
        }
    }

    /// Notes that a node has to be looked at before painting, and why.
    pub(crate) fn mark_paint(&mut self, ix: u32, why: Flags) {
        let node = &mut self.nodes[ix];
        node.set(why);
        if why.0 & Flags::MOVED.and(Flags::SCROLLED).0 != 0 || node.kind == NodeKind::TextInput {
            // Text moves inside of its field, too.
            self.access.stale = true;
        }
        if node.has(Flags::ATTACHED) && !node.has(Flags::PAINT_QUEUED) {
            node.set(Flags::PAINT_QUEUED);
            self.repaint.push(ix);
        }
    }

    /// Keeps how a node looked when it was last painted. Call it before changing its look, whether it is cut, its
    /// transition, scroll position or place as a layer.
    pub(crate) fn remember(&mut self, ix: u32) {
        let scale = self.window.scale;
        let node = &mut self.nodes[ix];
        if node.any(Flags::OLD.and(Flags::FRESH))
            || !node.has(Flags::ATTACHED)
            || self.damage.is_all()
        {
            return;
        }
        node.set(Flags::OLD);
        let old = Old {
            look: node.look.clone(),
            clip: node.layout.clip,
            extra: node.extra().copied(),
            stuck: node.stuck(),
            scrolled: node.scroll().map_or((0, 0), |s| s.pixels(scale)),
            layer: match (node.layer(), node.lift()) {
                _ if node.is_pin() => (crate::space::pin_at(node), true),
                (Some(layer), _) => (layer.at, layer.open),
                (None, Some(lift)) => (lift.at, true),
                (None, None) => (Point::default(), true),
            },
            mirrored: node.is_mirrored(),
        };
        self.old.insert(ix, old);
    }

    /// Answers questions about positions.
    pub(crate) fn geometry(&self) -> Geometry<'_> {
        Geometry {
            nodes: &self.nodes,
            old: &self.old,
            spaces: self.spaces.as_ref(),
            scale: self.window.scale,
            grid: self.grid,
            still: NIL,
        }
    }

    /// Adds what a node covers on the screen now to what has to be painted.
    pub(crate) fn damage_now(&mut self, ix: u32) {
        if self.damage.is_all() || self.nodes[ix].has(Flags::FRESH) {
            return;
        }
        let window = self.window.pixels();
        let geometry = self.geometry();
        let area = geometry
            .locate(ix, When::Shown, window)
            .map_or(IRect::EMPTY, |found| {
                let node = &self.nodes[ix];
                if node.layer().is_some() && !geometry.look(ix, When::Shown).scrim.is_clear() {
                    return window;
                }
                found.in_window(crate::geometry::grown(
                    found.edges,
                    node.over,
                    self.window.scale,
                ))
            });
        self.damage.add(area);
    }

    /// Sets or clears something about a node that its rules can ask about.
    pub(crate) fn set_state(&mut self, ix: u32, what: Interaction, on: bool) {
        let node = &mut self.nodes[ix];
        if node.is(what) == on {
            return;
        }
        node.state ^= bit(what);
        self.tell_state(ix);
        let node = &self.nodes[ix];
        self.access.stale |= what == Interaction::Focused;
        let ring = what == Interaction::FocusVisible && node.inherited.focus_ring & 0xff != 0;
        let asks = self.sheets.stack(node.stack).asks.state;
        if asks & bit(what) != 0 {
            self.dirty(ix, dirty::RULES);
        }
        if ring {
            // A span has no box, so the text around it paints its ring.
            let is_span = self.nodes[ix].kind == NodeKind::Span;
            let text = self.nodes.parent(ix).filter(|_| is_span);
            self.mark_paint(text.unwrap_or(ix), Flags::REPAINT);
        }
    }

    /// Calls [`crate::Host::state_changed`] whenever the pointer, a press or the focus comes to this node or leaves it. If something `held`
    /// for a node that this one stands in for, also once after the next layout, when it is known what is under the pointer now.
    pub fn watch_state(&mut self, node: NodeId, held: bool) {
        if let Some(ix) = self.nodes.find(node) {
            self.nodes[ix].set(Flags::ASKED);
            if held {
                self.unsure.push(node);
            }
        }
    }

    /// Lets the program know at the next moment it can run, if it wants to know.
    pub(crate) fn tell_state(&mut self, ix: u32) {
        let id = self.nodes.id(ix);
        if self.nodes[ix].has(Flags::ASKED) && !self.changed.contains(&id) {
            self.changed.push(id);
        }
    }

    /// Raises an event if the program listens to it. It is delivered at the next moment the program can run.
    pub(crate) fn raise(&mut self, ix: u32, event: EventId, data: EventData) {
        if self.nodes[ix].listens(event) {
            self.raised.push((self.nodes.id(ix), event, data));
        }
    }

    /// Says that a picture that was [wanted](crate::Host::image_wanted) can't be shown. What was shown before it doesn't stay any longer.
    pub fn no_image(&mut self, image: ImageRef) {
        self.pictures.set_broken(image);
        self.image_came(image);
    }

    /// Shows what those show now that had another picture until this one is there, or never will be.
    fn image_came(&mut self, image: ImageRef) {
        for (ix, place) in self.pictures.came(image) {
            match place {
                Shows::Content if self.nodes[ix].is_thing() => {
                    self.in_space(Step::Cover(ix));
                    continue;
                }
                Shows::Content => self.mark_layout(ix, false),
                Shows::Background => {}
                Shows::Scrim => self.damage.all(),
            }
            self.mark_paint(ix, Flags::REPAINT);
        }
    }

    /// The picture that a host has given for this number.
    pub fn image(&self, image: ImageRef) -> Option<&Picture> {
        self.pictures.get(image)
    }

    /// Gives a picture to all views that show it, or takes it away. Says whether there is such a view.
    pub fn set_image(&mut self, image: ImageRef, picture: Option<Picture>) -> bool {
        let before = self.pictures.size(image);
        self.pictures.set(image, picture);
        self.image_came(image);
        let resized = before != self.pictures.size(image);
        let nodes: Vec<u32> = self.nodes.alive().collect();
        let mut is_shown = false;
        for ix in nodes {
            let node = &self.nodes[ix];
            if node.picture_on() == Some(image) {
                is_shown = true;
                self.in_space(Step::Cover(ix));
                continue;
            }
            let own = matches!(&node.content, Content::Image(i) if i.source == image);
            let drawn = matches!(&node.content, Content::Canvas(d) if d.shows(image));
            if own && resized {
                self.mark_layout(ix, false);
            }
            let look = &self.nodes[ix].look;
            if fill::shows(&look.scrim, image) {
                // That is more than what is behind the node.
                is_shown = true;
                self.damage.all();
            }
            if own || drawn || fill::shows(&look.background, image) {
                is_shown = true;
                self.mark_paint(ix, Flags::REPAINT);
            }
        }
        is_shown
    }

    /// Calls a function with every picture that a view shows, or was given for one of its states. Those that are written in styles and
    /// themes aren't among them. A host that has no other way to know asks this before it forgets a picture.
    pub fn each_image(&self, f: &mut dyn FnMut(ImageRef)) {
        for ix in self.nodes.alive() {
            let node = &self.nodes[ix];
            node.picture_on().into_iter().for_each(&mut *f);
            match &node.content {
                Content::Image(own) => f(own.source),
                Content::Canvas(drawn) => drawn.each_image(f),
                _ => {}
            }
            node.slots().iter().for_each(|value| value.each_image(f));
        }
    }

    /// Draws a `Canvas` node again before the next frame is painted, or places the children of a `Custom` node again.
    pub fn redraw(&mut self, node: NodeId) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        match self.nodes[ix].kind {
            NodeKind::Canvas => self.mark_redraw(ix),
            NodeKind::Custom => self.mark_layout(ix, false),
            _ => {}
        }
    }

    pub(crate) fn mark_redraw(&mut self, ix: u32) {
        let node = &mut self.nodes[ix];
        if !node.has(Flags::REDRAW) {
            node.set(Flags::REDRAW);
            if node.has(Flags::ATTACHED) {
                self.redraw.push(ix);
            }
        }
    }

    /// What the scene wants from the window it is in, since the last call.
    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// Where links in the program led since the last call: addresses such as `/notes/7`, for the router. What the system opens stays among
    /// the [asks](Self::take_asks).
    pub fn take_places(&mut self) -> Vec<crate::Str> {
        let is_place = |ask: &mut Ask| matches!(ask, Ask::Open(to) if matches!(Address::read(to), Some(Address::Inside(_))));
        let places = self.asks.extract_if(.., is_place);
        let places = places.filter_map(|ask| match ask {
            Ask::Open(to) => Some(to),
            _ => None,
        });
        places.collect()
    }

    // Questions.

    /// Whether a node still exists.
    pub fn is_alive(&self, node: NodeId) -> bool {
        self.nodes.find(node).is_some()
    }

    /// How many nodes exist, those that aren't in the tree included.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// What a node is.
    pub fn kind(&self, node: NodeId) -> Option<NodeKind> {
        Some(self.nodes[self.nodes.find(node)?].kind)
    }

    /// The node around a node.
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        let parent = self.nodes.parent(self.nodes.find(node)?)?;
        Some(self.nodes.id(parent))
    }

    /// The nodes in a node, in order.
    pub fn children(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let list = match self.nodes.find(node) {
            Some(ix) => self.nodes.children(ix),
            None => &[],
        };
        list.iter()
            .filter(|&&ix| !self.nodes[ix].has(Flags::LEAVING))
            .map(|&ix| self.nodes.id(ix))
    }

    /// The box of a node in the window, in px, as of the last frame. The smallest box around it if it is turned.
    /// Nothing if it isn't shown.
    pub fn rect(&self, node: NodeId) -> Option<(Point, Size)> {
        let ix = self.placed(node)?;
        let r = self.geometry().window_rect(ix, When::Now);
        Some((Point::new(r.x, r.y), Size::new(r.width, r.height)))
    }

    /// The same, and for a `Span` around its letters.
    pub fn rect_of_letters(&self, node: NodeId) -> Option<(Point, Size)> {
        let ix = self.nodes.find(node)?;
        if self.nodes[ix].kind != mosaic_abi::NodeKind::Span {
            return self.rect(node);
        }
        self.rect(self.parent(node)?)?;
        let around = self.geometry().window_of(self.nodes.parent(ix)?, When::Now);
        let r = around.bounds(&self.own_rect(ix)?);
        Some((
            Point::new(r.left, r.top),
            Size::new(r.right - r.left, r.bottom - r.top),
        ))
    }

    /// The same for each line of a `Span`. Between the lines there is nothing of it.
    pub(crate) fn rects_of_letters(&self, node: NodeId) -> Vec<mosaic_paint::Rect> {
        let around = match self.nodes.find(node) {
            Some(ix) if self.nodes[ix].kind == mosaic_abi::NodeKind::Span => {
                self.parent(node).map(|text| (ix, text))
            }
            _ => None,
        };
        let Some((ix, text)) = around else {
            let all = self.rect(node).into_iter();
            let all =
                all.map(|(at, size)| mosaic_paint::Rect::new(at.x, at.y, size.width, size.height));
            return all.collect();
        };
        let Some(text) = self.placed(text) else {
            return Vec::new();
        };
        let around = self.geometry().window_of(text, When::Now);
        let lines = self.own_lines(ix, text).into_iter();
        lines.map(|line| around.bounds(&line)).collect()
    }

    /// Where a node is in its own box, and a `Span` in that of its text. Nothing for one without letters.
    pub(crate) fn own_rect(&self, ix: u32) -> Option<mosaic_paint::Rect> {
        let node = &self.nodes[ix];
        if node.kind != mosaic_abi::NodeKind::Span {
            let size = node.rect().size();
            return Some(mosaic_paint::Rect::new(0.0, 0.0, size.width, size.height));
        }
        let lines = self.own_lines(ix, self.nodes.parent(ix)?).into_iter();
        lines.reduce(|all, line| mosaic_paint::Rect {
            left: all.left.min(line.left),
            top: all.top.min(line.top),
            right: all.right.max(line.right),
            bottom: all.bottom.max(line.bottom),
        })
    }

    /// Where each line of a `Span` is in the box of its text.
    fn own_lines(&self, span: u32, text: u32) -> Vec<mosaic_paint::Rect> {
        let geometry = self.geometry();
        let [top, _, _, left] = geometry.insets(&self.nodes[text]);
        let s = self.window.scale;
        let at = crate::place::Place::corner(self.grid).step(left * s, top * s);
        let lines = geometry.span_lines(span, at, &mut self.fonts.borrow_mut());
        let in_px = |line: IRect| mosaic_paint::Rect {
            left: line.left as f32 / s,
            top: line.top as f32 / s,
            right: line.right as f32 / s,
            bottom: line.bottom as f32 / s,
        };
        lines.into_iter().map(in_px).collect()
    }

    /// Whether a node has a box in the window, as of the last frame. This takes less time than to ask which one.
    pub fn is_placed(&self, node: NodeId) -> bool {
        self.placed(node).is_some()
    }

    fn placed(&self, node: NodeId) -> Option<u32> {
        let ix = self.nodes.find(node)?;
        let is_there = self.nodes[ix].has(Flags::ATTACHED);
        (is_there && self.geometry().is_there(ix, When::Now)).then_some(ix)
    }

    /// The value of a property by the styles of a node, or its default. Values that are moving are the ones they move
    /// to.
    pub fn prop(&self, node: NodeId, prop: PropId) -> Value {
        match self.nodes.find(node) {
            Some(ix) => self.value(ix, prop),
            None => Value::default_of(prop),
        }
    }

    /// Whether something about a node holds that rules can ask about.
    pub fn is(&self, node: NodeId, what: Interaction) -> bool {
        self.nodes
            .find(node)
            .is_some_and(|ix| self.nodes[ix].is(what))
    }

    /// Size of the window in px.
    pub fn window_size(&self) -> Size {
        self.window.size
    }

    /// Device pixels per px.
    pub fn scale(&self) -> f32 {
        self.window.scale
    }
}

/// Where a node is in a list of children. Looks at the end first, where most changes are.
fn position(list: &[u32], ix: u32) -> Option<usize> {
    if list.first() == Some(&ix) {
        return Some(0);
    }
    list.iter().rposition(|&other| other == ix)
}
