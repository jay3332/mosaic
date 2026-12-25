//! One frame, from what changed to what has to be painted.

use std::cell::RefCell;

use mosaic_abi::{EventId, NodeKind};

use crate::canvas::Canvas;
use crate::node::{Content, Flags, Node, dirty};
use crate::scene::Window;
use crate::tree::View;
use crate::{EventData, Frame, Host, NodeId, Scene, Size, access, edit, input, motion};

/// How often layout may lead to changes that need layout again: items of lazy containers, sizes of layers, conditions
/// about widths. What isn't settled by then waits for the next frame.
const MOST_ROUNDS: usize = 12;

/// The same for events that lead to more events.
const MOST_TURNS: usize = 100;

/// How often a frame may find out what is under the pointer. A view that moves away when it is hovered would come and go
/// forever.
const MOST_LOOKS: usize = 3;

impl Scene {
    /// Brings everything up to date for a time in ms, and says what to paint.
    ///
    /// Call it after input, after the program changed something, and when the last frame asked for it. Times never go
    /// back; an earlier one counts as the last one, and so does one without end.
    pub fn frame(&mut self, now: f64, host: &mut dyn Host) -> Frame {
        if now > self.now && now.is_finite() {
            self.now = now;
        }
        let now = self.now;
        self.sweep();
        self.in_frame = true;
        self.deliver(host);
        motion::advance(self, now);
        edit::advance(self, now);
        if host.wake_at().is_some_and(|at| at <= now) {
            host.settle(self, now);
        }
        // Nodes that were told a size, which happens once in a frame.
        let mut told = Vec::new();
        let mut scrolls_told = false;
        let mut looks = 0;
        let mut endless = false;
        for _ in 0..MOST_TURNS {
            self.arrange(host);
            if !self.is_settled() && std::mem::replace(&mut endless, true) {
                // Something changes back and forth, like a view that is wide only while it is narrow.
                break;
            }
            if self.tell_sizes(&mut told, host, now) {
                continue;
            }
            host.mounted(self, now);
            self.deliver(host);
            if !self.is_settled() {
                continue;
            }
            if looks < MOST_LOOKS {
                looks += 1;
                input::after_layout(self);
                edit::after_layout(self);
            }
            if !scrolls_told {
                scrolls_told = true;
                self.tell_scrolls();
            }
            if self.deliver(host) {
                continue;
            }
            if self.is_settled() {
                break;
            }
        }
        for ix in told {
            self.nodes[ix].clear(Flags::TOLD);
        }
        if looks == MOST_LOOKS {
            input::keep_states(self);
        }
        motion::after_layout(self);
        self.arrange(host);
        self.draw_canvases(host);
        edit::finish(self);
        input::update_bars(self);
        let (moves, damage) = self.present();
        self.in_frame = false;
        Frame {
            moves,
            damage,
            next: self.next_frame(host),
        }
    }

    /// When something will be different without anything happening.
    fn next_frame(&self, host: &dyn Host) -> Option<f64> {
        [motion::next(self), self.next_besides_motion(host)]
            .into_iter()
            .flatten()
            .reduce(f64::min)
    }

    /// The same as [`Frame::next`], but not because something moves. For tests, whose time only passes when they say so.
    pub fn next_besides_motion(&self, host: &dyn Host) -> Option<f64> {
        let waiting = !self.is_settled()
            || !self.raised.is_empty()
            || !self.resized.is_empty()
            || !self.redraw.is_empty()
            || !self.pictures.wanted.is_empty();
        [
            waiting.then_some(self.now),
            host.wake_at(),
            input::next(self),
            edit::next(self),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min)
    }

    /// Changes the window.
    pub(crate) fn resize(&mut self, size: Size, scale: f32, insets: [f32; 4]) {
        let positive = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let new = Window {
            size: Size::new(positive(size.width), positive(size.height)),
            scale: if scale.is_finite() && scale > 0.0 {
                scale.clamp(0.1, 100.0)
            } else {
                1.0
            },
            insets: insets.map(positive),
        };
        let old = std::mem::replace(&mut self.window, new);
        if old == new {
            return;
        }
        self.window_changed = true;
        self.layers_stale = true;
        access::moved(self);
        self.damage.all();
        if old.scale != new.scale {
            // That depends on how large a pixel is.
            self.recount();
        }
        let (from, to) = (old.size.width, new.size.width);
        let window = self.sheets.window_width_matters(from, to);
        // Nodes outside of any component go by the window too.
        let component = self.sheets.self_width_matters(from, to);
        if window || component {
            self.dirty_stacks(|_, asks| {
                if (window && asks.window_width) || (component && asks.self_width) {
                    dirty::RULES
                } else {
                    0
                }
            });
        }
    }

    /// Whether everything is computed.
    pub(crate) fn is_settled(&self) -> bool {
        self.restyle.is_empty()
            && self.stale_texts.is_empty()
            && self.relayout.is_empty()
            && !self.window_changed
            && !self.layers_stale
            && !self.lazies_stale
            && !self.scroll_moved
    }

    /// Computes styles and layout until nothing changes anymore.
    pub(crate) fn arrange(&mut self, host: &mut dyn Host) {
        // Boxes changed, and what depends on them doesn't know yet.
        let mut unknown = false;
        for round in 0..=MOST_ROUNDS {
            if !unknown && self.is_settled() {
                // Pictures that the host has at hand are part of this layout.
                if self.pictures.wanted.is_empty() || round == MOST_ROUNDS {
                    return;
                }
                for image in std::mem::take(&mut self.pictures.wanted) {
                    host.image_wanted(self, image);
                }
                continue;
            }
            motion::start_exits(self);
            self.update_styles();
            motion::start_enters(self);
            self.update_paragraphs();
            let laid_out = self.update_layout(host) || unknown;
            // Sizes that nothing had before, and that nothing has yet.
            unknown = laid_out && motion::measured(self);
            if unknown {
                continue;
            }
            let scrolled = std::mem::take(&mut self.scroll_moved);
            // First, because it knows better than the end of a scroll where that has to go.
            if laid_out || self.lazies_stale {
                self.learn_heights();
            }
            if laid_out {
                self.update_scrolls();
            }
            if laid_out || scrolled || self.lazies_stale {
                self.ask_for_items(host);
            }
            // Scrolls may just have moved again.
            let scrolled = std::mem::take(&mut self.scroll_moved) || scrolled;
            if laid_out || scrolled {
                self.update_stickies();
            }
            if laid_out || scrolled || self.layers_stale {
                self.place_layers();
            }
        }
    }

    /// Computes the boxes of nodes that changed. True if there were any.
    fn update_layout(&mut self, host: &mut dyn Host) -> bool {
        if self.relayout.is_empty() && !self.window_changed {
            return false;
        }
        let mut canvases = Vec::new();
        for ix in std::mem::take(&mut self.relayout) {
            let node = &mut self.nodes[ix];
            if !node.has(Flags::LAYOUT_QUEUED.and(Flags::ATTACHED)) {
                continue;
            }
            if node.has(Flags::LAYOUT_STYLE) {
                self.layout.changed_style(ix);
            } else {
                self.layout.changed_content(ix);
            }
            if node.kind == NodeKind::Scroll {
                node.set(Flags::SCROLL_CHECK);
            }
            if node.kind == NodeKind::Canvas {
                // Its content can get another size while its box stays.
                canvases.push(ix);
            }
            node.clear(Flags::LAYOUT_QUEUED.and(Flags::LAYOUT_STYLE));
            self.update_staying(ix);
        }
        self.window_changed = false;
        let mut roots = std::mem::take(&mut self.work);
        roots.clear();
        roots.push(self.root);
        let nodes = &self.nodes;
        roots.extend(
            self.layers
                .iter()
                .filter(|&&ix| nodes[ix].has(Flags::ATTACHED)),
        );
        let ran = RefCell::default();
        let view = View {
            nodes: &self.nodes,
            fonts: &self.fonts,
            pictures: &self.pictures,
            rtl: self.rtl,
            host: Some(RefCell::new(host)),
            ran: Some(&ran),
        };
        let window = self.window.size.into();
        let moved = self.layout.update(&view, &roots, window, self.rtl);
        self.moved.clear();
        self.moved.extend_from_slice(moved);
        roots.clear();
        self.work = roots;
        let moved = std::mem::take(&mut self.moved);
        for &ix in &moved {
            self.box_changed(ix);
        }
        self.moved = moved;
        for parent in ran.into_inner() {
            for at in 0..self.nodes.children(parent).len() {
                let ix = self.nodes.children(parent)[at];
                let node = &self.nodes[ix];
                // Its box may be the one that views have that aren't placed.
                if !node.is_layer() && node.was_placed() == node.cache.is_hidden() {
                    self.box_changed(ix);
                }
            }
        }
        for ix in canvases {
            self.mark_redraw_if_resized(ix);
        }
        true
    }

    /// Makes the list of children for layout, without those that are leaving.
    fn update_staying(&mut self, ix: u32) {
        if !self.nodes[ix].has(Flags::LIST_CHANGED) {
            return;
        }
        self.nodes[ix].clear(Flags::LIST_CHANGED);
        let all = self.nodes.children(ix);
        let stays = |ix: &u32| !motion::is_out_of_layout(self, *ix);
        let staying: Vec<u32> = all.iter().copied().filter(stays).collect();
        let some_leave = staying.len() < all.len();
        let leaving = all.iter().any(|&ix| self.nodes[ix].has(Flags::LEAVING));
        self.nodes[ix].put(Flags::HAS_LEAVING, leaving);
        self.nodes[ix]
            .children
            .set_staying(some_leave.then_some(staying));
    }

    /// Layout gave a node another box.
    fn box_changed(&mut self, ix: u32) {
        self.mark_paint(ix, Flags::default());
        access::changed(self, ix);
        let kind = self.nodes[ix].kind;
        if kind == NodeKind::Scroll {
            self.nodes[ix].set(Flags::SCROLL_CHECK);
        }
        if let Some(parent) = self.nodes.parent(ix)
            && self.nodes[parent].kind == NodeKind::Scroll
        {
            self.nodes[parent].set(Flags::SCROLL_CHECK);
        }
        if kind == NodeKind::Canvas {
            self.mark_redraw_if_resized(ix);
        }
        let node = &self.nodes[ix];
        if node.has(Flags::WATCHED) || node.listens(EventId::Resize) {
            self.component_resized(ix);
        }
    }

    /// Notes that a node may have another size than the program and the conditions inside it know of.
    pub(crate) fn component_resized(&mut self, ix: u32) {
        let size: Size = self.nodes[ix].rect().size().into();
        let node = &mut self.nodes[ix];
        let before = node.own().reported;
        let new = resized_for_component(node, before, size)
            || node.listens(EventId::Resize) && node.own().sent != Some(size);
        if new && node.has(Flags::ATTACHED) && !node.has(Flags::RESIZED) {
            node.set(Flags::RESIZED);
            self.resized.push(ix);
        }
        let node = &mut self.nodes[ix];
        let before = std::mem::replace(&mut node.own().width, size.width);
        if node.has(Flags::WATCHED) && self.sheets.self_width_matters(before, size.width) {
            let mut work = vec![ix];
            while let Some(at) = work.pop() {
                let node = &self.nodes[at];
                if at != ix && node.has(Flags::WATCHED) {
                    // What is inside goes by its width.
                    continue;
                }
                if self.sheets.stack(node.stack).asks.self_width {
                    self.dirty(at, dirty::RULES);
                }
                work.extend_from_slice(self.nodes.children(at));
            }
        }
    }

    /// Tells the program about sizes that changed. Whoever has heard of another size in this frame already hears of the next
    /// one in the next frame; the first size of a node doesn't count for that. True if somebody was told something.
    fn tell_sizes(&mut self, told: &mut Vec<u32>, host: &mut dyn Host, now: f64) -> bool {
        let mut list = std::mem::take(&mut self.resized);
        let nodes = &self.nodes;
        list.retain(|&ix| nodes[ix].has(Flags::RESIZED));
        self.sort_by_tree(&mut list);
        let ids: Vec<(NodeId, Size)> = list
            .iter()
            .map(|&ix| (self.nodes.id(ix), self.nodes[ix].rect().size().into()))
            .collect();
        let mut any = false;
        let mut events = Vec::new();
        for (id, size) in ids {
            let Some(ix) = self.nodes.find(id) else {
                continue;
            };
            let node = &mut self.nodes[ix];
            node.clear(Flags::RESIZED);
            let again = node.has(Flags::TOLD);
            let (mut is_told, mut later) = (false, false);
            let (reported, sent) = (node.own().reported, node.own().sent);
            let listens = node.listens(EventId::Resize) && sent != Some(size);
            let watched = resized_for_component(node, reported, size);
            if watched {
                let heard = host.resized(self, id, size, again);
                any |= heard.told;
                later = heard.later;
                is_told = heard.told && reported.is_some();
            }
            // The program may have removed it.
            let Some(ix) = self.nodes.find(id) else {
                continue;
            };
            let node = &mut self.nodes[ix];
            if watched && !later {
                node.own().reported = Some(size);
            }
            if listens && again && sent.is_some() {
                later = true;
            } else if listens {
                node.own().sent = Some(size);
                is_told |= sent.is_some();
                events.push((id, size));
            }
            if is_told && !again {
                node.set(Flags::TOLD);
                told.push(ix);
            }
            if later && !node.has(Flags::RESIZED) {
                // It stays in the list, also for the next frame.
                node.set(Flags::RESIZED);
                self.resized.push(ix);
            }
        }
        if !any && events.is_empty() {
            return false;
        }
        for (node, size) in events {
            if let Some(ix) = self.nodes.find(node) {
                self.raise(ix, EventId::Resize, EventData::Size(size));
            }
        }
        self.deliver(host);
        host.settle(self, now);
        true
    }

    /// Sorts nodes by where they are in the tree, parents first.
    fn sort_by_tree(&mut self, list: &mut Vec<u32>) {
        if list.len() < 2 {
            return;
        }
        let mut work = vec![self.root];
        let count = list.len();
        list.clear();
        while let Some(ix) = work.pop() {
            if self.nodes[ix].has(Flags::RESIZED) {
                list.push(ix);
                if list.len() == count {
                    break;
                }
            }
            work.extend(self.nodes.children(ix).iter().rev());
        }
    }

    /// Delivers events that were raised while the program couldn't run. True if there were any.
    pub(crate) fn deliver(&mut self, host: &mut dyn Host) -> bool {
        let mut any = false;
        for _ in 0..MOST_TURNS {
            if self.raised.is_empty() {
                break;
            }
            for (node, event, data) in std::mem::take(&mut self.raised) {
                if self.there(node).is_some() {
                    host.event(self, node, event, &data);
                    any = true;
                }
            }
        }
        any
    }

    fn mark_redraw_if_resized(&mut self, ix: u32) {
        let size = self.drawing_size(ix);
        let same = matches!(&self.nodes[ix].content, Content::Canvas(d) if d.size == size);
        if !same {
            self.mark_redraw(ix);
        }
    }

    /// Size of the content box of a node.
    fn drawing_size(&self, ix: u32) -> Size {
        let node = &self.nodes[ix];
        let [top, right, bottom, left] = self.geometry().insets(&node.layout);
        let rect = node.full_rect(self.rtl);
        Size {
            width: (rect.width - left - right).max(0.0),
            height: (rect.height - top - bottom).max(0.0),
        }
    }

    /// Lets the program draw canvases that changed.
    fn draw_canvases(&mut self, host: &mut dyn Host) {
        for ix in std::mem::take(&mut self.redraw) {
            if !self.nodes[ix].has(Flags::REDRAW.and(Flags::ATTACHED)) {
                continue;
            }
            self.nodes[ix].clear(Flags::REDRAW);
            if self.nodes[ix].has(Flags::LEAVING) {
                // The program doesn't have it anymore.
                continue;
            }
            let size = self.drawing_size(ix);
            let fonts = self.fonts.get_mut();
            let mut canvas = Canvas::new(size, fonts, &mut self.pictures, self.rtl);
            host.draw(self.nodes.id(ix), &mut canvas, size);
            let drawing = canvas.finish();
            let node = &mut self.nodes[ix];
            let same = matches!(&node.content, Content::Canvas(old) if **old == drawing);
            if !same {
                node.content = Content::Canvas(Box::new(drawing));
                self.find_backdrop(ix);
                self.mark_paint(ix, Flags::REPAINT);
            }
        }
    }
}

/// Whether the component with this root view uses something of the size that is new.
fn resized_for_component(node: &mut Node, before: Option<Size>, size: Size) -> bool {
    if !node.has(Flags::WATCHED) {
        return false;
    }
    let (width, height) = node.own().used;
    before.is_none_or(|before| {
        width && before.width != size.width || height && before.height != size.height
    })
}
