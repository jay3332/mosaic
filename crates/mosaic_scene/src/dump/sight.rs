//! Which views there are to see.

use std::ops::Range;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_layout::Rect;
use mosaic_paint::IRect;

use crate::access::{front, is_in_front, paragraph};
use crate::geometry::{Geometry, Located, When};
use crate::look::{Look, whole, yes};
use crate::node::{Content, Flags, Node};
use crate::place::to_px;
use crate::sheet::Group;
use crate::{AccessTree, Scene, Value};

/// Parts of the size of a font that letters take up above and below the line they stand on.
const ABOVE: f32 = 0.78;
const BELOW: f32 = 0.22;

/// How much of what is behind it a view may let through to count as covering it.
pub(crate) const NEARLY: f32 = 0.9;

/// One view that can be seen, or could be after scrolling.
pub(super) struct Seen {
    pub ix: u32,
    /// The number of the view around it. Its own for the root and for layers.
    pub parent: usize,
    /// The number after the last view inside it.
    pub end: usize,
    pub found: Located,
    /// How opaque it is, together with everything around it.
    pub opacity: f32,
    /// It, or something around it, is disabled.
    pub is_off: bool,
    /// It, or something around it, isn't there for assistive technology.
    pub is_hidden: bool,
    /// It, or something around it, appears, goes or moves.
    pub is_moving: bool,
    /// Turned, by something other than multiples of 90 degrees.
    pub is_tilted: bool,
    /// Something is written in it.
    pub has_words: bool,
    pub control: Option<Control>,
    /// Where it paints something, itself or with what is inside, in px from its corner. Nothing if it doesn't.
    pub ink: Option<Rect>,
    /// Lines of its text in `Sight::lines`.
    pub lines: Range<usize>,
}

/// How people use a view.
#[derive(Clone, Copy)]
pub(super) struct Control {
    /// It can be pressed or typed into, or changed step by step.
    pub is_used: bool,
    /// It can have the keyboard focus.
    pub takes_keys: bool,
    /// Tab doesn't go there.
    pub is_skipped: bool,
}

/// All that there is to see, except what is behind a modal layer.
pub(super) struct Sight<'a> {
    pub scene: &'a Scene,
    /// What assistive technology sees.
    pub tree: AccessTree,
    /// Views before those inside them, and otherwise in the order they are painted.
    pub all: Vec<Seen>,
    /// Boxes around the letters of each line of each text, in px from the corner of its view.
    pub lines: Vec<Rect>,
    /// The numbers of drawings that aren't painted, because nobody computes their colors.
    unseen: Vec<usize>,
}

impl<'a> Sight<'a> {
    pub fn new(scene: &'a Scene) -> Self {
        let mut sight = Self {
            scene,
            tree: scene.access_tree(),
            all: Vec::new(),
            lines: Vec::new(),
            unseen: Vec::new(),
        };
        let modal = front(scene);
        if modal.is_none() {
            sight.enter(scene.root);
        }
        for ix in scene.layers_in_order() {
            if modal.is_none_or(|modal| is_in_front(scene, ix, modal)) {
                sight.enter(ix);
            }
        }
        sight.measure();
        let is_unseen = |n: &usize| {
            let content = &sight.node(*n).content;
            matches!(content, Content::Canvas(drawing) if drawing.is_unseen())
        };
        sight.unseen = (0..sight.all.len()).filter(is_unseen).collect();
        sight
    }

    /// Whether the colors in an area are unknown, given in pixels of the window: in front of a view or behind it is a drawing that nobody
    /// computes, and nothing hides that.
    pub fn is_unknown(&self, n: usize, area: &IRect) -> bool {
        self.unseen.iter().any(|&at| {
            let is_there = !self
                .visible_box(at, &self.own_box(at))
                .intersect(area)
                .is_empty();
            let hides = |between: usize| {
                let own = self.own_box(between);
                self.covers(between) && self.visible_box(between, &own).contains(area)
            };
            is_there && !(at + 1..=n).any(hides)
        })
    }

    pub fn node(&self, n: usize) -> &'a Node {
        &self.scene.nodes[self.all[n].ix]
    }

    pub fn geometry(&self) -> Geometry<'a> {
        self.scene.geometry()
    }

    /// The numbers of the views directly in another one.
    pub fn children(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        let mut at = n + 1;
        let end = self.all[n].end;
        std::iter::from_fn(move || {
            let child = (at < end).then_some(at)?;
            at = self.all[child].end;
            Some(child)
        })
    }

    /// The numbers of the views around another one, from the inside out.
    pub fn around(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(n), |&at| {
            let parent = self.all[at].parent;
            (parent != at).then_some(parent)
        })
        .skip(1)
    }

    /// The same, but not only up to the layer it is in. Events go there too.
    pub fn all_around(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(n), |&at| {
            let parent = self.all[at].parent;
            if parent != at {
                return Some(parent);
            }
            let owner = self.scene.nodes.parent(self.all[at].ix)?;
            self.all.iter().position(|seen| seen.ix == owner)
        })
        .skip(1)
    }

    /// The number of the root of the window or the layer that a view is in.
    pub fn outermost(&self, n: usize) -> usize {
        self.around(n).last().unwrap_or(n)
    }

    /// A box in px from the corner of a view, in pixels of the window, also what is cut off.
    pub fn whole_box(&self, n: usize, r: &Rect) -> IRect {
        let found = &self.all[n].found;
        let s = self.scene.window.scale;
        let mut r = found
            .place
            .edges(r.x * s, r.y * s, r.right() * s, r.bottom() * s);
        for m in [&found.turn, &found.m].into_iter().flatten() {
            r = m.bounds(&to_px(r)).outer();
        }
        r
    }

    /// The part of it that can be seen.
    pub fn visible_box(&self, n: usize, r: &Rect) -> IRect {
        self.whole_box(n, r).intersect(&self.all[n].found.clip)
    }

    /// The box of a view, from its own corner.
    pub fn own_box(&self, n: usize) -> Rect {
        let r = self.node(n).rect();
        Rect::new(0.0, 0.0, r.width, r.height)
    }

    /// Whether nothing painted before a view can be seen through its background.
    pub fn covers(&self, n: usize) -> bool {
        let look = &self.node(n).look;
        look.backdrop_blur > 0.0 || covered_by(look) * self.all[n].opacity >= NEARLY
    }

    /// Adds a layer or the root and what is inside.
    fn enter(&mut self, root: u32) {
        let scene = self.scene;
        let geometry = scene.geometry();
        let Some(found) = geometry.locate(root, When::Now, scene.window.pixels()) else {
            return;
        };
        // What a layer is written in can be disabled or hidden. It can't be moving, because then it isn't there.
        let mut around = scene.nodes.parent(root);
        let (mut is_off, mut is_hidden) = (false, false);
        while let Some(ix) = around {
            is_off |= is_off_itself(&scene.nodes[ix]);
            is_hidden |= is_hidden_itself(scene, ix);
            around = scene.nodes.parent(ix);
        }
        /// A view to look at next, or one whose inside is done.
        enum Step {
            Enter(u32, usize),
            Leave(usize),
        }
        let base = self.all.len();
        let mut work = vec![Step::Enter(root, base)];
        while let Some(step) = work.pop() {
            let (ix, parent) = match step {
                Step::Enter(ix, parent) => (ix, parent),
                Step::Leave(n) => {
                    self.all[n].end = self.all.len();
                    continue;
                }
            };
            let node = &scene.nodes[ix];
            let pose = geometry.pose(ix, When::Now);
            if !geometry.is_shown(ix, When::Now)
                || node.kind == NodeKind::Span
                || node.has(Flags::LEAVING)
                || pose.opacity <= 0.0
            {
                continue;
            }
            let n = self.all.len();
            let mut seen = Seen {
                ix,
                parent,
                end: n + 1,
                found,
                opacity: pose.opacity,
                is_off: is_off || is_off_itself(node),
                is_hidden: is_hidden || is_hidden_itself(scene, ix),
                is_moving: node.extra().is_some(),
                is_tilted: pose.rotate % 90.0 != 0.0,
                has_words: false,
                control: None,
                ink: None,
                lines: 0..0,
            };
            if n > base {
                let outer = &self.all[parent];
                seen.found = outer.found;
                geometry.cut(&mut seen.found, outer.ix, When::Now);
                geometry.enter(&mut seen.found, ix, When::Now);
                seen.opacity *= outer.opacity;
                seen.is_off |= outer.is_off;
                seen.is_hidden |= outer.is_hidden;
                seen.is_moving |= outer.is_moving;
                seen.is_tilted |= outer.is_tilted;
            }
            if !seen.is_off {
                seen.control = control(scene, ix);
            }
            seen.lines = self.write_lines(node);
            seen.has_words = !seen.lines.is_empty();
            self.all.push(seen);
            work.push(Step::Leave(n));
            if node.kind == NodeKind::Text {
                continue;
            }
            let from = work.len();
            let children = node.children.as_slice().iter();
            let children = children.filter(|&&child| !scene.nodes[child].is_layer());
            work.extend(children.map(|&child| Step::Enter(child, n)));
            if node.has(Flags::HAS_Z) {
                work[from..].sort_by_key(|step| match step {
                    Step::Enter(ix, _) => scene.nodes[*ix].look.z,
                    Step::Leave(_) => 0,
                });
            }
            work[from..].reverse();
        }
    }

    /// Notes where the letters of a text are.
    fn write_lines(&mut self, node: &Node) -> Range<usize> {
        let from = self.lines.len();
        let geometry = self.scene.geometry();
        let [top, right, bottom, left] = geometry.insets(node);
        let r = node.rect();
        let width = r.width - left - right;
        let (block, x, y, within) = match &node.content {
            Content::Text(text) if !paragraph(self.scene, node).is_empty() => {
                let inside = Rect::new(left, top, width, r.height - top - bottom);
                let cut = text.overflow == mosaic_abi::Overflow::Clip;
                (&text.block, left, top, cut.then_some(inside))
            }
            Content::Input(field) if !field.text().is_empty() || !field.placeholder.is_empty() => {
                let height = r.height - top - bottom;
                let offset = field.offset(width.max(0.0), height.max(0.0));
                let own = Rect::new(0.0, 0.0, r.width, r.height);
                (&field.block, left - offset.x, top - offset.y, Some(own))
            }
            _ => return from..from,
        };
        block.settle(&mut self.scene.fonts.borrow_mut(), width);
        let paragraph = block.paragraph.borrow();
        for line in 0..paragraph.lines().len() {
            let mut all: Option<Rect> = None;
            for run in paragraph.runs(line) {
                let (start, width) = run.ink;
                if width <= 0.0 {
                    continue;
                }
                let above = run.y - run.size * ABOVE;
                let own = Rect::new(x + start, y + above, width, run.size * (ABOVE + BELOW));
                all = Some(all.map_or(own, |all| union(&all, &own)));
            }
            let all = match (&within, all) {
                (Some(within), Some(all)) => intersect(&all, within),
                (_, all) => all,
            };
            self.lines.extend(all);
        }
        from..self.lines.len()
    }

    /// Finds out where views paint something, and which have something written in them.
    fn measure(&mut self) {
        for n in (0..self.all.len()).rev() {
            let own = self.own_ink(n);
            let node = self.node(n);
            let bounds = self.own_box(n);
            let seen = &mut self.all[n];
            let mut ink = match (own, seen.ink) {
                (Some(a), Some(b)) => Some(union(&a, &b)),
                (a, b) => a.or(b),
            };
            if node.clips()
                && let Some(inside) = ink
            {
                ink = intersect(&inside, &bounds);
            }
            seen.ink = ink;
            let (parent, has_words) = (seen.parent, seen.has_words);
            if parent == n {
                continue;
            }
            let r = node.rect();
            let outer = &mut self.all[parent];
            outer.has_words |= has_words;
            if let Some(ink) = ink {
                let moved = Rect::new(ink.x + r.x, ink.y + r.y, ink.width, ink.height);
                outer.ink = Some(outer.ink.map_or(moved, |all| union(&all, &moved)));
            }
        }
    }

    /// Where a view paints something itself.
    fn own_ink(&self, n: usize) -> Option<Rect> {
        let node = self.node(n);
        let own = self.own_box(n);
        let is_solid = match &node.content {
            Content::Image(_) | Content::Icon(_) | Content::Canvas(_) | Content::Input(_) => true,
            Content::Space(_) => true,
            _ => node.kind == NodeKind::Platform || self.is_painted(n),
        };
        if is_solid {
            return Some(own);
        }
        let lines = &self.lines[self.all[n].lines.clone()];
        lines.iter().copied().reduce(|a, b| union(&a, &b))
    }

    /// Whether a view has a background or a border.
    pub fn is_painted(&self, n: usize) -> bool {
        !self.node(n).look.background.is_clear() || self.has_border(n)
    }

    /// Whether there is a line on a side of a view.
    pub fn has_border(&self, n: usize) -> bool {
        let node = self.node(n);
        let b = &node.layout.border;
        node.look.has_border([b.top, b.end, b.bottom, b.start])
    }
}

fn is_hidden_itself(scene: &Scene, ix: u32) -> bool {
    scene.nodes[ix].is_inert() || yes(&scene.value(ix, PropId::Hidden))
}

fn is_off_itself(node: &Node) -> bool {
    node.has(Flags::OWN_DISABLED) || node.is_inert()
}

/// How opaque the background of a view is where it is the least.
pub(crate) fn covered_by(look: &Look) -> f32 {
    if look.backdrop_blur > 0.0 {
        return 1.0;
    }
    match &look.background {
        crate::Fill::Color(color) => (color & 0xff) as f32 / 255.0,
        crate::Fill::Paint(paint) => cover(paint),
    }
}

/// How opaque a paint is where it is the least.
pub(crate) fn cover(paint: &crate::Paint) -> f32 {
    let least = |stops: &[crate::Stop]| {
        let all = stops.iter().map(|stop| (stop.color & 0xff) as f32 / 255.0);
        all.reduce(f32::min).unwrap_or(0.0)
    };
    match paint {
        crate::Paint::Solid(color) => (color & 0xff) as f32 / 255.0,
        crate::Paint::Linear { stops, .. }
        | crate::Paint::Radial { stops, .. }
        | crate::Paint::Conic { stops, .. } => least(stops),
        crate::Paint::Picture(_) => 1.0,
        crate::Paint::Layers(all) => all.iter().map(cover).fold(0.0, f32::max),
    }
}

/// How people use a view, if they do.
fn control(scene: &Scene, ix: u32) -> Option<Control> {
    let node = &scene.nodes[ix];
    let (mut is_link, mut focusable, mut is_skipped, mut is_left_out) =
        (false, false, false, false);
    scene.each_value(ix, Group::Meaning, |prop, value| match prop {
        PropId::Href => is_link = matches!(value, Value::Str(to) if !to.is_empty()),
        PropId::Focusable => {
            focusable = yes(value);
            is_left_out = !focusable;
        }
        PropId::TabIndex => is_skipped = whole(value) < 0,
        _ => {}
    });
    let is_pressed = node.listens(EventId::Click) || is_link || node.kind == NodeKind::TextInput;
    let has_steps = node.listens(EventId::Increment) || node.listens(EventId::Decrement);
    let control = Control {
        is_used: is_pressed || has_steps,
        takes_keys: is_pressed || focusable,
        is_skipped: is_skipped || is_left_out,
    };
    (control.is_used || control.takes_keys).then_some(control)
}

/// The smallest box around two.
pub(super) fn union(a: &Rect, b: &Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    let (right, bottom) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
    Rect::new(x, y, right - x, bottom - y)
}

/// What is in both of two boxes, if anything is.
pub(super) fn intersect(a: &Rect, b: &Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (right, bottom) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
}

impl Seen {
    /// Whether people can use it now.
    pub fn is_used(&self) -> bool {
        self.control.is_some_and(|control| control.is_used)
    }

    pub fn takes_keys(&self) -> bool {
        self.control.is_some_and(|control| control.takes_keys)
    }
}
