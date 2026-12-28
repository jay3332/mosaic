//! Where everything would be if nothing moved.
//!
//! Layout runs with every value at its goal and without what motion adds. Then everything is put back and layout runs
//! again, so nothing of this can be seen: nobody hears of a size, and nothing is painted.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_layout::LayoutStyle;

use super::{moving, scrolls};
use crate::layer::Limits;
use crate::look::{Look, set_layout};
use crate::node::{Extra, Flags, Lift};
use crate::restyle::adjusted;
use crate::scroll::ScrollNode;
use crate::sheet::Group;
use crate::tree::View;
use crate::{Host, Point, Scene, Size};

/// How often the place of a layer may lead to another size of it.
const MOST_ROUNDS: usize = 4;

/// What was changed, to put it back.
#[derive(Default)]
struct Before {
    styles: Vec<(u32, Rc<LayoutStyle>, Option<Rc<LayoutStyle>>)>,
    looks: Vec<(u32, Rc<Look>)>,
    extras: Vec<(u32, Option<Box<Extra>>)>,
    staying: Vec<(u32, Option<Vec<u32>>)>,
    scrolls: Vec<(u32, Scrolled)>,
    stuck: Vec<(u32, Point)>,
    layers: Vec<(u32, Point, bool, Limits)>,
    closed: Vec<u32>,
    lifted: Option<(u32, Option<Lift>)>,
}

struct Scrolled {
    offset: Point,
    pull: Point,
    viewport: Size,
    content: Size,
}

impl Scrolled {
    fn of(scroll: &ScrollNode) -> Self {
        Self {
            offset: scroll.offset,
            pull: scroll.pull,
            viewport: scroll.viewport,
            content: scroll.content,
        }
    }

    fn put(self, scroll: &mut ScrollNode) {
        scroll.offset = self.offset;
        scroll.pull = self.pull;
        scroll.viewport = self.viewport;
        scroll.content = self.content;
    }
}

/// Nodes that layout has to look at. True if their style is another one, and not only what is in them.
type Changed = Vec<(u32, bool)>;

impl Scene {
    /// Calls `look` with every view where it is without motion: values at their goals, nothing coming, what is going gone
    /// already, scrolls where they come to rest, and what repeats at its start. Conditions about widths stay as they are
    /// at the moment.
    ///
    /// Call it between frames. It takes the time of two layouts if something moves. `look` may paint, which changes
    /// nothing that a person sees, and must do nothing else to the scene.
    ///
    /// What is carried is in its old place then, and nothing makes room for it.
    pub fn at_rest<R>(&mut self, host: &mut dyn Host, look: impl FnOnce(&mut Self) -> R) -> R {
        self.at_rest_with(host, |scene, _| look(scene))
    }

    /// The same for `look` that may run layouts with [`lay_out_with`](Self::lay_out_with).
    pub(crate) fn at_rest_with<R>(
        &mut self,
        host: &mut dyn Host,
        look: impl FnOnce(&mut Self, &mut dyn Host) -> R,
    ) -> R {
        if self.motion.active.is_empty() && crate::input::lifted(self).is_none() {
            return look(self, host);
        }
        let mut before = Before::default();
        let mut changed = self.stop_moving(&mut before);
        self.stop_carrying(&mut before, &mut changed);
        let mut all = Changed::new();
        for _ in 0..MOST_ROUNDS {
            self.lay_out(&changed, host);
            all.append(&mut changed);
            self.rest_scrolls(&mut before);
            self.rest_stickies(&mut before);
            changed = self.rest_layers(&mut before);
            if changed.is_empty() {
                break;
            }
        }
        all.append(&mut changed);
        let result = look(self, host);
        before.put_back(self);
        self.lay_out(&all, host);
        result
    }

    /// Gives every view its values at rest. Layout has to run after that for the nodes that this returns.
    fn stop_moving(&mut self, before: &mut Before) -> Changed {
        let mut changed = Changed::new();
        for at in 0..self.motion.active.len() {
            let ix = self.motion.active[at];
            if !self.nodes[ix].has(Flags::ATTACHED) {
                continue;
            }
            if self.nodes[ix].has(Flags::LEAVING) {
                self.leave_out(ix, before, &mut changed);
                let unseen = Extra {
                    opacity: 0.0,
                    ..Extra::default()
                };
                let was = self.nodes[ix].own().extra.replace(Box::new(unseen));
                before.extras.push((ix, was));
                continue;
            }
            let Some(moving) = moving(self, ix) else {
                continue;
            };
            let node = &self.nodes[ix];
            let (mut style, mut look) = (None, None);
            for (prop, goal) in moving.tracks.iter().map(super::values::Track::goal) {
                match Group::of(prop) {
                    Group::Layout => {
                        let style = style.get_or_insert_with(|| (**node.base_layout()).clone());
                        set_layout(style, prop, goal);
                    }
                    Group::Look => look
                        .get_or_insert_with(|| (*node.look).clone())
                        .set(prop, goal),
                    _ => {}
                }
            }
            let mut extra = Extra::default();
            if let Some(going) = moving.going.as_ref().filter(|going| going.repeats()) {
                going.add_to(&mut extra, self.now, node.is_rtl(), true);
            }
            let room = node.room();
            let extra = (extra != Extra::default()).then(|| Box::new(extra));
            if extra.is_some() || node.extra().is_some() {
                let was = std::mem::replace(&mut self.nodes[ix].own().extra, extra);
                before.extras.push((ix, was));
            }
            if let Some(style) = style {
                self.use_style(ix, Rc::new(style), before);
                changed.push((ix, true));
            } else if self.nodes[ix].room() != room {
                changed.push((ix, true));
            }
            if let Some(look) = look {
                let was = std::mem::replace(&mut self.nodes[ix].look, Rc::new(look));
                before.looks.push((ix, was));
            }
        }
        self.close_what_goes(before);
        changed
    }

    /// Puts what is carried back into its old place.
    fn stop_carrying(&mut self, before: &mut Before, changed: &mut Changed) {
        let Some(ix) = crate::input::lifted(self) else {
            return;
        };
        for (ix, style) in crate::input::styles_without(self) {
            self.use_style(ix, style, before);
            changed.push((ix, true));
        }
        for list in crate::input::changed_lists(self) {
            self.keep_all(list, before, changed);
        }
        let lift = self.nodes[ix].lift().cloned();
        before.lifted = Some((ix, lift));
        self.nodes[ix].set_lift(None);
    }

    /// Runs layout with other children in some nodes, calls `look`, and puts everything back.
    pub(crate) fn lay_out_with<R>(
        &mut self,
        lists: Vec<(u32, Vec<u32>)>,
        host: &mut dyn Host,
        look: impl FnOnce(&Self) -> R,
    ) -> R {
        let changed: Changed = lists.iter().map(|(ix, _)| (*ix, false)).collect();
        let replaced = lists.into_iter().map(|(ix, children)| {
            let was = self.nodes[ix].children.replace_staying(Some(children));
            (ix, was)
        });
        let replaced: Vec<_> = replaced.collect();
        self.lay_out(&changed, host);
        let result = look(self);
        for (ix, was) in replaced {
            self.nodes[ix].children.set_staying(was);
        }
        self.lay_out(&changed, host);
        result
    }

    /// Closes the layers that are on their way out. They aren't painted with what they are in, so those in something that
    /// leaves are looked for, too.
    fn close_what_goes(&mut self, before: &mut Before) {
        for at in 0..self.layers.len() {
            let ix = self.layers[at];
            let is_there = self.nodes[ix].has(Flags::ATTACHED);
            let closes = || moving(self, ix).is_some_and(|moving| moving.exit.is_some());
            if !is_there || !(self.nodes[ix].has(Flags::LEAVING) || closes()) {
                continue;
            }
            if let Some(layer) = self.nodes[ix].layer_mut().filter(|layer| layer.open) {
                layer.open = false;
                before.closed.push(ix);
            }
        }
    }

    /// Lets layout go on without the leaving children around a node that leaves.
    fn leave_out(&mut self, ix: u32, before: &mut Before, changed: &mut Changed) {
        if let Some(parent) = self.nodes.parent(ix) {
            self.keep_all(parent, before, changed);
        }
    }

    /// Lets layout work with all children of a node that don't leave, and nothing else.
    fn keep_all(&mut self, parent: u32, before: &mut Before, changed: &mut Changed) {
        if before.staying.iter().any(|(known, _)| *known == parent) {
            return;
        }
        let stays = |ix: &u32| !self.nodes[*ix].has(Flags::LEAVING);
        let staying = self.nodes.children(parent).iter().copied().filter(stays);
        let staying = Some(staying.collect());
        let was = self.nodes[parent].children.replace_staying(staying);
        before.staying.push((parent, was));
        changed.push((parent, false));
    }

    /// Gives a node another style for layout, with what the scene adds to it.
    fn use_style(&mut self, ix: u32, base: Rc<LayoutStyle>, before: &mut Before) {
        let node = &self.nodes[ix];
        let pads = node.lazy().map_or((0.0, 0.0), |lazy| lazy.pads);
        let layer = node
            .layer()
            .map(|layer| (layer.limits, layer.is_in_window()));
        let had_base = node.own.as_ref().and_then(|own| own.base.clone());
        let style = Rc::new(adjusted(&base, pads, layer));
        let was = std::mem::replace(&mut self.nodes[ix].layout, style);
        if had_base.is_some() {
            self.nodes[ix].own().base = Some(base);
        }
        before.styles.push((ix, was, had_base));
    }

    /// Runs layout for nodes that changed, and tells nobody.
    fn lay_out(&mut self, changed: &[(u32, bool)], host: &mut dyn Host) {
        if changed.is_empty() {
            return;
        }
        for &(ix, has_style) in changed {
            match has_style {
                true => self.layout.changed_style(ix),
                false => self.layout.changed_content(ix),
            }
        }
        let mut roots = vec![self.root];
        let layers = self.layers.iter();
        roots.extend(layers.filter(|&&ix| self.nodes[ix].has(Flags::ATTACHED)));
        let view = View {
            nodes: &self.nodes,
            fonts: &self.fonts,
            pictures: &self.pictures,
            host: Some(RefCell::new(host)),
            ran: None,
        };
        let window = self.window.size.into();
        self.layout.update(&view, &roots, window, self.rtl);
    }

    fn rest_scrolls(&mut self, before: &mut Before) {
        for at in 0..self.scrolls.len() {
            let ix = self.scrolls[at];
            if !self.nodes[ix].has(Flags::ATTACHED) {
                continue;
            }
            let (viewport, content) = self.scroll_sizes(ix);
            let (axis, rtl) = (self.nodes[ix].layout.axis, self.nodes[ix].is_rtl());
            let Some(scroll) = self.nodes[ix].scroll_mut() else {
                continue;
            };
            match before.scrolls.iter().find(|(known, _)| *known == ix) {
                // What moves counts from where it is.
                Some((_, was)) => scroll.offset = was.offset,
                None => before.scrolls.push((ix, Scrolled::of(scroll))),
            }
            (scroll.viewport, scroll.content) = (viewport, content);
            let aim = scrolls::aim(self, ix);
            if let Some(scroll) = self.nodes[ix].scroll_mut() {
                scroll.pull = Point::default();
                scroll.offset = match scroll.sticks && scroll.at_end {
                    true => scroll.end(axis, rtl),
                    false => scroll.clamped(aim, rtl),
                };
            }
        }
    }

    fn rest_stickies(&mut self, before: &mut Before) {
        for at in 0..self.stickies.len() {
            let ix = self.stickies[at];
            if !self.nodes[ix].has(Flags::ATTACHED) {
                continue;
            }
            let (shift, was) = (self.stuck_by(ix), self.nodes[ix].stuck());
            if shift != was {
                before.stuck.push((ix, was));
                self.nodes[ix].own().stuck = shift;
            }
        }
    }

    /// Puts open layers where they belong. Gives those whose size depends on that and may be another one now.
    fn rest_layers(&mut self, before: &mut Before) -> Changed {
        let mut changed = Changed::new();
        for at in 0..self.layers.len() {
            let ix = self.layers[at];
            let node = &self.nodes[ix];
            let Some(layer) = node.layer().filter(|layer| layer.open) else {
                continue;
            };
            if !node.has(Flags::ATTACHED) {
                continue;
            }
            let was = (layer.at, layer.flipped, layer.limits);
            let Some(new) = self.layer_place(ix).filter(|new| *new != was) else {
                continue;
            };
            before.layers.push((ix, was.0, was.1, was.2));
            let base = self.nodes[ix].base_layout().clone();
            if let Some(layer) = self.nodes[ix].layer_mut() {
                (layer.at, layer.flipped, layer.limits) = new;
            }
            if new.2 != was.2 {
                self.use_style(ix, base, before);
                changed.push((ix, true));
            }
        }
        changed
    }
}

impl Before {
    /// Layout has to run after that. What was changed more than once gets its first value last.
    fn put_back(self, scene: &mut Scene) {
        if let Some((ix, lift)) = self.lifted {
            scene.nodes[ix].set_lift(lift);
        }
        for (ix, at, flipped, limits) in self.layers.into_iter().rev() {
            if let Some(layer) = scene.nodes[ix].layer_mut() {
                (layer.at, layer.flipped, layer.limits) = (at, flipped, limits);
            }
        }
        for ix in self.closed {
            if let Some(layer) = scene.nodes[ix].layer_mut() {
                layer.open = true;
            }
        }
        for (ix, stuck) in self.stuck.into_iter().rev() {
            scene.nodes[ix].own().stuck = stuck;
        }
        for (ix, was) in self.scrolls {
            if let Some(scroll) = scene.nodes[ix].scroll_mut() {
                was.put(scroll);
            }
        }
        for (ix, was) in self.staying {
            scene.nodes[ix].children.set_staying(was);
        }
        for (ix, was) in self.extras {
            scene.nodes[ix].own().extra = was;
        }
        for (ix, was) in self.looks {
            scene.nodes[ix].look = was;
        }
        for (ix, layout, base) in self.styles.into_iter().rev() {
            let node = &mut scene.nodes[ix];
            node.layout = layout;
            if let Some(own) = &mut node.own {
                own.base = base;
            }
        }
    }
}
