//! Everything that scrolls: wheels, fingers, keys, and views that have to be seen.

use mosaic_abi::{Axis, EventId, NodeKind, PropId, Tristate};
use mosaic_layout::Rect;
use mosaic_paint::Rect as PxRect;

use super::hit::Path;
use super::{minus, plus};
use crate::geometry::When;
use crate::{EventData, Host, Key, Modifiers, NamedKey, NodeId, Point, Scene, Value, edit, motion};

/// How far an arrow key scrolls, in px.
const LINE: f32 = 40.0;

/// A scroll that can move by less than this is at its end.
const LEAST: f32 = 0.5;

/// How much of a movement beyond the end can be seen at first. The further, the less.
const GIVES: f32 = 0.55;

/// How far a scroll is pulled when a finger is this far beyond its end.
fn pull_for(beyond: f32, view: f32) -> f32 {
    if view <= 0.0 {
        return 0.0;
    }
    let part = 1.0 - 1.0 / (beyond.abs() * GIVES / view + 1.0);
    part * view * beyond.signum()
}

/// The other way round.
fn beyond_for(pull: f32, view: f32) -> f32 {
    if view <= 0.0 {
        return 0.0;
    }
    let part = (pull.abs() / view).min(0.99);
    (1.0 / (1.0 - part) - 1.0) * view / GIVES * pull.signum()
}

/// Only the part of a movement along the axis along which it is longer.
fn along(by: Point) -> Point {
    match by.x.abs() > by.y.abs() {
        true => Point::new(by.x, 0.0),
        false => Point::new(0.0, by.y),
    }
}

impl Scene {
    pub(super) fn wheel(
        &mut self,
        time: f64,
        position: Point,
        delta: Point,
        precise: bool,
        modifiers: Modifiers,
        host: &mut dyn Host,
    ) -> bool {
        self.input.pointer = position;
        self.look_elsewhere();
        if self.input.hover.at.is_some_and(|at| at != position) {
            self.input.hover.at = Some(position);
            self.update_hover(time);
            self.deliver(host);
        }
        let path = self.path_at(position);
        let off = self.is_path_off(&path);
        // Such a wheel has only one direction. This is how people scroll sideways with it.
        let sideways = modifiers.shift && !precise && delta.x == 0.0;
        for &id in path.chain() {
            let Some(ix) = self.there(id) else { continue };
            let by = match (sideways, self.nodes[ix].is_rtl()) {
                (false, _) => delta,
                (true, false) => Point::new(delta.y, 0.0),
                (true, true) => Point::new(-delta.y, 0.0),
            };
            if !off && self.nodes[ix].listens(EventId::Wheel) {
                let data = EventData::Wheel {
                    delta: self.movement(ix, Point::default(), delta),
                    modifiers,
                };
                host.event(self, id, EventId::Wheel, &data);
                return true;
            }
            if !off && self.nodes[ix].listens(EventId::WheelZoom) {
                let has_key = modifiers.control || modifiers.meta;
                let zooms = match self.value(ix, PropId::WheelZooms) {
                    Value::Enum(case) => Tristate::from_u8(case),
                    _ => None,
                };
                if zooms == Some(Tristate::On) || has_key && zooms == Some(Tristate::Off) {
                    // Two fingers that come together on a trackpad are such a wheel with small steps.
                    let share = if precise && modifiers.control {
                        0.02
                    } else {
                        0.002
                    };
                    let times = (-delta.y * share).clamp(-2.0, 2.0).exp2();
                    host.event(self, id, EventId::WheelZoom, &EventData::Zoom(times));
                    return true;
                }
            }
            if self.is_text_input(ix) && edit::can_scroll(self, ix, by) {
                motion::hold(self, ix);
                return edit::scroll_by(self, ix, by);
            }
            if self.nodes[ix].scroll().is_none() {
                continue;
            }
            if precise {
                if self.can_scroll(ix, along(by)) {
                    motion::push(self, ix, by);
                    return true;
                }
            } else if self.can_go_on(ix, along(by)) {
                self.glide_by(ix, by);
                return true;
            }
        }
        false
    }

    /// Whether a view is a `Scroll` that can move in this direction from where it is.
    pub(super) fn can_scroll(&self, ix: u32, by: Point) -> bool {
        let from = self.nodes[ix].scroll().map(|scroll| scroll.offset);
        from.is_some_and(|from| self.can_scroll_from(ix, from, by))
    }

    /// Whether somebody wants to know that a finger pulls this scroll beyond its start, which moving in this direction does.
    pub(super) fn can_pull(&self, ix: u32, by: Point) -> bool {
        let node = &self.nodes[ix];
        node.listens(EventId::Pull)
            && by.y < 0.0
            && node.layout.axis != Axis::Horizontal
            && node.scroll().is_some_and(|scroll| scroll.offset.y <= 0.0)
    }

    /// Tells how far a scroll is pulled beyond its start, if somebody wants to know. A finger that was taken away has pulled it by nothing.
    fn tell_pull(&mut self, ix: u32, counts: bool, let_go: bool) {
        let node = &self.nodes[ix];
        if !node.listens(EventId::Pull) {
            return;
        }
        let distance = node
            .scroll()
            .filter(|_| counts)
            .map_or(0.0, |scroll| (-scroll.pull.y).max(0.0));
        self.raise(ix, EventId::Pull, EventData::Pull { distance, let_go });
    }

    /// The same from where it will be when it doesn't move anymore.
    fn can_go_on(&self, ix: u32, by: Point) -> bool {
        self.can_scroll_from(ix, motion::aim(self, ix), by)
    }

    fn can_scroll_from(&self, ix: u32, from: Point, by: Point) -> bool {
        let Some(scroll) = self.nodes[ix].scroll() else {
            return false;
        };
        let step = |by: f32| if by == 0.0 { 0.0 } else { by.signum() * LEAST };
        let least = Point::new(from.x + step(by.x), from.y + step(by.y));
        by != Point::default() && scroll.clamped(least, self.nodes[ix].is_rtl()) == least
    }

    fn glide_by(&mut self, ix: u32, by: Point) {
        self.glide_to(ix, plus(motion::aim(self, ix), by));
    }

    fn glide_to(&mut self, ix: u32, to: Point) {
        let rtl = self.nodes[ix].is_rtl();
        let to = self.nodes[ix]
            .scroll()
            .map(|scroll| scroll.clamped(to, rtl));
        if let Some(to) = to.filter(|&to| to != motion::aim(self, ix)) {
            motion::glide(self, ix, to);
        }
    }

    // Fingers.

    /// Stops what moves under a finger. True if something did visibly.
    pub(super) fn hold_scrolls(&mut self, path: &Path) -> bool {
        let mut moved = false;
        for &id in &path.all {
            if let Some(ix) = self.there(id) {
                moved |= motion::hold(self, ix);
            }
        }
        moved
    }

    /// Scrolls by a distance, and pulls the scroll beyond its end by some of what is left of that. The result is what is
    /// left.
    pub(super) fn scroll_with_finger(&mut self, ix: u32, by: Point) -> Point {
        let rtl = self.nodes[ix].is_rtl();
        let Some(scroll) = self.nodes[ix].scroll() else {
            return Point::default();
        };
        let (view, content) = (scroll.viewport, scroll.content);
        let want = plus(scroll.offset, by);
        let to = scroll.clamped(want, rtl);
        let mut beyond = minus(want, to);
        if content.width <= view.width {
            beyond.x = 0.0;
        }
        // Whoever wants to know that it is pulled wants that of a short list too, and where nothing else moves.
        let is_heard = beyond.y < 0.0 && self.nodes[ix].listens(EventId::Pull);
        if content.height <= view.height && !is_heard {
            beyond.y = 0.0;
        }
        let was = self.nodes[ix].scroll().map(|scroll| scroll.pull.y);
        self.drop_wish(ix);
        self.set_offset(ix, to);
        if !self.reduced_motion || is_heard {
            let pull = Point {
                x: pull_for(beyond.x, view.width),
                y: pull_for(beyond.y, view.height),
            };
            self.set_pull(ix, pull);
        } else {
            self.set_pull(ix, Point::default());
        }
        let is = self.nodes[ix].scroll().map(|scroll| scroll.pull.y);
        if was != is {
            self.tell_pull(ix, true, false);
        }
        beyond
    }

    /// How far a finger would be beyond the end of a scroll that is pulled as far as this one.
    pub(super) fn pulled_beyond(&self, ix: u32) -> Point {
        self.nodes[ix].scroll().map_or(Point::default(), |scroll| {
            let (pull, view) = (scroll.pull, scroll.viewport);
            Point {
                x: beyond_for(pull.x, view.width),
                y: beyond_for(pull.y, view.height),
            }
        })
    }

    /// The last finger has let go, or was taken away. `velocity` is that of the offset.
    pub(super) fn let_scroll_go(&mut self, ix: u32, velocity: Point, is_cancelled: bool) {
        let Some(scroll) = self.nodes[ix].scroll() else {
            // What is inside a text field goes on in the same way.
            return motion::fling(self, ix, velocity);
        };
        let is_pulled = scroll.pull.y < 0.0;
        let side = |v: f32, view: f32, content: f32| if content > view { v } else { 0.0 };
        let velocity = Point {
            x: side(velocity.x, scroll.viewport.width, scroll.content.width),
            y: side(velocity.y, scroll.viewport.height, scroll.content.height),
        };
        if is_pulled {
            self.tell_pull(ix, !is_cancelled, true);
        }
        motion::fling(self, ix, velocity);
    }

    // Keys.

    /// Scrolls what is around the focus, or else the first scroll inside of the view that has it. If nothing has it, or
    /// only a layer because nothing in there can, it is what was pressed last, or else the first scroll there is.
    pub(super) fn scroll_by_key(&mut self, key: &Key) -> bool {
        let front = self.front_layer().unwrap_or(self.root);
        let around = |ix: u32| self.layer_of(ix) == self.layer_of(front);
        let focused = self.focused_ix().filter(|&ix| !self.nodes[ix].is_layer());
        let from = match focused {
            Some(ix) => Some(ix),
            None => self
                .input
                .last
                .and_then(|last| self.there(last.view?))
                .filter(|&ix| around(ix)),
        };
        let found = from.and_then(|ix| {
            self.chain(ix)
                .find_map(|ix| Some((ix, self.step_for(ix, key)?)))
        });
        let found = match found {
            None => self.first_scroll_for(focused.unwrap_or(front), key),
            found => found,
        };
        match found {
            Some((ix, by)) => {
                self.glide_by(ix, by);
                true
            }
            None => false,
        }
    }

    /// The first scroll in a view, a layer or the window that a key can move. Layers inside of it don't count.
    fn first_scroll_for(&self, from: u32, key: &Key) -> Option<(u32, Point)> {
        let candidates = self.scrolls.iter().copied();
        let mut work: Vec<u32> = candidates
            .filter(|&ix| self.there(self.nodes.id(ix)).is_some())
            .filter(|&ix| self.layer_of(ix) == self.layer_of(from) && self.contains(from, ix))
            .filter(|&ix| !self.around(ix).any(|at| self.is_inert(at)))
            .filter(|&ix| {
                self.geometry().is_there(ix, When::Now) && self.step_for(ix, key).is_some()
            })
            .collect();
        // Mostly there is only one.
        if work.len() > 1 {
            work = self.in_tree_order(from, &work);
        }
        let first = *work.first()?;
        Some((first, self.step_for(first, key)?))
    }

    /// How far a key moves a scroll, if it can still go that way.
    fn step_for(&self, ix: u32, key: &Key) -> Option<Point> {
        let node = &self.nodes[ix];
        let scroll = node.scroll()?;
        let axis = node.layout.axis;
        let sideways = axis == Axis::Horizontal;
        let (along_y, by) = match key.named {
            NamedKey::Up => (true, -LINE),
            NamedKey::Down => (true, LINE),
            NamedKey::Left => (false, -LINE),
            NamedKey::Right => (false, LINE),
            named => {
                let view = if sideways {
                    scroll.viewport.width
                } else {
                    scroll.viewport.height
                };
                // A little of what was seen before stays.
                let page = (view - LINE).max(view / 2.0);
                let by = match named {
                    NamedKey::PageUp => -page,
                    NamedKey::Space if key.modifiers.shift => -page,
                    NamedKey::PageDown | NamedKey::Space => page,
                    NamedKey::Home => -f32::MAX,
                    NamedKey::End => f32::MAX,
                    _ => return None,
                };
                let back = sideways && self.nodes[ix].is_rtl();
                (!sideways, if back { -by } else { by })
            }
        };
        if axis != Axis::Both && along_y == sideways {
            return None;
        }
        let by = match along_y {
            true => Point::new(0.0, by),
            false => Point::new(by, 0.0),
        };
        self.can_go_on(ix, by).then_some(by)
    }

    /// Whether something around a view can scroll up or down, so that a finger there may mean that.
    #[cfg(feature = "space")]
    pub(crate) fn is_in_scroll(&self, ix: u32) -> bool {
        let mut around = std::iter::successors(self.nodes.parent(ix), |&at| self.nodes.parent(at));
        let (up, down) = (Point::new(0.0, -1.0), Point::new(0.0, 1.0));
        around.any(|at| {
            self.nodes[at].kind == NodeKind::Scroll
                && (self.can_scroll_from(at, Point::default(), down) || self.can_scroll(at, up))
        })
    }

    // Seeing what has the focus.

    /// Scrolls everything around a view as little as needed to see all of it, or its top start corner if it is too large.
    pub(super) fn reveal(&mut self, view: u32) {
        let ix = self.box_of(view);
        let Some(part) = self.own_rect(view) else {
            return;
        };
        // How far scrolls on the way will have moved it.
        let mut moved = Point::default();
        let mut at = ix;
        while !self.nodes[at].is_layer()
            && let Some(parent) = self.nodes.parent(at)
        {
            at = parent;
            if self.nodes[at].kind != NodeKind::Scroll {
                continue;
            }
            let Some(to) = self.offset_to_see(at, ix, &part, moved) else {
                return;
            };
            self.glide_to(at, to);
            let left = minus(self.offset_shown(at), motion::aim(self, at));
            moved = plus(moved, left);
        }
    }

    /// How far a scroll is scrolled on the screen.
    fn offset_shown(&self, ix: u32) -> Point {
        let s = self.window.scale;
        let pixels = self.nodes[ix].scroll().map(|scroll| scroll.pixels(s));
        pixels.map_or(Point::default(), |(x, y)| {
            Point::new(x as f32 / s, y as f32 / s)
        })
    }

    /// Where a scroll has to go so that a part of a view inside it can be seen. That view will be `moved` further than now.
    fn offset_to_see(&self, scroll: u32, view: u32, part: &PxRect, moved: Point) -> Option<Point> {
        let geometry = self.geometry();
        let from = geometry.window_of(view, When::Now);
        let to = geometry.window_of(scroll, When::Now).invert()?;
        let r: PxRect = to.then_inner(&from).bounds(part);
        let node = &self.nodes[scroll];
        let state = node.scroll()?;
        let s = self.window.scale;
        let [top, _, _, left] = geometry.borders(node).map(|v| v / s);
        let now = self.offset_shown(scroll);
        let aim = motion::aim(self, scroll);
        let r = Rect {
            x: r.left - left + now.x + moved.x,
            y: r.top - top + now.y + moved.y,
            width: r.right - r.left,
            height: r.bottom - r.top,
        };
        let covered = self.covered_at_top(scroll, view);
        let room = (state.viewport.height - covered).max(0.0);
        Some(Point {
            x: least_move(aim.x, state.viewport.width, r.x, r.width, node.is_rtl()),
            y: least_move(aim.y + covered, room, r.y, r.height, false) - covered,
        })
    }
}

/// The offset closest to `offset` at which something is visible: all of it, or where it starts if it is too large.
/// `reversed` is for things that start at their far end.
pub(crate) fn least_move(offset: f32, view: f32, from: f32, size: f32, reversed: bool) -> f32 {
    let to = from + size;
    if size > view + 0.01 {
        let start = if reversed { to } else { from };
        let seen = (offset..=offset + view).contains(&start);
        return match (seen, reversed) {
            (true, _) => offset,
            (false, true) => to - view,
            (false, false) => from,
        };
    }
    // Less than what rounding does isn't worth moving for.
    if from < offset - 0.01 {
        from
    } else if to > offset + view + 0.01 {
        to - view
    } else {
        offset
    }
}

impl Scene {
    /// A view has to be seen after the next layout.
    pub(super) fn reveal_later(&mut self, ix: u32) {
        let id: NodeId = self.nodes.id(ix);
        self.input.focus.reveal = Some(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulling_and_its_inverse_agree() {
        for beyond in [-900.0, -40.0, 0.0, 3.0, 250.0, 2000.0f32] {
            let pull = pull_for(beyond, 400.0);
            assert!(pull.abs() <= beyond.abs() * GIVES + 0.001 && pull.abs() < 400.0);
            let back = beyond_for(pull, 400.0);
            assert!(
                (back - beyond).abs() < 0.1 + beyond.abs() * 0.001,
                "{beyond} {back}"
            );
        }
        assert_eq!(pull_for(10.0, 0.0), 0.0);
    }

    #[test]
    fn scrolls_as_little_as_needed() {
        // Visible already, below, above.
        assert_eq!(least_move(100.0, 200.0, 150.0, 50.0, false), 100.0);
        assert_eq!(least_move(100.0, 200.0, 280.0, 50.0, false), 130.0);
        assert_eq!(least_move(100.0, 200.0, 80.0, 50.0, false), 80.0);
        // Too large: its start counts, and that may be visible.
        assert_eq!(least_move(100.0, 200.0, 50.0, 300.0, false), 50.0);
        assert_eq!(least_move(100.0, 200.0, 150.0, 300.0, false), 100.0);
        assert_eq!(least_move(-700.0, 200.0, -500.0, 300.0, true), -400.0);
        // Exactly as large as the view.
        assert_eq!(least_move(0.0, 200.0, 10.0, 200.0, false), 10.0);
    }
}
