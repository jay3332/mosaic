//! From views in all their states to classes and rules.
//!
//! The classes of a view are those that it has when no condition holds. For each combination of conditions that depend on each other, the engine compares what
//! a browser would do with the classes and rules so far with what it should do, and writes a rule with the difference. So every state comes out
//! right whatever the rules of the layout style sheet are, and nothing is written twice.

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::iter;
use std::rc::Rc;

use mosaic_abi::{NodeKind, PropId};
use mosaic_ir::Expr;

use super::form::Form;
use super::layout::{Look, looks};
use super::look::{self, Setting};
use super::rules::{BORDER_COLORS, BORDER_STYLES, Classes, Decl, Place, layout};
use super::state::{Limit, State, Val};
use super::view::{Block, Change, ViewId};
use super::web::Web;
use super::when::{Marker, Set, When, can_meet, is_cut, may_be_cut, numbered, sets_to_see};

type C = Classes;

/// The contexts of a node. Those that always mean the same are one.
#[derive(Default)]
struct Contexts {
    all: Vec<Context>,
    /// Which of them it is, by what it means.
    always: HashMap<(Place, Place), usize>,
    turns: usize,
}

impl Contexts {
    /// Adds what a node is in, in all views of one that is around it.
    fn add(&mut self, all: &[Context]) {
        self.turns += 1;
        for context in all {
            let new = Context {
                turn: self.turns,
                ..context.clone()
            };
            if !new.changes.is_empty() {
                self.all.push(new);
                continue;
            }
            match self.always.entry((new.place, new.classes)) {
                Entry::Occupied(old) => self.all[*old.get()].parents.extend(new.parents),
                Entry::Vacant(free) => {
                    free.insert(self.all.len());
                    self.all.push(new);
                }
            }
        }
    }

    /// All of them, with those in one that differ only in which views their conditions are about. What a view needs in one of these it also needs in the
    /// others, so it is found out once.
    fn joined(self) -> Vec<Context> {
        if self.all.iter().filter(|c| !c.changes.is_empty()).count() < 2 {
            return self.all;
        }
        let mut out: Vec<Context> = Vec::new();
        let mut known = HashMap::new();
        for context in self.all {
            if context.changes.is_empty() {
                out.push(context);
                continue;
            }
            let (whens, places): (Vec<&When>, Vec<Place>) = context
                .changes
                .iter()
                .map(|(when, place)| (when, *place))
                .unzip();
            let key = (context.place, context.classes, numbered(&whens), places);
            match known.entry(key) {
                Entry::Occupied(first) => {
                    let first: &mut Context = &mut out[*first.get()];
                    first.like.push(context);
                }
                Entry::Vacant(free) => {
                    free.insert(out.len());
                    out.push(context);
                }
            }
        }
        out
    }
}

/// What a block says to children.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Says {
    Prop(PropId),
    Others(Change),
}

/// What a view is for those in it, whichever they are.
#[derive(PartialEq, Eq, Hash)]
struct Around {
    /// When no condition holds.
    usual: Place,
    /// Conditions that make a difference.
    whens: Vec<When>,
    /// What each of them says, if they have too many sets to look at all. The states are then only those in which no condition is hidden.
    says: Option<Vec<Vec<Says>>>,
    /// What it is when some of them hold. The last one that does decides.
    states: Vec<(Set, Place)>,
}

/// Views of a node that are the same for those in them.
struct Alike {
    around: Rc<Around>,
    /// What their classes say, which don't change.
    classes: Place,
    /// By number.
    views: Rc<[ViewId]>,
    /// When the first of these views is in each of the states, and the views in it that this is about. It is only found if that state is another one than
    /// those before.
    whens: Vec<OnceCell<(When, Vec<Marker>)>>,
}

/// Something that a view is in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Context {
    /// What it means for the view, when no condition holds.
    pub place: Place,
    /// What the classes around it say, which don't change.
    pub classes: Place,
    /// The views around it that are like this, in lists that others in the same views have too. None is the window.
    pub parents: Vec<Rc<[ViewId]>>,
    /// What it means under conditions. They are about the first of the views around it, and the same is true with each other one.
    pub changes: Vec<(When, Place)>,
    /// There is an element between the view and what it is in.
    pub is_boxed: bool,
    /// Contexts of an earlier turn come before those of a later one, and in one turn those in views with lower numbers.
    turn: usize,
    /// Later ones that differ only in which views the conditions are about.
    like: Vec<Self>,
}

impl Context {
    /// One that changes in no way, or as `changes` say.
    fn new(
        (place, classes): (Place, Place),
        parents: Vec<Rc<[ViewId]>>,
        changes: Vec<(When, Place)>,
    ) -> Self {
        Self {
            place,
            classes,
            parents,
            changes,
            is_boxed: false,
            turn: 0,
            like: Vec::new(),
        }
    }

    /// The views around it, each with the context that has the conditions about it.
    fn each(&self) -> impl Iterator<Item = (&Self, ViewId)> {
        let all = iter::once(self).chain(&self.like);
        all.flat_map(|context| {
            let views = context.parents.iter().flat_map(|views| views.iter());
            views.map(move |view| (context, *view))
        })
    }

    pub fn views(&self) -> impl Iterator<Item = ViewId> {
        self.each().map(|(_, view)| view)
    }

    /// Some contexts as they are in the style sheet, in order: those that always mean the same with all of their views, and each other view by itself.
    pub fn in_order<'c>(some: impl Iterator<Item = &'c Self>) -> Vec<(&'c Self, Vec<ViewId>)> {
        let mut all: Vec<(&Self, Vec<ViewId>)> = Vec::new();
        for context in some {
            if context.changes.is_empty() {
                all.push((context, context.views().collect()));
            } else {
                all.extend(context.each().map(|(context, view)| (context, vec![view])));
            }
        }
        all.sort_by_key(|(context, views)| (context.turn, views.first().copied()));
        all
    }
}

/// The element around a view that has one of its own.
pub(crate) const AROUND: Classes = C::COLUMN.with(C::Z);

/// Values for one element of a view under a condition.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rule {
    /// The numbers of the blocks that have to apply.
    blocks: Vec<usize>,
    /// Some of them. When these do, all do.
    from: Vec<usize>,
    when: When,
    /// The numbers of the contexts that it is for. `None` is all.
    pub contexts: Option<Vec<usize>>,
    pub element: usize,
    pub values: Vec<(String, String)>,
}

/// What a view adds to the one it is made of.
#[derive(Clone, Debug, Default)]
pub(crate) struct Written {
    rules: Vec<Rule>,
    /// How many rules those are that the view it is made of has.
    inherited: usize,
}

type Values = BTreeMap<String, String>;
type Layered = Rc<BTreeMap<String, (String, bool)>>;

/// Properties that have nothing to do with those of another number. 0 are those that a [`Change`] belongs to.
type Parts = BTreeMap<PropId, usize>;

/// Custom properties that the layout style sheet calculates with. They mean something only for the element itself.
const HELPERS: [&str; 16] = [
    "--fx", "--fy", "--fl", "--ax", "--ay", "--ratio", "--icon", "--least", "--span", "--col",
    "--in", "--line", "--nx", "--xx", "--ny", "--xy",
];

/// Everything that can be around a view.
type Shared = Rc<[Context]>;

pub(crate) struct Cascade<'w, 'a, 'p> {
    pub web: &'w Web<'a, 'p>,
    /// By node.
    pub settings: &'w HashMap<ViewId, Setting>,
    pub enter: Option<&'p Expr>,
    /// The rules of a view, with those of the one it is made of.
    pub written: HashMap<ViewId, Written>,
    /// The classes of each element of a view, with those of the one it is made of.
    pub classes: HashMap<ViewId, Vec<Classes>>,
    /// By node.
    pub contexts: HashMap<ViewId, Vec<Context>>,
    /// By node, for those that have too many sets of conditions to write each down.
    parts: HashMap<ViewId, Parts>,
    layered: RefCell<HashMap<(Classes, Place), Layered>>,
    /// What [`Self::around`] said.
    arounds: RefCell<HashMap<ViewId, Rc<Around>>>,
    /// What [`Self::alike`] said.
    alike: RefCell<HashMap<ViewId, Rc<[Alike]>>>,
    /// What [`Self::used`] said.
    used: RefCell<HashMap<ViewId, Rc<[ViewId]>>>,
    /// What [`Self::contexts_in`] said, for all nodes that can have another theme and for all others, where it is the same for each.
    shared: RefCell<HashMap<(ViewId, bool), Shared>>,
}

impl<'w, 'a, 'p> Cascade<'w, 'a, 'p> {
    pub fn new(
        web: &'w Web<'a, 'p>,
        settings: &'w HashMap<ViewId, Setting>,
        enter: Option<&'p Expr>,
    ) -> Self {
        Self {
            web,
            settings,
            enter,
            written: HashMap::new(),
            classes: HashMap::new(),
            contexts: HashMap::new(),
            parts: HashMap::new(),
            layered: RefCell::default(),
            arounds: RefCell::default(),
            alike: RefCell::default(),
            used: RefCell::default(),
            shared: RefCell::default(),
        }
    }

    /// Writes the rules of all views.
    pub fn write(&mut self) {
        let mut nodes: Vec<ViewId> = self.web.group.keys().copied().collect();
        nodes.sort_unstable();
        for node in &nodes {
            self.find_classes(*node, C::NONE);
        }
        for node in nodes {
            let contexts = self.find_contexts(node);
            self.contexts.insert(node, contexts);
            if let Some(parts) = self.find_parts(node) {
                self.parts.insert(node, parts);
            }
            let mut dropped = C::NONE;
            loop {
                let mut again = C::NONE;
                for &view in &self.web.group[&node] {
                    let (written, blocking) = self.write_view(view);
                    again = again.with(blocking);
                    self.written.insert(view, written);
                }
                // A rule of the layout style sheet that can't be beaten stands in the way: its class goes, and what it does is written out. No rule for
                // children asks for such a class.
                let next = dropped.with(again);
                if next == dropped {
                    break;
                }
                dropped = next;
                self.find_classes(node, dropped);
                self.forget_shared(node);
            }
        }
    }

    /// The classes that a node and all that calls make of it have, whatever happens. A call adds some to the outermost element only.
    fn find_classes(&mut self, node: ViewId, dropped: Classes) {
        for &view in &self.web.group[&node] {
            let blocks = self.web.blocks_of(view);
            let usual: Vec<&Block> = blocks.iter().filter(|block| block.is_always()).collect();
            let mut looks = self.looks(view, Place::default(), &usual, &[]);
            if self.web.padded.contains(&node) {
                // `::before` is there only with this class, and does nothing without the value.
                looks[0].classes = looks[0].classes.with(C::BY);
            }
            let own = looks.iter().map(|look| look.classes.without(dropped));
            let classes = match self.web.views[view].base {
                None => own.collect(),
                Some(base) => {
                    let mut classes = self.classes[&base].clone();
                    classes[0] = own.take(1).fold(classes[0], Classes::with);
                    classes
                }
            };
            self.classes.insert(view, classes);
        }
    }

    /// The classes of a node are others now, and so is what they say to those in it.
    fn forget_shared(&self, node: ViewId) {
        let inner = self.web.children_of(node).first();
        let inner = inner.filter(|child| self.web.merged.get(&child.view) == Some(&node));
        let inner = inner.map(|child| self.web.node(child.view));
        let (mut alike, mut shared) = (self.alike.borrow_mut(), self.shared.borrow_mut());
        for node in [Some(node), inner].into_iter().flatten() {
            alike.remove(&node);
            shared.remove(&(node, false));
            shared.remove(&(node, true));
        }
    }

    /// What the classes of a view say to its children.
    pub fn place_by_classes(&self, view: ViewId) -> Place {
        let classes = &self.classes[&view];
        let content = self.web.form(view).content();
        let outer = match (content.checked_sub(1), self.web.merged.get(&view)) {
            (Some(around), _) => classes[around],
            (None, Some(scroll)) => self.classes[scroll].last().copied().unwrap_or_default(),
            (None, None) => C::NONE,
        };
        Place {
            parent: classes[content],
            outer,
        }
    }

    /// The parts of the properties of a node, if there are too many sets of conditions for a view of it.
    fn find_parts(&self, node: ViewId) -> Option<Parts> {
        let group = &self.web.group[&node];
        let all: Vec<_> = group
            .iter()
            .map(|view| (view, self.blocks(*view).0))
            .collect();
        let is_many = |(view, blocks): &(&ViewId, Vec<Block>)| {
            if !may_be_cut(blocks.iter().filter(|block| !block.is_always()).count()) {
                return false;
            }
            let joint = joint(&self.joint_props(**view, blocks), blocks);
            is_cut(&self.sets_of(blocks, &joint))
        };
        if !all.iter().any(is_many) {
            return None;
        }
        // The edges have no group, but a rule for each would say the same four times.
        let edges = vec![
            PropId::PadTop,
            PropId::PadEnd,
            PropId::PadBottom,
            PropId::PadStart,
        ];
        let mut parts: Vec<BTreeSet<PropId>> = vec![BTreeSet::new()];
        for (view, blocks) in &all {
            let conditional = blocks.iter().filter(|block| !block.is_always());
            let used: BTreeSet<PropId> = conditional
                .flat_map(|block| block.values.iter().map(|(prop, _)| *prop))
                .collect();
            let groups = self.joint_props(**view, blocks);
            for (i, group) in groups.into_iter().chain([edges.clone()]).enumerate() {
                let mut group: BTreeSet<PropId> = group
                    .into_iter()
                    .filter(|prop| used.contains(prop))
                    .collect();
                // The first group goes to the first part, also when there is nothing of it here.
                let near = |(number, part): &(usize, &BTreeSet<PropId>)| {
                    i == 0 && *number == 0 || !part.is_disjoint(&group)
                };
                let near: Vec<usize> = parts.iter().enumerate().filter(near).map(|p| p.0).collect();
                for number in near.iter().rev() {
                    group.append(&mut parts[*number]);
                }
                match near.first() {
                    Some(first) => parts[*first] = group,
                    None => parts.push(group),
                }
            }
            for prop in used {
                if !parts.iter().any(|part| part.contains(&prop)) {
                    parts.push([prop].into());
                }
            }
        }
        let numbers = parts.iter().enumerate();
        Some(
            numbers
                .flat_map(|(i, part)| part.iter().map(move |prop| (*prop, i)))
                .collect(),
        )
    }

    /// All blocks of a view. Those that change the place come after those about the content, with the context they are for. A block with a condition that
    /// changes several [`Parts`] becomes one for each.
    fn blocks(&self, view: ViewId) -> (Vec<Block>, HashMap<usize, usize>, Vec<Place>) {
        let mut blocks = self.web.content_blocks(view);
        let (mut of_context, mut places) = (HashMap::new(), Vec::new());
        for (i, context) in self.contexts[&self.web.node(view)].iter().enumerate() {
            for (when, place) in &context.changes {
                of_context.insert(blocks.len(), i);
                blocks.push(Block::change(when.clone(), Change::Place(places.len())));
                places.push(*place);
            }
        }
        for id in self.web.chain(view) {
            blocks.extend(self.web.blocks[id.0 as usize].iter().cloned());
        }
        if let Some(parts) = self.parts.get(&self.web.node(view)) {
            let mut contexts = HashMap::new();
            let mut apart = Vec::new();
            for (i, block) in blocks.into_iter().enumerate() {
                contexts.extend(of_context.get(&i).map(|context| (apart.len(), *context)));
                match block.is_always() {
                    true => apart.push(block),
                    false => apart.extend(split(block, parts)),
                }
            }
            (blocks, of_context) = (apart, contexts);
        }
        (blocks, of_context, places)
    }

    fn looks(&self, view: ViewId, place: Place, blocks: &[&Block], places: &[Place]) -> Vec<Look> {
        let (kind, form) = (self.web.kind(view), self.web.form(view));
        let mut state = self.web.state(view, blocks.iter().copied());
        state.place = place;
        for block in blocks {
            if let Some(Change::Place(place)) = block.change {
                state.place = places[place];
            }
        }
        state.in_scroll = self.web.is_in_scroll(view, state.place);
        if state.limit(PropId::MinWidth) == Some(Limit::Hug) {
            state.in_given_width = self.web.is_in_given_width(view);
        }
        let setting = &self.settings[&self.web.node(view)];
        let mut looks = if kind == NodeKind::Span {
            vec![Look::default()]
        } else {
            looks(kind, form, &state)
        };
        if self.web.merged.contains_key(&view) {
            looks[0].classes = looks[0].classes.with(C::Y);
        }
        look::add(&mut looks[0], kind, &state, setting, self.enter);
        if let (NodeKind::Image, [_, image]) = (kind, looks.as_mut_slice()) {
            look::add_to_image(image, &state, setting);
        }
        if let (NodeKind::TextInput, [view, field]) = (kind, looks.as_mut_slice()) {
            // The field in the view has the focus, and the ring.
            let is_ring = |(name, _): &mut (&str, String)| *name == "outline-color";
            field.values.extend(view.values.extract_if(.., is_ring));
        }
        looks
    }

    /// What a view is for its children, as rules look at it.
    fn place_in(&self, view: ViewId, looks: &[Look]) -> Place {
        let form = self.web.form(view);
        let content = form.content().min(looks.len() - 1);
        let mut outer = match content.checked_sub(1) {
            Some(around) => looks[around].classes,
            None => C::NONE,
        };
        if let Some(scroll) = self.web.merged.get(&view) {
            let blocks = self.web.blocks_of(*scroll);
            let blocks: Vec<&Block> = blocks.iter().filter(|block| block.is_always()).collect();
            let around = self.looks(*scroll, Place::default(), &blocks, &[]);
            outer = around[around.len() - 1].classes;
        }
        let parent = looks[content].classes;
        Place { parent, outer }.seen()
    }

    fn find_contexts(&self, node: ViewId) -> Vec<Context> {
        let window = Place {
            parent: C::COLUMN,
            outer: C::NONE,
        };
        let always = |place: Place, parents: Vec<Rc<[ViewId]>>, is_boxed: bool| Context {
            is_boxed,
            ..Context::new((place, place), parents, Vec::new())
        };
        let web = self.web;
        let is_layer = matches!(web.kind(node), NodeKind::Layer | NodeKind::Span);
        let has_theme = web.has_theme(node);
        let mut contexts = Contexts::default();
        let mut places = HashSet::new();
        for view in &web.group[&node] {
            let parents = web.parents.get(view).into_iter().flatten();
            for parent in parents.filter(|_| !is_layer) {
                if web.boxed.contains(view) {
                    let place = Place {
                        parent: AROUND,
                        outer: C::NONE,
                    };
                    contexts.add(&[always(place, vec![self.used(*parent)], true)]);
                } else if places.insert(*parent) {
                    // Several calls can be in the same place.
                    contexts.add(&self.contexts_in(*parent, node, has_theme));
                }
            }
            if web.window.contains(view) && !is_layer {
                contexts.add(&[always(window, Vec::new(), false)]);
            }
        }
        if contexts.all.is_empty() {
            let place = if is_layer { Place::default() } else { window };
            contexts.add(&[always(place, Vec::new(), false)]);
        }
        contexts.joined()
    }

    /// What there can be of a node, with what calls make of it: all that are somewhere, or everything if nobody shows it.
    fn used(&self, node: ViewId) -> Rc<[ViewId]> {
        let web = self.web;
        let find = || {
            let all = &web.group[&node];
            let is_used =
                |view: &&ViewId| web.window.contains(view) || web.parents.contains_key(view);
            let some_used = all.iter().any(|view| is_used(&view));
            let used = all.iter().filter(|view| !some_used || is_used(view));
            used.copied().collect()
        };
        let mut known = self.used.borrow_mut();
        known.entry(node).or_insert_with(find).clone()
    }

    /// The contexts that a node has in what there can be of another one.
    fn contexts_in(&self, parent: ViewId, node: ViewId, has_theme: bool) -> Rc<[Context]> {
        if let Some(known) = self.shared.borrow().get(&(parent, has_theme)) {
            return known.clone();
        }
        let mut contexts = Contexts::default();
        let mut is_shared = true;
        for alike in self.alike(parent).iter() {
            let (changes, is_own) = self.changes_in(alike, node, has_theme);
            let places = (alike.around.usual, alike.classes);
            contexts.add(&[Context::new(places, vec![alike.views.clone()], changes)]);
            is_shared &= !is_own;
        }
        let several = contexts.all.iter_mut().filter(|c| c.parents.len() > 1);
        for context in several {
            let mut views: Vec<ViewId> = context.views().collect();
            views.sort_unstable();
            context.parents = vec![views.into()];
        }
        let contexts: Rc<[Context]> = contexts.all.into();
        if is_shared {
            let mut shared = self.shared.borrow_mut();
            shared.insert((parent, has_theme), contexts.clone());
        }
        contexts
    }

    /// What views around a node are for it under conditions, and whether they can be something else for another node.
    fn changes_in(
        &self,
        alike: &Alike,
        node: ViewId,
        has_theme: bool,
    ) -> (Vec<(When, Place)>, bool) {
        let (around, parent) = (&alike.around, alike.views[0]);
        let mut is_own = false;
        let mut kept: Vec<(&[usize], Place)> = vec![(&[], around.usual)];
        let mut changes = Vec::new();
        for ((Set { on, from }, place), known) in around.states.iter().zip(&alike.whens) {
            let is_known = match &around.says {
                None => {
                    let wins = |(some, _): &&(&[usize], Place)| some.iter().all(|i| on.contains(i));
                    let last = kept.iter().rfind(wins);
                    last.is_some_and(|(_, old)| old == place)
                }
                // Any of those that hold may be the last one.
                Some(says) => {
                    let is_hidden = |on: &[usize], i: usize| is_said_again(says, on, i);
                    let may_win =
                        |(some, _): &&(&[usize], Place)| can_be_with(some, on, &is_hidden);
                    kept.iter().filter(may_win).all(|(_, old)| old == place)
                }
            };
            if is_known {
                continue;
            }
            let (when, about) = known.get_or_init(|| {
                let from = from.iter();
                let when = from.fold(When::always(), |when, i| when.and(&around.whens[*i]));
                let when = self.web.possible(parent, &when);
                let about = when.children();
                (when, about)
            });
            is_own |= !about.is_empty();
            let beside = self.web.beside(parent, node, about);
            let seen = when.seen_inside(parent.marker(), &beside, has_theme);
            if seen.is_never() {
                continue;
            }
            changes.push((seen, *place));
            kept.push((on, *place));
        }
        self.web.give_up_if_lost(&alike.views);
        (changes, is_own)
    }

    /// The views that there can be of a node, those that are the same for all in them together.
    fn alike(&self, node: ViewId) -> Rc<[Alike]> {
        if let Some(known) = self.alike.borrow().get(&node) {
            return known.clone();
        }
        let mut all: Vec<(Rc<Around>, Place, Vec<ViewId>)> = Vec::new();
        let mut known: HashMap<(Rc<Around>, Place), usize> = HashMap::new();
        for view in self.used(node).iter() {
            let around = self.around(*view);
            let classes = self.place_by_classes(*view).seen();
            let place = known.entry((around.clone(), classes)).or_insert(all.len());
            match all.get_mut(*place) {
                Some((.., views)) => views.push(*view),
                None => all.push((around, classes, vec![*view])),
            }
        }
        let all = all.into_iter().map(|(around, classes, views)| Alike {
            whens: around.states.iter().map(|_| OnceCell::new()).collect(),
            around,
            classes,
            views: views.into(),
        });
        let all: Rc<[Alike]> = all.collect();
        self.alike.borrow_mut().insert(node, all.clone());
        all
    }

    /// What a view is for those in it.
    fn around(&self, parent: ViewId) -> Rc<Around> {
        if let Some(known) = self.arounds.borrow().get(&parent) {
            return known.clone();
        }
        let around = Rc::new(self.find_around(parent));
        self.arounds.borrow_mut().insert(parent, around.clone());
        around
    }

    fn find_around(&self, parent: ViewId) -> Around {
        const PROPS: &[PropId] = &[PropId::Align, PropId::Columns, PropId::Axis];
        const OTHERS: &[Change] = &[Change::OthersX, Change::OthersY];
        let blocks = self.web.blocks_of(parent);
        let place = |on: &dyn Fn(&Block) -> bool| {
            let blocks: Vec<&Block> = blocks.iter().filter(|b| b.is_always() || on(b)).collect();
            self.place_in(parent, &self.looks(parent, Place::default(), &blocks, &[]))
        };
        let says = |block: &Block| {
            let props = block.values.iter().map(|(prop, _)| *prop);
            let props = props.filter(|prop| PROPS.contains(prop)).map(Says::Prop);
            let others = block.change.filter(|change| OTHERS.contains(change));
            props.chain(others.map(Says::Others)).collect::<Vec<Says>>()
        };
        // Blocks that do the same: one of them, and when one of them applies. Each of the properties says something else, so what a block does
        // alone says what it does with others.
        let mut same: Vec<(usize, Vec<Says>, Place, When)> = Vec::new();
        for (i, block) in blocks.iter().enumerate() {
            let (says, when) = (says(block), block.when());
            if block.is_always() || says.is_empty() {
                continue;
            }
            let does = place(&|other| std::ptr::eq(other, block));
            // It can go to an earlier one if nothing between them can apply together with it.
            let earlier = same.iter().rposition(|other| {
                (&other.1, other.2) == (&says, does) || can_meet([&other.3, &when])
            });
            match earlier {
                Some(at) if (&same[at].1, same[at].2) == (&says, does) => {
                    let old = std::mem::replace(&mut same[at].3, When::never());
                    same[at].3 = old.or(when);
                }
                _ => same.push((i, says, does, when)),
            }
        }
        let whens: Vec<When> = same.iter().map(|(.., when)| when.clone()).collect();
        let all = self.web.sets(&whens, None);
        let says = is_cut(&all).then(|| {
            let says = same.iter().map(|(_, says, ..)| says.clone());
            says.collect::<Vec<Vec<Says>>>()
        });
        let mut rows = match &says {
            None => {
                let mut all = all.to_vec();
                // Later ones win, so more conditions come after fewer.
                all.sort_by_key(|set| set.on.len());
                all
            }
            Some(says) => {
                let is_hidden = |on: &[usize], i: usize| is_said_again(says, on, i);
                self.shown(parent, &whens, &|_, _| true, &is_hidden)
            }
        };
        rows.retain(|set| !set.on.is_empty());
        let states = rows.into_iter().map(|set| {
            let is_on =
                |block: &Block| (set.on.iter()).any(|i| std::ptr::eq(block, &blocks[same[*i].0]));
            let place = place(&is_on);
            (set, place)
        });
        let around = Around {
            usual: place(&|_| false),
            states: states.collect(),
            says,
            whens,
        };
        self.web.give_up_if_lost(&[parent]);
        around
    }

    fn layered(&self, classes: Classes, place: Place) -> Layered {
        let mut known = self.layered.borrow_mut();
        let found = known.entry((classes, place));
        found
            .or_insert_with(|| Rc::new(layout(classes, place)))
            .clone()
    }

    /// The rules of a view, and classes that keep them from doing what they should.
    fn write_view(&self, view: ViewId) -> (Written, Classes) {
        let web = self.web;
        let (blocks, of_context, places) = self.blocks(view);
        let contexts = &self.contexts[&web.node(view)];
        let classes = &self.classes[&view];
        let base = web.views[view].base.map(|base| &self.written[&base]);
        let mut rules: Vec<Rule> = base.map(|base| base.rules.clone()).unwrap_or_default();
        let inherited = rules.len();
        let mut blocking = C::NONE;

        let is_hidden = |on: &[usize], i: usize| {
            let context = of_context.get(&i);
            let later = on.iter().filter(|j| {
                **j > i && (blocks[i].change.is_none() || of_context.get(j) == context)
            });
            is_hidden_by(&blocks[i], &later.map(|j| &blocks[*j]).collect::<Vec<_>>())
        };
        let (combinations, is_many) = self.combinations(view, &blocks, &is_hidden);
        for Set { on, from } in combinations {
            let mut own_contexts = on.iter().filter_map(|i| of_context.get(i));
            let own_context = own_contexts.next();
            if own_contexts.any(|other| Some(other) != own_context) {
                continue;
            }
            let applying: Vec<&Block> = (0..blocks.len())
                .filter(|i| blocks[*i].is_always() || on.contains(i))
                .map(|i| &blocks[i])
                .collect();
            let mut found: Vec<Vec<(usize, Vec<Decl>)>> = vec![Vec::new(); classes.len()];
            for (number, context) in contexts.iter().enumerate() {
                if own_context.is_some_and(|own| *own != number) {
                    continue;
                }
                let looks = self.looks(view, context.place, &applying, &places);
                let mut place = applying
                    .iter()
                    .rev()
                    .find_map(|block| match block.change {
                        Some(Change::Place(place)) => Some(places[place]),
                        _ => None,
                    })
                    .unwrap_or(context.place);
                let mut place_now = context.classes;
                for (element, look) in looks.iter().enumerate() {
                    let is_here = |rule: &&Rule| {
                        rule.element == element
                            && rule
                                .contexts
                                .as_ref()
                                .is_none_or(|all| all.contains(&number))
                    };
                    let applies = |rule: &&Rule| {
                        is_here(rule) && rule.blocks.iter().all(|block| on.contains(block))
                    };
                    let now = self.layered(classes[element], place_now);
                    let target = self.layered(look.classes, place);
                    let wanted = look.values.iter().map(|(n, v)| (*n, v.as_str()));
                    let wanted = Given::new(&target, wanted);
                    let is_same = look.classes == classes[element];
                    let left = |more: Option<&Rule>| {
                        let given = rules.iter().filter(applies).chain(more);
                        let given = given.flat_map(|rule| &rule.values);
                        let given = Given::new(&now, given.map(|(n, v)| (n.as_str(), v.as_str())));
                        difference(&given, &wanted, is_same)
                    };
                    let mut values = left(None);
                    if is_many {
                        // What is hidden by these blocks may apply too, and its rules must not be seen either.
                        let may_apply = |rule: &&Rule| {
                            is_here(rule)
                                && !applies(rule)
                                && can_be_with(&rule.blocks, &on, &is_hidden)
                        };
                        let mut seen: HashSet<&[Decl]> = HashSet::new();
                        for rule in rules.iter().filter(may_apply) {
                            if !seen.insert(&rule.values) {
                                continue;
                            }
                            for decl in left(Some(rule)) {
                                if !values.iter().any(|(name, _)| *name == decl.0) {
                                    values.push(decl);
                                }
                            }
                        }
                    }
                    let is_blocked =
                        |(name, _): &(String, String)| now.get(name).is_some_and(|v| v.1);
                    if values.iter().any(is_blocked) {
                        let mut may_go = C::FL.with(C::LY);
                        may_go = may_go.with(C::FX.when(place_now.parent.has(C::OX)));
                        may_go = may_go.with(C::FY.when(place_now.parent.has(C::OY)));
                        if classes[element].has(C::IMG) || classes[element].has(C::CANVAS) {
                            may_go = may_go.with(C::FY);
                        }
                        blocking = blocking.with(classes[element].both(may_go));
                    }
                    found[element].push((number, values));
                    // What is inside of this element.
                    place = Place {
                        parent: look.classes,
                        outer: place.parent,
                    };
                    place_now = Place {
                        parent: classes[element],
                        outer: place_now.parent,
                    };
                }
            }
            let mut when = None;
            for (element, found) in found.into_iter().enumerate() {
                let is_same = found.windows(2).all(|pair| pair[0].1 == pair[1].1);
                let everywhere =
                    is_same && (own_context.is_some() || found.len() == contexts.len());
                let mut groups: Vec<(Vec<usize>, Vec<Decl>)> = Vec::new();
                for (number, values) in found {
                    match groups.iter_mut().find(|(_, other)| *other == values) {
                        Some((numbers, _)) => numbers.push(number),
                        None => groups.push((vec![number], values)),
                    }
                }
                groups.retain(|(_, values)| !values.is_empty());
                if !groups.is_empty() {
                    // Most sets change nothing, and to write down when they hold can take long.
                    let when = when.get_or_insert_with(|| {
                        let from = from.iter().map(|i| blocks[*i].when());
                        let when = from.fold(When::always(), |all, when| all.and(&when));
                        web.possible(view, &when)
                    });
                    for (numbers, values) in groups {
                        rules.push(Rule {
                            blocks: on.clone(),
                            from: from.clone(),
                            when: when.clone(),
                            contexts: (!everywhere).then_some(numbers),
                            element,
                            values,
                        });
                    }
                }
            }
        }
        web.give_up_if_lost(&[view]);
        (Written { rules, inherited }, blocking)
    }

    /// Sets of blocks that can apply together and depend on each other, and when that is, in the order in which their rules have to be written.
    ///
    /// Of very many blocks not every set is there, only those in which `is_hidden` says of none that the others hide it. The second result says that this is
    /// so. Then what is hidden by a set can apply together with it.
    fn combinations(
        &self,
        view: ViewId,
        blocks: &[Block],
        is_hidden: &dyn Fn(&[usize], usize) -> bool,
    ) -> (Vec<Set>, bool) {
        let Some(parts) = self.parts.get(&self.web.node(view)) else {
            let joint = joint(&self.joint_props(view, blocks), blocks);
            let mut all = self.sets_of(blocks, &joint);
            all.sort_by(|Set { on: a, .. }, Set { on: b, .. }| {
                (a.last(), a.len(), a).cmp(&(b.last(), b.len(), b))
            });
            return (all, false);
        };
        // A set also says again what its blocks hide. So everything that has to do with one of them has to be in the set, also through others: a later block
        // that isn't would be undone.
        let part = |i: usize| part_of(&blocks[i], parts);
        let (some, whens) = conditional(blocks);
        let is_near = |on: &[usize], i: usize| on.iter().any(|j| part(some[i]) == part(some[*j]));
        let mut all = self.shown(view, &whens, &is_near, &|on, i| {
            let on: Vec<usize> = on.iter().map(|j| some[*j]).collect();
            is_hidden(&on, some[i])
        });
        renumber(&mut all, &some);
        (all, true)
    }

    /// The groups of properties of which the CSS depends on all. The first is that of a [`Change`].
    fn joint_props(&self, view: ViewId, blocks: &[Block]) -> Vec<Vec<PropId>> {
        joint_props(self.web.kind(view), self.web.form(view), blocks)
    }

    /// The sets of conditions that can hold together without one that the others hide: `is_hidden(on, i)` says that everything `i` changes is changed again by
    /// later ones in `on`. Twenty that change the same property are only twenty sets, where [`sets`] has a million.
    ///
    /// They are in such an order that a set comes after all others that can hold at the same time and in which something is hidden by this one: the last
    /// condition in which two of them differ decides.
    fn shown(
        &self,
        view: ViewId,
        whens: &[When],
        is_next: &dyn Fn(&[usize], usize) -> bool,
        is_hidden: &dyn Fn(&[usize], usize) -> bool,
    ) -> Vec<Set> {
        let mut all = sets_to_see(whens, is_next, is_hidden);
        if is_cut(&all) {
            self.web.give_up(view);
        }
        all.sort_by(|a, b| a.on.iter().rev().cmp(b.on.iter().rev()));
        all
    }

    /// The sets of blocks that can apply together and are near each other, directly or through others. Those with a common bit in `joint` are.
    fn sets_of(&self, blocks: &[Block], joint: &[u128]) -> Vec<Set> {
        let (some, whens) = conditional(blocks);
        let joint: Vec<u128> = some.iter().map(|i| joint[*i]).collect();
        let mut all = self.web.sets(&whens, Some(&joint)).to_vec();
        renumber(&mut all, &some);
        all
    }

    /// The rules that a view adds to those of the one it is made of, in the order in which they are written, and when each one applies. Those about a view
    /// around are there for each of them.
    pub fn own_rules(&self, view: ViewId) -> Vec<(Cow<'_, When>, &Rule)> {
        let Written { rules, inherited } = &self.written[&view];
        let own = &rules[*inherited..];
        let node = self.web.node(view);
        let contexts = &self.contexts[&node];
        let is_one =
            |context: &Context| context.changes.is_empty() || context.views().nth(1).is_none();
        if contexts.iter().all(is_one) {
            let own = own.iter();
            return own.map(|rule| (Cow::Borrowed(&rule.when), rule)).collect();
        }
        let (blocks, of_context, _) = self.blocks(view);
        let first = of_context.keys().min().copied().unwrap_or_default();
        // The same order as in `combinations`, as if each view around had blocks of its own.
        let is_many = self.parts.contains_key(&node);
        let order = |rule: &Rule, around: Option<(usize, ViewId)>| {
            let place = |block: &usize| match around {
                Some(around) if of_context.contains_key(block) => (1, Some(around), *block),
                _ => (if *block < first { 0 } else { 2 }, None, *block),
            };
            let mut blocks: Vec<_> = rule.blocks.iter().map(place).collect();
            if is_many {
                blocks.reverse();
                return (None, 0, blocks);
            }
            (blocks.last().copied(), blocks.len(), blocks)
        };
        let mut all = Vec::new();
        for rule in own {
            let own = rule.blocks.iter().find_map(|block| of_context.get(block));
            let Some(own) = own else {
                all.push((order(rule, None), (Cow::Borrowed(&rule.when), rule)));
                continue;
            };
            let start = of_context.iter().filter(|(_, context)| *context == own);
            let start = start.map(|(block, _)| *block).min().unwrap_or_default();
            for (context, other) in contexts[*own].each() {
                let from = rule.from.iter().map(|block| match of_context.get(block) {
                    Some(_) => context.changes[*block - start].0.clone(),
                    None => blocks[*block].when(),
                });
                let when = from.fold(When::always(), |all, when| all.and(&when));
                let when = self.web.possible(view, &when);
                let first = context.parents[0][0].marker();
                let when = when.in_other(first, other.marker());
                all.push((
                    order(rule, Some((context.turn, other))),
                    (Cow::Owned(when), rule),
                ));
            }
        }
        all.sort_by(|(a, _), (b, _)| a.cmp(b));
        all.into_iter().map(|(_, rule)| rule).collect()
    }
}

/// The numbers of the blocks with a condition, and the conditions.
fn conditional(blocks: &[Block]) -> (Vec<usize>, Vec<When>) {
    let some = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| !block.is_always());
    some.map(|(i, block)| (i, block.when())).unzip()
}

fn renumber(sets: &mut [Set], some: &[usize]) {
    for i in sets
        .iter_mut()
        .flat_map(|set| set.on.iter_mut().chain(&mut set.from))
    {
        *i = some[*i];
    }
}

/// The number of the part that a block is about after [`split`].
fn part_of(block: &Block, parts: &Parts) -> usize {
    block.values.first().map_or(0, |(prop, _)| parts[prop])
}

/// The same as blocks that change one part each.
fn split(block: Block, parts: &Parts) -> Vec<Block> {
    let mut apart: BTreeMap<usize, Block> = BTreeMap::new();
    let new = || Block {
        when: block.when.clone(),
        ..Block::default()
    };
    if block.change.is_some() {
        apart.entry(0).or_insert_with(new).change = block.change;
    }
    for (prop, value) in &block.values {
        let part = apart.entry(parts[prop]).or_insert_with(new);
        part.values.push((*prop, value.clone()));
    }
    apart.into_values().collect()
}

/// Whether later ones of these conditions say again to children all that one of them says.
fn is_said_again(says: &[Vec<Says>], on: &[usize], i: usize) -> bool {
    let later = || on.iter().filter(|j| **j > i);
    let mut own = says[i].iter();
    own.all(|one| later().any(|j| says[*j].contains(one)))
}

/// Whether some conditions can hold at the same time as a set with nothing hidden in it: each is in the set or hidden by it.
fn can_be_with(some: &[usize], on: &[usize], is_hidden: &dyn Fn(&[usize], usize) -> bool) -> bool {
    some.iter().all(|i| on.contains(i) || is_hidden(on, *i))
}

/// Whether a block makes no difference when these later ones apply.
fn is_hidden_by(block: &Block, later: &[&Block]) -> bool {
    let changes = match block.change {
        None => true,
        Some(Change::Place(_)) => later
            .iter()
            .any(|other| matches!(other.change, Some(Change::Place(_)))),
        some => later.iter().any(|other| other.change == some),
    };
    let sets = |prop: PropId| {
        let of = |other: &&Block| other.values.iter().any(|(own, _)| *own == prop);
        later.iter().any(of)
    };
    changes && block.values.iter().all(|(prop, _)| sets(*prop))
}

/// Groups of properties of which the CSS depends on all.
fn joint_props(kind: NodeKind, form: Form, blocks: &[Block]) -> Vec<Vec<PropId>> {
    use PropId as P;
    let has = |prop: P| {
        blocks
            .iter()
            .any(|b| b.values.iter().any(|(p, _)| *p == prop))
    };
    let mut size = vec![
        P::Width,
        P::Height,
        P::MinWidth,
        P::MinWidthSize,
        P::MaxWidth,
        P::MaxWidthSize,
        P::MinHeight,
        P::MinHeightSize,
        P::MaxHeight,
        P::MaxHeightSize,
        P::Fill,
        P::Aspect,
        P::AlignSelf,
        P::Axis,
        P::Clip,
        P::Multiline,
    ];
    let edges = [
        P::PadTop,
        P::PadEnd,
        P::PadBottom,
        P::PadStart,
        P::BorderTop,
        P::BorderEnd,
        P::BorderBottom,
        P::BorderStart,
    ];
    if has(P::Aspect) || has(P::Multiline) || kind == NodeKind::Icon {
        size.extend(edges);
    }
    match kind {
        NodeKind::Layer => size.extend([P::Anchor, P::Gap]),
        NodeKind::Image => size.push(P::Source),
        // Columns that share the width fill, and others don't. Rows say whether the view can be cut short.
        NodeKind::Grid => size.extend([P::Columns, P::Rows]),
        _ => {}
    }
    if blocks
        .iter()
        .any(|b| matches!(b.change, Some(Change::Place(_))))
    {
        size.push(P::ColumnSpan);
    }
    let cuts = |change| blocks.iter().any(|b| b.change == Some(change));
    if cuts(Change::CutStretched) {
        size.push(P::Align);
    }
    let mut lines = vec![P::Overflow, P::MaxLines, P::Clip, P::Wrap, P::TextDirection];
    if form == Form::One && has(P::MaxLines) {
        lines.extend(edges);
    }
    let mut paint = vec![P::Background];
    paint.extend(&edges[4..]);
    paint.extend([P::Width, P::Height]);
    let mut groups = vec![
        size,
        vec![P::Gap, P::LineGap],
        lines,
        vec![P::Underline, P::Strikethrough],
        vec![P::OffsetX, P::OffsetY, P::OffsetXPart, P::OffsetYPart],
        vec![P::Data, P::StrokeWidth, P::Mirror],
        if has(P::Background) {
            paint
        } else {
            Vec::new()
        },
        vec![P::Font],
        // One that can't be seen is set in another way.
        vec![P::FocusRing],
        vec![P::Columns, P::Align],
    ];
    let columns = blocks.iter().flat_map(|b| &b.values);
    let mut columns = columns.filter(|(prop, _)| *prop == P::Columns);
    if columns.any(|(_, val)| val.as_ref().is_some_and(State::has_limited_columns)) {
        groups.push(vec![P::Columns, P::Gap]);
    }
    for prop in taken_back(blocks) {
        if !groups.iter().any(|group| group.contains(&prop)) {
            groups.push(vec![prop]);
        }
    }
    groups
}

/// For each block the groups of properties that it changes, as bits.
fn joint(groups: &[Vec<PropId>], blocks: &[Block]) -> Vec<u128> {
    let bits = |block: &Block| {
        let mut bits = u128::from(block.change.is_some());
        for (i, group) in groups.iter().enumerate() {
            let is_in = block.values.iter().any(|(prop, _)| group.contains(prop));
            bits |= u128::from(is_in) << i;
        }
        bits
    };
    blocks.iter().map(bits).collect()
}

/// The properties that a condition gives the value that they may have without any, after a weaker one gave them another. Alone it needs no rule
/// for that, but it does together with the weaker one.
fn taken_back(blocks: &[Block]) -> BTreeSet<PropId> {
    let mut usual: BTreeMap<PropId, &Option<Val>> = BTreeMap::new();
    let mut changed: BTreeSet<PropId> = BTreeSet::new();
    let mut found = BTreeSet::new();
    for block in blocks.iter().filter(|block| block.is_always()) {
        usual.extend(block.values.iter().map(|(prop, value)| (*prop, value)));
    }
    for block in blocks.iter().filter(|block| !block.is_always()) {
        for (prop, value) in &block.values {
            let may_be_usual = match (usual.get(prop), value) {
                (Some(Some(Val::Const(usual))), Some(Val::Const(value))) => usual == value,
                _ => true,
            };
            let is_written = matches!(value, Some(Val::Slot { .. }));
            if !changed.insert(*prop) && may_be_usual && !is_written {
                found.insert(*prop);
            }
        }
    }
    found
}

/// The values that an element has.
struct Given<'a> {
    /// As written.
    raw: BTreeMap<&'a str, &'a str>,
    /// With what the helpers are put in, and without them.
    plain: Values,
}

impl<'a> Given<'a> {
    fn new(
        layered: &'a BTreeMap<String, (String, bool)>,
        own: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        let mut raw: BTreeMap<&str, &str> = BTreeMap::new();
        for (name, (value, _)) in layered {
            raw.insert(name, value);
        }
        for (name, value) in own {
            if !layered.get(name).is_some_and(|(_, important)| *important) {
                raw.insert(name, value);
            }
        }
        let names = raw.iter().filter(|(name, _)| !HELPERS.contains(name));
        let plain = names.map(|(name, value)| ((*name).to_string(), substituted(value, &raw)));
        Self {
            plain: plain.collect(),
            raw,
        }
    }
}

/// A value with the values of helpers in place of their names.
fn substituted(value: &str, all: &BTreeMap<&str, &str>) -> String {
    let Some(start) = value.find("var(--") else {
        return value.to_string();
    };
    let inside = &value[start + 4..];
    let mut depth = 1;
    let end = inside.find(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        depth == 0
    });
    let Some(end) = end else {
        return value.to_string();
    };
    let (name, usual) = match inside[..end].split_once(',') {
        Some((name, usual)) => (name, Some(usual)),
        None => (&inside[..end], None),
    };
    let own = all
        .get(name)
        .filter(|value| HELPERS.contains(&name) && **value != "initial");
    let own = own
        .copied()
        .or_else(|| usual.filter(|_| HELPERS.contains(&name)));
    let own = own.map_or_else(
        || value[start..start + 5 + end].to_string(),
        |own| substituted(own, all),
    );
    let rest = substituted(&inside[end + 1..], all);
    least(&format!("{}{own}{rest}", &value[..start]))
}

/// `span min(2,3)` as `span 2`.
fn least(value: &str) -> String {
    let known = || {
        let (before, rest) = value.split_once("min(")?;
        let (inside, after) = rest.split_once(')')?;
        let (a, b) = inside.split_once(',')?;
        let least = a.parse::<u32>().ok()?.min(b.parse().ok()?);
        Some(format!("{before}{least}{after}"))
    };
    known().unwrap_or_else(|| value.to_string())
}

/// What has to be written so that an element has the wanted values.
fn difference(given: &Given<'_>, wanted: &Given<'_>, same_classes: bool) -> Vec<(String, String)> {
    let mut out: Values = BTreeMap::new();
    let names: std::collections::BTreeSet<&String> =
        given.plain.keys().chain(wanted.plain.keys()).collect();
    for name in names {
        let (old, new) = (given.plain.get(name), wanted.plain.get(name));
        let usual = initial(name);
        if old.map_or(usual, String::as_str) == new.map_or(usual, String::as_str) {
            continue;
        }
        let raw = (given.raw.get(name.as_str()), wanted.raw.get(name.as_str()));
        if let (true, (Some(old), Some(new))) = (same_classes, raw)
            && old == new
        {
            for helper in HELPERS {
                let is_used = new.contains(&format!("var({helper}"));
                if let Some(value) = wanted.raw.get(helper)
                    && is_used
                    && given.raw.get(helper) != Some(value)
                {
                    out.insert(helper.into(), (*value).into());
                }
            }
            continue;
        }
        out.insert(
            name.clone(),
            new.map_or_else(|| usual.to_string(), Clone::clone),
        );
    }
    // `flex: var(--fl) 1 0%` says nothing at all without its weight.
    let flex = ["flex-grow", "flex-shrink", "flex-basis"];
    let has_weight = |weight: &String| !weight.contains("var(");
    if out.contains_key(flex[0]) && !given.plain.get(flex[0]).is_none_or(has_weight) {
        for name in flex {
            let value = wanted.plain.get(name);
            let value = value.map_or_else(|| initial(name).to_string(), Clone::clone);
            out.insert(name.into(), value);
        }
    }
    // The `::before` of an icon calculates with these, and it has rules of its own.
    if wanted.raw.contains_key("--by") {
        for helper in ["--icon", "--least"] {
            let [old, new] = [given, wanted].map(|all| all.raw.get(helper).unwrap_or(&"initial"));
            if old != new {
                out.insert(helper.into(), (*new).into());
            }
        }
    }
    out.into_iter().collect()
}

/// The value of a property for which nothing is said.
fn initial(name: &str) -> &'static str {
    match name {
        "width"
        | "height"
        | "min-width"
        | "min-height"
        | "align-self"
        | "justify-self"
        | "aspect-ratio"
        | "z-index"
        | "isolation"
        | "flex-basis"
        | "grid-row"
        | "grid-column"
        | "inset-block-start"
        | "inset-block-end"
        | "inset-inline-start"
        | "inset-inline-end"
        | "grid-auto-rows"
        | "pointer-events"
        | "user-select"
        | "-webkit-user-select" => "auto",
        "max-width"
        | "max-height"
        | "box-shadow"
        | "contain"
        | "translate"
        | "rotate"
        | "scale"
        | "filter"
        | "backdrop-filter"
        | "-webkit-backdrop-filter"
        | "text-decoration-line"
        | "grid-template-columns"
        | "grid-template-rows"
        | "-webkit-line-clamp"
        | "fill"
        | "animation"
        | "~animation"
        | "contain-intrinsic-size"
        | "container" => "none",
        "opacity" | "flex-shrink" | "--flip" => "1",
        "text-wrap" => "wrap",
        "text-align-last" => "auto",
        "unicode-bidi" => "plaintext",
        "text-overflow" => "clip",
        "display" => "block",
        "position" => "static",
        "overflow-x" | "overflow-y" => "visible",
        "background" => "0 0",
        name if BORDER_STYLES.contains(&name) => "solid",
        name if BORDER_COLORS.contains(&name) => "currentColor",
        "stroke" => "currentColor",
        "outline-color" => "var(--ring,currentColor)",
        "stroke-linecap" | "stroke-linejoin" => "round",
        "stroke-width" => "2",
        "fill-rule" => "nonzero",
        "cursor"
        | "color"
        | "font"
        | "text-align"
        | "line-height"
        | "direction"
        | "letter-spacing"
        | "font-variant-numeric"
        | "font-variant-ligatures"
        | "--ring"
        | "--caret"
        | "--hint"
        | "--picked"
        | "--paint"
        | "--scrim"
        | "--edge-x"
        | "--edge-y"
        | "--fade"
        | "white-space"
        | "white-space-collapse" => "inherit",
        "mix-blend-mode" | "align-items" | "justify-items" | "align-content"
        | "justify-content" | "word-break" => "normal",
        "transform-origin" | "object-position" => "50%",
        "object-fit" => "cover",
        "container-type" => "normal",
        "contain-intrinsic-inline-size" => "none",
        "box-sizing" => "content-box",
        "flex-direction" => "row",
        "flex-wrap" => "nowrap",
        "transition" => "none",
        _ => "0",
    }
}
