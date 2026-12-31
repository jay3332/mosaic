//! A program that does anything a program may do, at any moment it may do it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use mosaic_abi::{EventId, Extent, NodeKind, PropId};
use mosaic_text::{FontDb, TextStyle};

use super::made::{self, Made, kind, picture, slot_of, takes, tokens};
use super::values::{self, COLORS, FIRST, one_in, pick};
use crate::node::Flags;
use crate::test_util::Random;
use crate::{
    ArrangeCx, Canvas, DragPhase, EventData, Host, ImageRef, NodeId, Picture, Point, PointerKind,
    Scene, Size, StyleDef, System, ThemeId, Value,
};

/// What a view has heard that has to be followed by something else.
#[derive(Default)]
struct Heard {
    hovered: HashSet<NodeId>,
    focused: HashSet<NodeId>,
    pressed: HashSet<(NodeId, PointerKind, i32)>,
    dragged: HashSet<NodeId>,
}

pub(super) struct Program {
    /// For the step that is being done.
    pub random: Random,
    /// Values without sense are used, and styles that make things go in circles.
    pub any: bool,
    /// Lazy containers are used.
    pub lists: bool,
    pub styles: Vec<StyleDef>,
    pub made: HashMap<NodeId, Made>,
    /// Outermost views of trees that aren't in the window.
    pub loose: Vec<NodeId>,
    /// The last ones that were removed.
    gone: Vec<NodeId>,
    pub themes: Vec<(ThemeId, Vec<Value>, bool)>,
    pub tokens: Vec<Value>,
    pub dark: bool,
    pub images: HashMap<u32, Picture>,
    pub wake: Option<f64>,
    /// How many more things may happen in handlers in this step.
    pub budget: u32,
    names: u32,
    heard: Heard,
    /// What happened, if somebody wants to know.
    pub log: Option<Vec<String>>,
    pub calls: usize,
}

macro_rules! note {
    ($program:expr, $($what:tt)*) => {
        if let Some(log) = &mut $program.log {
            log.push(format!($($what)*));
        }
    };
}
pub(super) use note;

/// How many views there may be.
const MOST: usize = 45;

impl Program {
    pub fn new(scene: &mut Scene, random: &mut Random, any: bool, lists: bool) -> Self {
        let mut program = Self {
            any,
            lists,
            styles: values::styles(random, any),
            made: HashMap::new(),
            loose: Vec::new(),
            gone: Vec::new(),
            themes: Vec::new(),
            tokens: tokens(random),
            dark: false,
            images: HashMap::from([(1, picture(40.0))]),
            wake: None,
            budget: 0,
            names: 0,
            heard: Heard::default(),
            log: None,
            calls: 0,
            random: Random::new(random.next().into()),
        };
        for dark in [false, true, true, false] {
            let tokens = tokens(random);
            let id = scene.define_theme(tokens.clone(), dark);
            program.themes.push((id, tokens, dark));
        }
        scene.set_laid(program.laid());
        scene.set_theme(program.tokens.clone(), false);
        let own = scene.define_style(made::window_style());
        scene.add_layer(scene.root(), own);
        program
    }

    /// What the first two themes make of each other, and one of them of the window. The others are only there for this.
    pub fn laid(&self) -> [[ThemeId; 3]; 3] {
        let id = |at: usize| self.themes[at].0;
        [
            [id(0), id(1), id(2)],
            [id(1), id(0), id(3)],
            [ThemeId::WINDOW, id(0), id(3)],
        ]
    }

    /// All views, those in the window first.
    pub fn views(&self, scene: &Scene) -> Vec<NodeId> {
        let mut all = Vec::new();
        let mut work: Vec<NodeId> = self.loose.iter().rev().copied().collect();
        work.push(scene.root());
        while let Some(node) = work.pop() {
            if node != scene.root() {
                all.push(node);
            }
            let children: Vec<NodeId> = scene.children(node).collect();
            work.extend(children.into_iter().rev());
        }
        all
    }

    fn any_view(&mut self, scene: &Scene) -> Option<NodeId> {
        let all = self.views(scene);
        (!all.is_empty()).then(|| pick(&mut self.random, &all))
    }

    fn view_of(&mut self, scene: &Scene, is: impl Fn(&Made) -> bool) -> Option<NodeId> {
        let mut all = self.views(scene);
        all.retain(|node| is(&self.made[node]));
        (!all.is_empty()).then(|| pick(&mut self.random, &all))
    }

    /// Makes a view that isn't in any tree yet.
    fn make(&mut self, scene: &mut Scene, kind: NodeKind) -> NodeId {
        let any = self.any;
        let r = &mut self.random;
        let mut made = Made {
            kind: Some(kind),
            variant: r.below(8),
            watchers: (0..r.below(12).saturating_sub(9))
                .map(|_| (one_in(r, 2), one_in(r, 2), None))
                .collect(),
            theme: one_in(r, 12).then(|| r.below(2) as usize),
            ..Made::default()
        };
        made.values = PropId::ALL
            .iter()
            .map(|&prop| match FIRST.contains(&prop) || one_in(r, 12) {
                true => values::value(r, prop, kind, any),
                false => Value::Unset,
            })
            .collect();
        for _ in 0..r.below(3) {
            made.styles.push(r.below(self.styles.len() as u32) as usize);
        }
        for &event in EventId::ALL {
            if one_in(r, 4) {
                made.events.push(event);
            }
        }
        self.build(scene, made)
    }

    fn build(&mut self, scene: &mut Scene, made: Made) -> NodeId {
        let node = made::put(scene, &made, &self.styles, &self.themes);
        note!(self, "make {node:?} {}", made::about(&made));
        self.made.insert(node, made);
        node
    }

    /// Notes that views aren't there anymore.
    fn forget(&mut self, scene: &Scene, all: &[NodeId]) {
        for node in all {
            assert!(!scene.is_alive(*node), "{node:?} is still there");
            self.made.remove(node);
            self.gone.push(*node);
        }
        self.unhear(all);
    }

    /// Nothing that these have heard of has to end.
    fn unhear(&mut self, all: &[NodeId]) {
        let gone = |node: &NodeId| all.contains(node);
        self.heard.hovered.retain(|node| !gone(node));
        self.heard.focused.retain(|node| !gone(node));
        self.heard.pressed.retain(|(node, ..)| !gone(node));
        self.heard.dragged.retain(|node| !gone(node));
    }

    pub fn inside(&self, scene: &Scene, node: NodeId) -> Vec<NodeId> {
        let mut all = vec![node];
        let mut at = 0;
        while at < all.len() {
            all.extend(scene.children(all[at]));
            at += 1;
        }
        all
    }

    pub fn remove(&mut self, scene: &mut Scene, node: NodeId) {
        note!(self, "remove {node:?}");
        let all = self.inside(scene, node);
        scene.remove(node);
        self.loose.retain(|&n| n != node);
        self.forget(scene, &all);
    }

    /// Puts a view somewhere where its kind may be.
    fn place(&mut self, scene: &mut Scene, node: NodeId) {
        let kind = self.made[&node].kind.expect("a kind");
        let inside = self.inside(scene, node);
        let mut places = self.views(scene);
        places.retain(|n| {
            let made = &self.made[n];
            let to = made.kind.expect("a kind");
            let fits = match kind {
                NodeKind::Span => to == NodeKind::Text,
                _ => takes(to) && made.items.is_none(),
            };
            fits && !inside.contains(n)
        });
        if kind != NodeKind::Span {
            for _ in 0..3 {
                places.push(scene.root());
            }
        }
        let Some(&parent) = places.get(self.random.below(places.len().max(1) as u32) as usize)
        else {
            return;
        };
        let there: Vec<NodeId> = scene.children(parent).collect();
        let at = self.random.below(there.len() as u32 + 1) as usize;
        let before = there.get(at).copied();
        note!(self, "put {node:?} into {parent:?} before {before:?}");
        let was_loose = self.loose.contains(&node);
        let was_out = !self.is_in_window(scene, node);
        self.loose.retain(|&n| n != node);
        if !self.is_in_window(scene, parent) || was_loose {
            self.unhear(&inside);
        }
        // What leaves a press in the middle of it doesn't hear of its end.
        self.heard.pressed.clear();
        self.heard.dragged.clear();
        scene.insert(parent, node, before);
        assert_eq!(scene.parent(node), Some(parent));
        if was_out && self.is_in_window(scene, node) {
            // What was out for a moment only is still under the pointer.
            let hovered = inside.iter().filter(|&&n| scene.has_pointer(n));
            self.heard.hovered.extend(hovered);
        }
        let now: Vec<NodeId> = scene.children(parent).collect();
        if before != Some(node) {
            let place = now.iter().position(|&n| n == node).expect("in its parent");
            assert_eq!(now.get(place + 1).copied(), before);
        }
        let others = |all: &[NodeId]| -> Vec<NodeId> {
            all.iter().copied().filter(|&n| n != node).collect()
        };
        assert_eq!(others(&now), others(&there));
    }

    pub fn is_in_window(&self, scene: &Scene, node: NodeId) -> bool {
        let mut at = Some(node);
        while let Some(node) = at {
            if node == scene.root() {
                return true;
            }
            at = scene.parent(node);
        }
        false
    }

    /// Makes a view, maybe with others in it.
    fn add(&mut self, scene: &mut Scene) {
        let kind = match one_in(&mut self.random, 9) {
            true => NodeKind::Span,
            false => kind(&mut self.random),
        };
        let node = self.make(scene, kind);
        self.loose.push(node);
        if takes(kind) && one_in(&mut self.random, 3) {
            for _ in 0..self.random.below(4) {
                let kind = self::kind(&mut self.random);
                let child = self.make(scene, kind);
                scene.insert(node, child, None);
            }
        }
        if !one_in(&mut self.random, 12) {
            self.place(scene, node);
        }
    }

    /// Makes a scroll with a lazy container.
    fn add_list(&mut self, scene: &mut Scene) {
        let scroll = self.make(scene, NodeKind::Scroll);
        self.loose.push(scroll);
        let mut made = Made {
            kind: Some(NodeKind::Column),
            values: vec![Value::Unset; PropId::ALL.len()],
            ..Made::default()
        };
        made.values[slot_of(PropId::Lazy)] = Value::Bool(true);
        made.values[slot_of(PropId::Gap)] = Value::F32(self.random.below(3) as f32 * 2.0);
        let count = self.random.below(60);
        made.items = Some((0..count).map(|n| self.names + n).collect());
        self.names += count;
        let list = self.build(scene, made);
        scene.insert(scroll, list, None);
        scene.set_items(list, count);
        self.place(scene, scroll);
    }

    fn change_list(&mut self, scene: &mut Scene, list: NodeId) {
        let all = one_in(&mut self.random, 3);
        let r = &mut self.random;
        let Some(items) = self
            .made
            .get_mut(&list)
            .and_then(|made| made.items.as_mut())
        else {
            return;
        };
        let at = r.below(items.len() as u32 + 1);
        let removed = r.below(6).min(items.len() as u32 - at);
        let added = r.below(6);
        let first = self.names;
        self.names += added;
        let new = (0..added).map(|n| first + n);
        items.splice(at as usize..(at + removed) as usize, new);
        let count = items.len() as u32;
        note!(self, "splice {list:?} at {at}: -{removed} +{added}, {all}");
        if all {
            scene.set_items(list, count);
        } else {
            scene.splice_items(list, at, removed, added);
        }
    }

    /// Does one thing.
    pub fn act(&mut self, scene: &mut Scene) {
        let count = self.made.len();
        let what = match count {
            ..=12 => self.random.below(120),
            _ => 14 + self.random.below(106),
        };
        match what {
            0..=26 if count < MOST => {
                if self.lists && one_in(&mut self.random, 8) {
                    self.add_list(scene);
                } else {
                    self.add(scene);
                }
            }
            0..=36 => {
                if let Some(node) = self.view_of(scene, |made| made.item.is_none()) {
                    self.remove(scene, node);
                    // Another with the same key, right away.
                    if one_in(&mut self.random, 4) {
                        self.go_on(scene);
                    }
                }
            }
            37..=48 => {
                if let Some(node) = self.view_of(scene, |made| made.item.is_none()) {
                    if one_in(&mut self.random, 12) {
                        self.take_out(scene, node);
                    } else {
                        self.place(scene, node);
                    }
                }
            }
            49..=79 => {
                for _ in 0..1 + self.random.below(3) {
                    self.set_one(scene);
                }
            }
            80..=83 => self.go_on(scene),
            84..=86 => self.change_theme(scene),
            87..=91 => {
                if let Some(node) = self.view_of(scene, |m| m.kind == Some(NodeKind::Scroll)) {
                    let r = &mut self.random;
                    let mut to = Point::new(r.below(120) as f32 - 30.0, r.below(900) as f32 / 3.0);
                    if self.any && one_in(r, 6) {
                        to = Point::new(values::wild(r), values::wild(r));
                    }
                    note!(self, "scroll {node:?} to {to:?}");
                    scene.scroll_to(node, to);
                }
            }
            92..=95 => {
                let node = self
                    .any_view(scene)
                    .filter(|_| !one_in(&mut self.random, 4));
                let visible = one_in(&mut self.random, 2);
                note!(self, "focus {node:?} {visible}");
                scene.focus(node, visible);
            }
            96..=98 => {
                let some =
                    |m: &Made| matches!(m.kind, Some(NodeKind::TextInput) | Some(NodeKind::Text));
                if let Some(node) = self.view_of(scene, some) {
                    let r = &mut self.random;
                    let (from, to) = (r.below(12) as usize, r.below(12) as usize);
                    note!(self, "select {node:?} {from} {to}");
                    scene.select(node, from, to);
                }
            }
            99..=101 => {
                if let Some(node) = self.any_view(scene) {
                    let claimed = scene.claim(node);
                    note!(self, "claim {node:?}: {claimed:?}");
                    for (kind, id) in claimed {
                        // The others hear that it is over, and this one goes on without its start.
                        self.heard
                            .pressed
                            .retain(|&(n, k, i)| n != node || (k, i) != (kind, id));
                    }
                }
            }
            102..=104 => {
                if let Some(node) = self.any_view(scene) {
                    let made = self.made.get_mut(&node).expect("made");
                    let drawn = matches!(made.kind, Some(NodeKind::Canvas | NodeKind::Custom));
                    if drawn {
                        made.variant = self.random.below(8);
                    }
                    note!(self, "redraw {node:?}");
                    scene.redraw(node);
                }
            }
            105..=110 if self.lists => {
                if let Some(list) = self.view_of(scene, |made| made.items.is_some()) {
                    self.change_list(scene, list);
                }
            }
            105..=107 => {
                if let Some(node) = self.any_view(scene) {
                    let theme = (!one_in(&mut self.random, 3)).then(|| self.random.below(2));
                    let theme = theme.map(|n| n as usize);
                    note!(self, "theme {theme:?} for {node:?}");
                    scene.use_theme(node, theme.map(|n| self.themes[n].0));
                    self.made.get_mut(&node).expect("made").theme = theme;
                }
            }
            108..=110 => {
                let image = 1 + self.random.below(3);
                let new = (!one_in(&mut self.random, 3))
                    .then(|| picture(10.0 + self.random.below(4) as f32 * 10.0));
                note!(self, "image {image} {:?}", new.as_ref().map(|p| p.size));
                match &new {
                    Some(new) => self.images.insert(image, new.clone()),
                    None => self.images.remove(&image),
                };
                scene.set_image(ImageRef(image), new);
            }
            111 => {
                note!(self, "fonts");
                // A canvas on its way out keeps its drawing, with the numbers that its letters had.
                let keeps = scene.nodes.alive().any(|ix| {
                    let node = &scene.nodes[ix];
                    node.kind == NodeKind::Canvas && node.has(Flags::LEAVING)
                });
                if !keeps && scene.fonts().as_cells().is_none() {
                    *scene.fonts() = other_fonts(&mut self.random);
                }
                scene.fonts_changed();
            }
            112..=113 => {
                if let Some(node) = self.any_view(scene) {
                    let event = pick(&mut self.random, EventId::ALL);
                    note!(self, "listen {node:?} {event:?}");
                    scene.listen(node, event);
                    // It may hear of an end without a start, or the other way round.
                    let events = &mut self.made.get_mut(&node).expect("made").events;
                    let known = events.contains(&event);
                    events.push(event);
                    let hovers = match event {
                        EventId::Hover if !known => scene.has_pointer(node),
                        _ => self.heard.hovered.contains(&node),
                    };
                    let focused = !matches!(event, EventId::Focus | EventId::Blur)
                        && self.heard.focused.contains(&node);
                    self.unhear(&[node]);
                    self.heard.hovered.extend(hovers.then_some(node));
                    self.heard.focused.extend(focused.then_some(node));
                }
            }
            114 => {
                if let Some(node) = self.any_view(scene) {
                    let style = self.random.below(self.styles.len() as u32) as usize;
                    note!(self, "style {style} for {node:?}");
                    let id = scene.define_style(self.styles[style].clone());
                    scene.add_layer(node, id);
                    self.made.get_mut(&node).expect("made").styles.push(style);
                    self.disturb();
                }
            }
            115 => {
                if let Some(node) = self.any_view(scene) {
                    let sides = (one_in(&mut self.random, 2), one_in(&mut self.random, 2));
                    note!(self, "watch {node:?} {sides:?}");
                    let made = self.made.get_mut(&node).expect("made");
                    made.watchers.push((sides.0, sides.1, None));
                    scene.watch_size(node, sides.0, sides.1);
                }
            }
            116 => {
                let motion = values::motion(&mut self.random, self.any);
                scene.set_settle_motion(motion);
            }
            _ => {
                // Something about the whole window.
                let r = &mut self.random;
                match r.below(4) {
                    0 => {
                        let rtl = one_in(r, 2);
                        note!(self, "rtl {rtl}");
                        scene.set_rtl(rtl);
                    }
                    1 => {
                        let reduced = one_in(r, 2);
                        note!(self, "reduced {reduced}");
                        scene.set_reduced_motion(reduced);
                    }
                    2 => {
                        let system = pick(r, &[System::Apple, System::Windows, System::Other]);
                        note!(self, "{system:?}");
                        scene.set_system(system);
                    }
                    _ => {
                        let color = pick(r, &COLORS);
                        note!(self, "backdrop {color:x}");
                        scene.set_backdrop(color);
                    }
                }
            }
        }
    }

    fn change_theme(&mut self, scene: &mut Scene) {
        let r = &mut self.random;
        if one_in(r, 2) {
            self.tokens = tokens(r);
        } else {
            let at = r.below(5) as usize;
            self.tokens[at] = Value::Color(pick(r, &COLORS));
        }
        self.dark ^= one_in(r, 3);
        note!(self, "theme {:?} {}", self.tokens, self.dark);
        scene.set_theme(self.tokens.clone(), self.dark);
        self.disturb();
    }

    /// Puts a view into a tree that isn't in the window.
    fn take_out(&mut self, scene: &mut Scene, node: NodeId) {
        let kind = self.made[&node].kind.expect("a kind");
        if kind == NodeKind::Span || self.loose.contains(&node) {
            return;
        }
        let outer = self.make(scene, NodeKind::Column);
        self.loose.push(outer);
        note!(self, "take {node:?} out into {outer:?}");
        let inside = self.inside(scene, node);
        self.unhear(&inside);
        scene.insert(outer, node, None);
    }

    /// Makes a view in place of one that was removed.
    fn go_on(&mut self, scene: &mut Scene) {
        let Some(&old) = self.gone.last() else { return };
        if self.made.len() >= MOST {
            return;
        }
        let kind = kind(&mut self.random);
        let new = self.make(scene, kind);
        self.loose.push(new);
        let first = one_in(&mut self.random, 2);
        if first {
            self.place(scene, new);
        }
        let went = scene.continue_from(new, old);
        note!(self, "{new:?} goes on for {old:?}: {went}");
        if !first {
            self.place(scene, new);
        }
    }

    /// Something changed that can turn views on or off, so what they have heard may never end.
    fn disturb(&mut self) {
        self.heard.pressed.clear();
        self.heard.dragged.clear();
    }

    fn set_one(&mut self, scene: &mut Scene) {
        let Some(node) = self.any_view(scene) else {
            return;
        };
        let r = &mut self.random;
        let prop = match r.below(6) {
            0 => pick(
                r,
                &[
                    PropId::Disabled,
                    PropId::Animate,
                    PropId::Enter,
                    PropId::Exit,
                    PropId::Sticky,
                    PropId::Hidden,
                    PropId::Modal,
                    PropId::HoverOnly,
                    PropId::Z,
                ],
            ),
            1..=2 => pick(r, FIRST),
            _ => pick(r, PropId::ALL),
        };
        let made = self.made.get_mut(&node).expect("made");
        if prop == PropId::Lazy {
            return;
        }
        let value = values::value(r, prop, made.kind.expect("a kind"), self.any);
        let slot = slot_of(prop);
        made.values[slot] = value.clone();
        note!(self, "set {node:?} {prop:?} to {value:?}");
        scene.set(node, 0, slot as u8, value);
        self.disturb();
    }

    /// What a handler may do.
    fn maybe_act(&mut self, scene: &mut Scene, chance: u32) {
        while self.budget > 0 && one_in(&mut self.random, chance) {
            self.budget -= 1;
            self.act(scene);
        }
    }

    /// Checks that events come in pairs.
    fn hear(&mut self, scene: &Scene, node: NodeId, event: EventId, data: &EventData) {
        let made = &self.made[&node];
        let listens = |event| made.events.contains(&event);
        assert!(listens(event), "{node:?} doesn't listen to {event:?}");
        let finite = |p: Point| assert!(p.x.is_finite() && p.y.is_finite(), "{data:?}");
        match data {
            EventData::Hover(true) => {
                assert!(self.heard.hovered.insert(node), "hovers {node:?} twice");
            }
            EventData::Hover(false) => {
                self.heard.hovered.remove(&node);
            }
            EventData::Pointer(p) => {
                finite(p.position);
                finite(p.window_position);
                let key = (node, p.kind, p.id);
                match event {
                    EventId::PointerDown => {
                        let new = self.heard.pressed.insert(key);
                        let ends = listens(EventId::PointerUp) && listens(EventId::PointerCancel);
                        assert!(new || !ends, "{node:?} is pressed twice");
                    }
                    EventId::PointerUp | EventId::PointerCancel => {
                        self.heard.pressed.remove(&key);
                    }
                    _ => {}
                }
            }
            EventData::Drag(drag) => {
                finite(drag.position);
                finite(drag.offset);
                finite(drag.delta);
                finite(drag.velocity);
                match drag.phase {
                    DragPhase::Started => {
                        assert!(self.heard.dragged.insert(node), "{node:?} is dragged twice");
                    }
                    DragPhase::Moved => {}
                    DragPhase::Ended | DragPhase::Cancelled => {
                        self.heard.dragged.remove(&node);
                    }
                }
            }
            EventData::Size(size) => finite(Point::new(size.width, size.height)),
            EventData::Scroll { offset, .. } => finite(*offset),
            _ => {}
        }
        match event {
            EventId::Focus => {
                let new = self.heard.focused.insert(node);
                assert!(
                    new || !listens(EventId::Blur),
                    "{node:?} gets the focus twice"
                );
            }
            EventId::Blur => {
                self.heard.focused.remove(&node);
            }
            _ => {}
        }
        assert!(self.is_in_window(scene, node), "{event:?} for {node:?}");
    }

    /// Who believes to have the pointer over it, or the focus in it.
    pub fn believes(&self, focus: bool) -> Vec<NodeId> {
        let ends = if focus { EventId::Blur } else { EventId::Hover };
        let starts = if focus {
            EventId::Focus
        } else {
            EventId::Hover
        };
        let all = if focus {
            &self.heard.focused
        } else {
            &self.heard.hovered
        };
        let listens = |node: &&NodeId| {
            let events = &self.made[node].events;
            events.contains(&ends) && events.contains(&starts)
        };
        let mut all: Vec<NodeId> = all.iter().filter(listens).copied().collect();
        all.sort();
        all
    }
}

impl Host for Program {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        self.calls += 1;
        note!(self, "  {event:?} for {node:?} {data:?}");
        assert!(
            scene.is_alive(node),
            "{event:?} for {node:?}, which is gone"
        );
        self.hear(scene, node, event, data);
        if let EventData::Text(text) | EventData::Edited { text, .. } = data
            && event == EventId::Change
        {
            // Programs take most of what is typed, some of it changed.
            let new: crate::Str = match self.random.below(5) {
                0 => return false,
                1 => text.to_uppercase().into(),
                _ => text.clone(),
            };
            let slot = slot_of(PropId::Value);
            let made = self.made.get_mut(&node).expect("made");
            made.values[slot] = Value::Str(new.clone());
            scene.set(node, 0, slot as u8, Value::Str(new));
        }
        self.maybe_act(scene, 3);
        one_in(&mut self.random, 3)
    }

    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, node: NodeId, limits: Size) -> Size {
        let variant = self.made[&node].variant;
        made::arrange(variant, self, cx, limits)
    }

    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size) {
        made::draw(self.made[&node].variant, canvas, size);
    }

    fn resized(&mut self, scene: &mut Scene, node: NodeId, watcher: usize, size: Size) {
        note!(self, "  resized {node:?} {size:?} for {watcher}");
        assert!(scene.is_alive(node));
        let made = self.made.get_mut(&node).expect("made");
        let (width, height, heard) = &mut made.watchers[watcher];
        if let Some(before) = heard.replace(size) {
            let other = (before.width != size.width, before.height != size.height);
            assert!(*width && other.0 || *height && other.1, "no new size");
        }
        assert!(size.width.is_finite() && size.height.is_finite());
        self.maybe_act(scene, 8);
    }

    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]) {
        note!(self, "  items {ranges:?} of {node:?}");
        let names = self.made[&node].items.clone().expect("a list");
        let apart = ranges.windows(2).all(|two| two[0].end < two[1].start);
        assert!(apart && ranges.iter().all(|range| !range.is_empty()));
        let wanted = ranges.iter().cloned().flatten();
        let wanted: Vec<_> = wanted.map(|item| names[item as usize]).collect();
        for child in scene.children(node).collect::<Vec<_>>() {
            let (_, name) = self.made[&child].item.expect("an item");
            if !wanted.contains(&name) {
                self.remove(scene, child);
            }
        }
        for &name in &wanted {
            let children: Vec<NodeId> = scene.children(node).collect();
            let old = children
                .into_iter()
                .find(|child| self.made[child].item.is_some_and(|(_, n)| n == name));
            let child = match old {
                Some(child) => child,
                None => self.make_item(scene, node, name),
            };
            // Appending each in turn puts them in order.
            scene.insert(node, child, None);
        }
        let there = scene.children(node).count();
        assert_eq!(there, wanted.len());
        self.maybe_act(scene, 20);
    }

    fn settle(&mut self, scene: &mut Scene, now: f64) {
        note!(self, "  settle at {now}");
        self.wake = self.wake.filter(|&at| at > now);
        self.maybe_act(scene, 12);
    }

    fn mounted(&mut self, scene: &mut Scene, _: f64) {
        self.maybe_act(scene, 25);
    }

    fn wake_at(&self) -> Option<f64> {
        self.wake
    }

    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef) {
        let picture = self.images.get(&image.0).cloned();
        note!(self, "  wants {image:?}, {}", picture.is_some());
        if picture.is_some() {
            scene.set_image(image, picture);
        }
        self.maybe_act(scene, 12);
    }
}

impl Program {
    fn make_item(&mut self, scene: &mut Scene, list: NodeId, name: u32) -> NodeId {
        // The same each time it is made.
        let mut own = Random::new(name.into());
        let mut made = Made {
            kind: Some(NodeKind::Box),
            values: vec![Value::Unset; PropId::ALL.len()],
            item: Some((list, name)),
            ..Made::default()
        };
        let mut set = |prop: PropId, value: Value| made.values[slot_of(prop)] = value;
        let height = Extent::Px(4.0 + own.below(200) as f32 / 4.0);
        set(PropId::Height, Value::Extent(height));
        set(PropId::Width, Value::Extent(Extent::Fill(1.0)));
        set(PropId::Background, Value::Color(own.next() | 0xff));
        for prop in [
            PropId::Enter,
            PropId::Exit,
            PropId::Animate,
            PropId::Focusable,
        ] {
            if one_in(&mut own, 4) {
                set(prop, values::value(&mut own, prop, NodeKind::Box, false));
            }
        }
        for &event in EventId::ALL {
            if one_in(&mut own, 6) {
                made.events.push(event);
            }
        }
        self.build(scene, made)
    }
}

/// Fonts that look the same as always, but have other numbers.
fn other_fonts(random: &mut Random) -> FontDb {
    let mut fonts = crate::tests::fonts();
    for name in ["no such family", "JetBrains Mono", "mono"] {
        if one_in(random, 2) {
            let family = fonts.family(name);
            fonts.find(&TextStyle {
                family,
                weight: 100 * (1 + random.below(9)) as u16,
                ..TextStyle::default()
            });
        }
    }
    fonts
}
