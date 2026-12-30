//! Makes the tree.

use std::rc::Rc;

use mosaic_abi::{Interaction, Live, NodeKind, Role};
use mosaic_paint::IRect;

use super::meaning::{Fact, Meaning, fact, is_named_by_texts, paragraph};
use super::{AccessActions, AccessNode, AccessTree, around, text};
use crate::geometry::{Geometry, Located, When};
use crate::node::{Flags, Nodes};
use crate::place::{Place, to_px};
use crate::{Point, Rect, Scene, Str};

/// What was found out about nodes, by their indices. It stays until [`Known::forget`].
#[derive(Default)]
pub(super) struct Known {
    all: Vec<Entry>,
    /// Goes up with every tree.
    round: u32,
}

#[derive(Default, Clone)]
struct Entry {
    fact: Option<Fact>,
    /// What is written in it, if someone needed that.
    texts: Option<Str>,
    /// In which round it was forgotten last, plus one. Then everything around it was, too.
    forgotten: u32,
}

impl Known {
    /// Forgets what a node means, and what is written in the nodes around it.
    pub fn forget(&mut self, nodes: &Nodes, ix: u32) {
        let mark = self.round.wrapping_add(1);
        if let Some(entry) = self.all.get_mut(ix as usize) {
            entry.fact = None;
        }
        let mut at = Some(ix);
        while let Some(ix) = at {
            if let Some(entry) = self.all.get_mut(ix as usize) {
                if entry.forgotten == mark {
                    return;
                }
                entry.forgotten = mark;
                entry.texts = None;
            }
            at = nodes.parent(ix);
        }
    }

    fn entry(&mut self, ix: u32) -> &mut Entry {
        let ix = ix as usize;
        if self.all.len() <= ix {
            self.all.resize(ix + 1, Entry::default());
        }
        &mut self.all[ix]
    }

    pub fn fact(&mut self, scene: &Scene, ix: u32) -> &Fact {
        let entry = self.entry(ix);
        entry.fact.get_or_insert_with(|| fact(scene, ix))
    }

    /// Whether a thing in space is called what its label says, whatever is in it.
    fn is_picture(&mut self, scene: &Scene, ix: u32) -> bool {
        let meaning = &self.fact(scene, ix).meaning;
        meaning.as_ref().is_some_and(|m| m.role == Role::Image)
    }

    /// The texts in a node and the labels of its pictures, with spaces between them. What is in a layer that belongs to
    /// it, like a tooltip, isn't its name.
    pub fn texts(&mut self, scene: &Scene, ix: u32) -> Str {
        if let Some(known) = &self.entry(ix).texts {
            return known.clone();
        }
        let (mut first, mut more) = (Str::default(), String::new());
        let mut work = vec![ix];
        while let Some(at) = work.pop() {
            let node = &scene.nodes[at];
            let is_out = node.is_layer() || node.is_inert() || !is_shown(scene, at);
            if at != ix && (is_out || self.fact(scene, at).hidden) {
                continue;
            }
            let part = match node.kind {
                NodeKind::Text | NodeKind::Span => paragraph(scene, node),
                kind if matches!(kind, NodeKind::Image | NodeKind::Icon | NodeKind::SceneView)
                    || node.is_boxless() && self.is_picture(scene, at) =>
                {
                    let meaning = &self.fact(scene, at).meaning;
                    meaning.as_ref().map_or(Str::default(), |m| m.label.clone())
                }
                _ => {
                    work.extend(node.children.as_slice().iter().rev());
                    continue;
                }
            };
            if part.is_empty() {
                continue;
            }
            if first.is_empty() {
                first = part;
            } else {
                more.push(' ');
                more.push_str(&part);
            }
        }
        let all = if more.is_empty() {
            first
        } else {
            more.insert_str(0, &first);
            more.into()
        };
        self.entry(ix).texts = Some(all.clone());
        all
    }
}

/// Whether a node is there, as far as itself is concerned.
pub(super) fn is_shown(scene: &Scene, ix: u32) -> bool {
    let node = &scene.nodes[ix];
    // Spans have no box of their own.
    !node.has(Flags::LEAVING)
        && (node.kind == NodeKind::Span || scene.geometry().is_shown(ix, When::Now))
}

/// What holds for the views in a view.
#[derive(Clone, Copy)]
struct Around {
    /// Number of the item around them.
    item: usize,
    /// The label of an item around them has their texts already.
    is_labelled: bool,
    /// In front of it is a modal layer.
    is_behind: bool,
    is_in_scroll: bool,
    live: Live,
    /// The number of the item of a lazy container that they are, or are in, and how many of those there are.
    row: Option<(u32, u32)>,
    /// Where they are placed from.
    found: Located,
}

/// Items, and what is only needed while they are made.
pub(super) struct Made {
    pub items: Vec<AccessNode>,
    /// Which one in a lazy container each item is, if it is in one.
    pub rows: Vec<Option<(u32, u32)>>,
}

/// Makes the tree of a window, without what is behind the layer `modal`.
pub(super) fn tree(scene: &Scene, known: &mut Known, modal: Option<u32>) -> AccessTree {
    known.round = known.round.wrapping_add(1);
    let window = scene.window.pixels();
    let outside = Located {
        place: Place::corner(scene.grid),
        edges: window,
        inner: Place::corner(scene.grid),
        clip: window,
        m: None,
        turn: None,
        spread: None,
    };
    let mut made = Made {
        items: Vec::new(),
        rows: Vec::new(),
    };
    let mut places = vec![0; scene.nodes.slots()];
    let mut work = vec![(
        scene.root,
        Around {
            item: 0,
            is_labelled: false,
            is_behind: modal.is_some(),
            is_in_scroll: false,
            live: Live::Off,
            row: None,
            found: outside,
        },
    )];
    while let Some((ix, mut around)) = work.pop() {
        let node = &scene.nodes[ix];
        let is_root = ix == scene.root;
        if !is_shown(scene, ix) {
            continue;
        }
        let fact = known.fact(scene, ix);
        if (fact.hidden || node.is_inert()) && !is_root {
            continue;
        }
        around.live = around.live.max(fact.live);
        let meaning = fact.meaning.clone();
        if node.is_layer() {
            around.found = outside;
            around.is_labelled = false;
            around.is_in_scroll = false;
            around.row = None;
            around.is_behind = modal.is_some_and(|modal| !is_in_front(scene, ix, modal));
        }
        let geometry = scene.geometry();
        if node.kind != NodeKind::Span {
            geometry.enter(&mut around.found, ix, When::Now);
        }
        // What takes keys is there, too, such as a slider in a cell that is read as a whole.
        let takes_keys = |m: &Meaning| m.actions.has(AccessActions::FOCUS);
        let meaning =
            meaning.filter(|m| !around.is_behind && (!around.is_labelled || takes_keys(m)));
        if is_root || meaning.is_some() {
            let bounds = match node.kind {
                NodeKind::Span => span_bounds(scene, ix, &around.found),
                _ if node.is_boxless() => bounds_of_thing(scene, ix),
                _ => bounds(&geometry, &around.found, &around.found.edges),
            };
            let place = made.items.len();
            let empty;
            let m = match &meaning {
                Some(m) => m,
                None => {
                    empty = Rc::new(Meaning::default());
                    &empty
                }
            };
            let mut item = item(scene, ix, m, &around, bounds);
            let is_named = item.label.is_empty() && is_named_by_texts(m.role);
            // A row that can be pressed gets the focus, and then it is read as a whole. What is in it stays there, too.
            let is_pressed_row = m.role == Role::TableRow && m.is_control;
            if is_named || is_pressed_row && item.label.is_empty() {
                item.label = known.texts(scene, ix);
            }
            if !is_root {
                let outer = &mut made.items[around.item];
                outer.children.push(item.node);
                item.parent = Some(outer.node);
            }
            places[ix as usize] = place as u32 + 1;
            made.items.push(item);
            made.rows.push(around.row.take());
            around.item = place;
            around.is_labelled |= is_named;
        }
        if node.kind == NodeKind::Span {
            continue;
        }
        let list = node.children.as_slice();
        if list.is_empty() {
            continue;
        }
        if node.kind != NodeKind::Text {
            geometry.cut(&mut around.found, ix, When::Now);
        }
        around.is_in_scroll |= node.kind == NodeKind::Scroll;
        let rows = node.lazy();
        let mut next = 0;
        let from = work.len();
        for &child in list {
            let row = match &rows {
                Some(lazy) => lazy.number(next).map(|number| (number, lazy.count())),
                None => around.row,
            };
            next += usize::from(!scene.nodes[child].has(Flags::LEAVING));
            work.push((child, Around { row, ..around }));
        }
        work[from..].reverse();
    }
    // A picture that has something in it that can be read by itself.
    for item in &mut made.items {
        if item.role == Role::Image
            && !item.children.is_empty()
            && let Some(ix) = scene.nodes.find(item.node)
            && (scene.nodes[ix].is_thing() || scene.nodes[ix].kind == NodeKind::SceneView)
        {
            item.role = Role::Group;
        }
    }
    let mut tree = AccessTree {
        focus: scene.root(),
        items: Vec::new(),
        places,
    };
    around::number(&mut made, &tree.places);
    around::name(scene, known, &mut made.items, &tree.places);
    around::choices(&mut made.items, &tree.places);
    tree.items = made.items;
    around::focus(scene, &mut tree);
    tree
}

/// The modal layer in front, if there is one. What was removed blocks nothing, although it may still be seen.
pub(crate) fn front(scene: &Scene) -> Option<u32> {
    scene.layers_in_order().rev().find(|&ix| {
        let node = &scene.nodes[ix];
        node.layer().is_some_and(|l| l.open && l.modal) && !node.has(Flags::LEAVING)
    })
}

/// Whether a layer is `modal` itself or in front of it.
pub(crate) fn is_in_front(scene: &Scene, ix: u32, modal: u32) -> bool {
    scene
        .layers_in_order()
        .skip_while(|&at| at != modal)
        .any(|at| at == ix)
}

fn item(scene: &Scene, ix: u32, m: &Meaning, around: &Around, bounds: Rect) -> AccessNode {
    let node = &scene.nodes[ix];
    let disabled = node.is(Interaction::Disabled);
    let mut actions = if disabled {
        AccessActions::NONE
    } else {
        m.actions
    };
    if around.is_in_scroll {
        actions = actions.and(AccessActions::SCROLL_INTO_VIEW);
    }
    AccessNode {
        node: scene.nodes.id(ix),
        parent: None,
        children: Vec::new(),
        role: m.role,
        label: m.label.clone(),
        value: m.value.clone(),
        hint: m.hint.clone(),
        keys: match m.role {
            Role::MenuItem if m.keys.is_empty() => scene.keys_of_title(ix),
            _ => m.keys.clone(),
        },
        placeholder: m.placeholder.clone(),
        id: m.id.clone(),
        level: m.level,
        checked: m.checked,
        expanded: m.expanded,
        several: false,
        selected: m.selected,
        disabled,
        modal: m.modal,
        live: around.live,
        range: m.range,
        field: m.field,
        bounds,
        actions,
        labelled_by: None,
        described_by: None,
        controls: None,
        active: None,
        position: None,
        count: None,
        text: m.runs.as_ref().map(|runs| {
            let place = around.found.place;
            let (x, y) = (place.x as f32 + place.rest_x, place.y as f32 + place.rest_y);
            let at = match &around.found.m {
                Some(m) => m.apply(mosaic_paint::Point::new(x, y)),
                None => mosaic_paint::Point::new(x, y),
            };
            // What is scaled to the end of what numbers can hold is nowhere.
            let px = |v: f32| match v.is_finite() {
                true => v / scene.window.scale,
                false => 0.0,
            };
            text::text(scene, ix, runs, Point::new(px(at.x), px(at.y)))
        }),
    }
}

/// The part of a rectangle in the coordinates of a node that can be seen, in px of the window.
fn bounds(geometry: &Geometry<'_>, found: &Located, edges: &IRect) -> Rect {
    let mut r = *edges;
    if let Some(turn) = &found.turn {
        r = turn.bounds(&to_px(r)).outer();
    }
    if let Some(m) = &found.m {
        r = m.bounds(&to_px(r)).outer();
    }
    let clip = &found.clip;
    let x = |v: i32| v.clamp(clip.left, clip.right.max(clip.left)) as f32 / geometry.scale;
    let y = |v: i32| v.clamp(clip.top, clip.bottom.max(clip.top)) as f32 / geometry.scale;
    let (left, top) = (x(r.left), y(r.top));
    Rect::new(left, top, x(r.right) - left, y(r.bottom) - top)
}

/// The same for a thing in space: the box of its picture.
fn bounds_of_thing(scene: &Scene, ix: u32) -> Rect {
    let r = scene.geometry().window_rect(ix, When::Now);
    Rect::new(r.x, r.y, r.width, r.height)
}

/// The same for the letters of a span. `found` is about the text around it.
fn span_bounds(scene: &Scene, ix: u32, found: &Located) -> Rect {
    let geometry = scene.geometry();
    let nowhere = IRect::new(found.edges.left, found.edges.top, 0, 0);
    let Some(parent) = scene.nodes.parent(ix) else {
        return bounds(&geometry, found, &nowhere);
    };
    let text = &scene.nodes[parent];
    let [top, _, _, left] = geometry.insets(text);
    let start = found
        .place
        .step(left * geometry.scale, top * geometry.scale);
    let lines = geometry.span_lines(ix, start, &mut scene.fonts.borrow_mut());
    let all = lines.into_iter().reduce(|all, line| all.union(&line));
    bounds(&geometry, found, &all.unwrap_or(nowhere))
}
