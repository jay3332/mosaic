//! One frame, from what changed to what has to be painted.

use std::cell::RefCell;

use mosaic_abi::{EventId, NodeKind};

use crate::canvas::Canvas;
use crate::node::{Content, Flags, Watcher, dirty};
use crate::scene::Window;
use crate::space::{Step, waits_for_picture};
use crate::tree::View;
use crate::{EventData, Frame, Host, Scene, Size, access, edit, input, motion};

/// How often layout may lead to changes that need layout again: items of lazy containers, sizes of layers, conditions
/// about widths. What isn't settled by then waits for the next frame.
const MOST_ROUNDS: usize = 12;

/// The same for events that lead to more events.
const MOST_TURNS: usize = 100;

/// How often a frame may find out what is under the pointer. A view that moves away when it is hovered would come and go
/// forever.
const MOST_LOOKS: usize = 3;

/// While a picture of a scene in space is painted beside the program, a frame looks so many ms later whether it is finished.
const UNTIL_FETCH: f64 = 8.0;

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
        self.in_space(Step::Play);
        edit::advance(self, now);
        if host.wake_at().is_some_and(|at| at <= now) {
            host.settle(self, now);
        }
        self.settle(host);
        motion::after_layout(self);
        self.arrange(host);
        input::land(self);
        self.draw_canvases(host);
        if self.in_space(Step::Place) {
            // Layers go with the pins that they are attached to, and others can be under the pointer.
            self.layers_stale |= !self.layers.is_empty();
            self.arrange(host);
            input::places_changed(self);
        }
        self.want_larger(host);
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

    /// Lays out what has changed, and lets the program and the focus react to it, until nothing changes anymore.
    fn settle(&mut self, host: &mut dyn Host) {
        let now = self.now;
        let mut scrolls_told = false;
        let mut looks = 0;
        let mut endless = false;
        for _ in 0..MOST_TURNS {
            self.arrange(host);
            if !self.is_settled() && std::mem::replace(&mut endless, true) {
                // Something changes back and forth, like a view that is wide only while it is narrow.
                break;
            }
            if self.tell_sizes(host, now) {
                continue;
            }
            if self.in_space(Step::Tell) {
                self.deliver(host);
                host.settle(self, now);
                continue;
            }
            host.mounted(self, now);
            self.deliver(host);
            if !self.is_settled() {
                continue;
            }
            if looks < MOST_LOOKS {
                looks += 1;
                input::after_layout(self, host);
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
        for ix in std::mem::take(&mut self.told) {
            if let Some(own) = &mut self.nodes[ix].own {
                let watchers = own.watchers.iter_mut().chain(&mut own.listener);
                watchers.for_each(|watcher| watcher.told = false);
            }
        }
        if looks == MOST_LOOKS {
            input::keep_states(self);
        }
        self.end_wishes();
    }

    /// Does what a frame does before it paints, for a key that comes before the next frame but after a turn that moves the
    /// focus. `time` is that of the key, if it is known: what begins to move now begins then.
    pub(crate) fn settle_early(&mut self, time: Option<f64>, host: &mut dyn Host) {
        if let Some(time) = time.filter(|time| time.is_finite()) {
            self.now = self.now.max(time);
        }
        self.in_frame = true;
        self.deliver(host);
        self.settle(host);
        self.in_frame = false;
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
        let fetches = waits_for_picture(self).then_some(self.now + UNTIL_FETCH);
        [
            fetches,
            self.is_behind().then_some(self.now),
            host.wake_at(),
            input::next(self),
            edit::next(self),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min)
    }

    /// Whether something was changed that the last frame doesn't have yet.
    pub fn is_behind(&self) -> bool {
        !self.is_settled()
            || !self.raised.is_empty()
            || !self.changed.is_empty()
            || self.news_of_typing().is_some()
            || !self.unsure.is_empty()
            || !self.resized.is_empty()
            || !self.redraw.is_empty()
            || !self.pictures.wanted.is_empty()
            || self.has_scroll_news()
    }

    /// When something happens only because nobody does anything: a hint appears, a press has been a long one, or scroll bars go away.
    pub fn next_for_pointer(&self) -> Option<f64> {
        input::next(self)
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
        if old.insets != new.insets {
            self.adjust_layout(self.root);
        }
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
            && self.scrolls_ahead.is_empty()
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
            self.sort_layers();
            motion::start_enters(self);
            self.update_paragraphs();
            self.note_passed();
            let ahead = std::mem::take(&mut self.scrolls_ahead);
            let laid_out = self.update_layout(host) || unknown;
            for &ix in &ahead {
                self.nodes[ix].set(Flags::SCROLL_CHECK);
            }
            // Sizes that nothing had before, and that nothing has yet.
            unknown = laid_out && motion::measured(self);
            if unknown {
                continue;
            }
            let scrolled = std::mem::take(&mut self.scroll_moved) || !ahead.is_empty();
            // First, because it knows better than the end of a scroll where that has to go.
            if laid_out || self.lazies_stale {
                self.learn_heights();
            }
            if laid_out || scrolled {
                self.update_scrolls();
                self.follow_wishes();
            }
            if laid_out || scrolled || self.lazies_stale {
                self.ask_for_items(host);
            }
            // Scrolls may just have moved again.
            let scrolled = std::mem::take(&mut self.scroll_moved) || scrolled;
            if laid_out || scrolled {
                input::places_moved(self);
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
        let held = self.find_held();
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
            if matches!(node.kind, NodeKind::Canvas | NodeKind::SceneView) {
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
        self.pins_to_lay_out(&mut roots);
        let ran = RefCell::default();
        let view = View {
            nodes: &self.nodes,
            fonts: &self.fonts,
            pictures: &self.pictures,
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
        self.keep_held(held);
        true
    }

    /// Makes the list of children for layout: without those that are leaving or carried, and with room for one that would
    /// come here.
    pub(crate) fn update_staying(&mut self, ix: u32) {
        if !self.nodes[ix].has(Flags::LIST_CHANGED) {
            return;
        }
        self.nodes[ix].clear(Flags::LIST_CHANGED);
        let all = self.nodes.children(ix);
        let carried = input::out_of_layout(self);
        let stays = |ix: &u32| !motion::is_out_of_layout(self, *ix) && carried != Some(*ix);
        let mut staying: Vec<u32> = all.iter().copied().filter(stays).collect();
        let mut some_leave = staying.len() < all.len();
        if let Some((room, before)) = input::room_in(self, ix) {
            let at = before.and_then(|before| staying.iter().position(|&ix| ix == before));
            staying.insert(at.unwrap_or(staying.len()), room);
            some_leave = true;
        }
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
        if matches!(kind, NodeKind::Canvas | NodeKind::SceneView) {
            self.mark_redraw_if_resized(ix);
        }
        if self.nodes[ix].is_pin() {
            self.replace_pins(ix);
        }
        let node = &self.nodes[ix];
        let is_watched = node
            .own
            .as_ref()
            .is_some_and(|own| !own.watchers.is_empty());
        if is_watched || node.listens(EventId::Resize) {
            self.component_resized(ix);
        }
    }

    /// Notes that a node may have another size than the program and the conditions inside it know of.
    pub(crate) fn component_resized(&mut self, ix: u32) {
        let size: Size = self.nodes[ix].rect().size().into();
        let node = &mut self.nodes[ix];
        let listens = node.listens(EventId::Resize);
        let own = node.own();
        let has_news = |watcher: &Watcher| watcher.has_news(size);
        let new = own.watchers.iter().any(has_news)
            || listens && own.listener.as_ref().is_none_or(has_news);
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

    /// Tells those about a new size that watch it, except who heard about one in this frame already. The first size doesn't
    /// count for that. True if someone was told something.
    fn tell_sizes(&mut self, host: &mut dyn Host, now: f64) -> bool {
        let mut list = std::mem::take(&mut self.resized);
        list.retain(|&ix| self.nodes[ix].has(Flags::RESIZED));
        self.sort_by_tree(&mut list);
        let (mut watchers, mut listeners) = (Vec::new(), Vec::new());
        for ix in list {
            let id = self.nodes.id(ix);
            let node = &mut self.nodes[ix];
            let size: Size = node.rect().size().into();
            let listens = node.listens(EventId::Resize);
            let own = node.own();
            for (number, watcher) in own.watchers.iter_mut().enumerate() {
                if watcher.hears(size) {
                    watchers.push((id, number, size));
                }
            }
            if listens {
                let listener = own.listener.get_or_insert(Watcher::new(true, true));
                if listener.hears(size) {
                    listeners.push((id, size));
                }
            }
            let mut all = own.watchers.iter().chain(&own.listener);
            if all.clone().any(|watcher| watcher.told) {
                self.told.push(ix);
            }
            if all.any(|watcher| watcher.has_news(size)) {
                // They hear about it in the next frame.
                self.resized.push(ix);
            } else {
                node.clear(Flags::RESIZED);
            }
        }
        if watchers.is_empty() && listeners.is_empty() {
            return false;
        }
        for (node, watcher, size) in watchers {
            if self.nodes.find(node).is_some() {
                host.resized(self, node, watcher, size);
            }
        }
        for (node, size) in listeners {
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
            let typing = self.tell_typing();
            if self.raised.is_empty() && self.changed.is_empty() && typing.is_none() {
                edit::after_told(self);
                if self.raised.is_empty() {
                    break;
                }
            }
            if let Some(is_typing) = typing {
                host.typing_changed(self, is_typing);
                any = true;
            }
            for node in std::mem::take(&mut self.changed) {
                if self.there(node).is_some() {
                    host.state_changed(self, node);
                    any = true;
                }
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
        if self.in_space(Step::Resized(ix)) {
            return;
        }
        let size = self.drawing_size(ix);
        let same = matches!(&self.nodes[ix].content, Content::Canvas(d) if d.size == size);
        if !same {
            self.mark_redraw(ix);
        }
    }

    /// Size of the content box of a node.
    pub(crate) fn drawing_size(&self, ix: u32) -> Size {
        let node = &self.nodes[ix];
        let [top, right, bottom, left] = self.geometry().insets(node);
        let rect = node.full_rect();
        Size {
            width: (rect.width - left - right).max(0.0),
            height: (rect.height - top - bottom).max(0.0),
        }
    }

    /// Lets the program draw canvases that changed, and paints scenes in space.
    fn draw_canvases(&mut self, host: &mut dyn Host) {
        self.in_space(Step::Fetch);
        for ix in std::mem::take(&mut self.redraw) {
            if !self.nodes[ix].has(Flags::REDRAW.and(Flags::ATTACHED)) {
                continue;
            }
            self.nodes[ix].clear(Flags::REDRAW);
            if self.nodes[ix].has(Flags::LEAVING) {
                // The program doesn't have it anymore.
                continue;
            }
            if self.in_space(Step::Paint(ix)) {
                continue;
            }
            let size = self.drawing_size(ix);
            let rtl = self.nodes[ix].is_rtl();
            let mut canvas = Canvas::new(size, &self.fonts, &mut self.pictures, rtl);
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
        // Pictures that the host has at hand are in this frame. Otherwise a drawing with a new one for each frame would never show any.
        for image in std::mem::take(&mut self.pictures.wanted) {
            host.image_wanted(self, image);
        }
    }
}
