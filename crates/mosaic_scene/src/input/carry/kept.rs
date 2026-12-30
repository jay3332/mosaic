//! What is *kept*: it was picked up by a key, a click on a grip or assistive technology, and no button is held. Keys take it from
//! place to place.
//!
//! They go through the places of the resting layout. The item is shown where the room for it is, which isn't known before
//! the next layout, so [`Scene::follow`] comes back to it then.

use mosaic_layout::Rect;

use super::{Fit, Over, Places, Rest, Wanted, nearest, room_of};
use crate::geometry::{Geometry, When};
use crate::{Host, Key, Modifiers, NamedKey, NodeId, Point, PointerKind, Scene, access};

/// Where a key goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::input) enum Step {
    Up,
    Down,
    Left,
    Right,
    NextTarget,
    TargetBefore,
    First,
    Last,
}

/// A place by where it stands in [`Rest`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct At {
    target: usize,
    fit: usize,
    /// Nothing if it goes onto the target as a whole.
    place: Option<usize>,
}

impl Step {
    fn of(key: &Key) -> Option<Self> {
        let mods = key.modifiers;
        if mods.control || mods.meta {
            return None;
        }
        Some(match key.named {
            NamedKey::Up => Self::Up,
            NamedKey::Down => Self::Down,
            NamedKey::Left => Self::Left,
            NamedKey::Right => Self::Right,
            NamedKey::Tab if mods.shift => Self::TargetBefore,
            NamedKey::Tab => Self::NextTarget,
            NamedKey::Home => Self::First,
            NamedKey::End => Self::Last,
            _ => return None,
        })
    }
}

impl Scene {
    pub(in crate::input) fn is_kept(&self) -> bool {
        let carry = self.input.carrying.now.as_ref();
        self.is_carrying() && carry.is_some_and(|carry| carry.is_kept)
    }

    // Picking up.

    /// Alt with an arrow: picks up the view around the focus that can be carried, and takes it one step on.
    pub(in crate::input) fn pick_up_by_key(&mut self, key: &Key) -> bool {
        let mods = key.modifiers;
        if !mods.alt || mods.control || mods.meta || mods.shift {
            return false;
        }
        let step = match key.named {
            NamedKey::Up => Step::Up,
            NamedKey::Down => Step::Down,
            _ => return false,
        };
        let Some(ix) = self.focused_ix().filter(|&ix| !self.is_off(ix)) else {
            return false;
        };
        let Some(from) = self.chain(ix).find(|&ix| self.nodes[ix].carried() != 0) else {
            return false;
        };
        self.want_kept(self.nodes.id(from), None, Some(step));
        true
    }

    /// Presses a control with a key or by assistive technology, and picks up what it is a grip for.
    pub(in crate::input) fn press_without_pointer(
        &mut self,
        ix: u32,
        kind: PointerKind,
        modifiers: Modifiers,
        host: &mut dyn Host,
    ) {
        // Its own handler can close the layer that it is in.
        let picked = self.picked_by(ix, true).map(|ix| self.nodes.id(ix));
        if self.can_click(ix) {
            self.click_without_pointer(ix, kind, modifiers, host);
        }
        if let Some(from) = picked {
            self.want_kept(from, None, None);
        }
    }

    /// Picks up a view at the end of the turn, without a button that is held.
    pub(in crate::input) fn want_kept(
        &mut self,
        from: NodeId,
        start: Option<Point>,
        step: Option<Step>,
    ) {
        self.input.carrying.wanted = Some(Wanted {
            from,
            start,
            pointer: None,
            is_kept: true,
            is_held: false,
            step,
        });
    }

    /// It starts where it is, wherever the pointer is.
    pub(super) fn begin_kept(&mut self, step: Option<Step>, host: &mut dyn Host) {
        let home = self.with_rest(|scene, rest| scene.home_in(rest, host));
        if let Some(carry) = &mut self.input.carrying.now {
            carry.chosen = home;
        }
        match step {
            Some(step) => self.take_step(step, host),
            None => self.say_place(),
        }
    }

    // On the way.

    /// What keys do while something is kept. They are for nothing else then.
    pub(in crate::input) fn key_for_kept(&mut self, key: &Key, host: &mut dyn Host) {
        match key.named {
            NamedKey::Escape => self.let_carried_go(false),
            NamedKey::Enter | NamedKey::Space => {
                // The key that has picked it up may still be down.
                if !key.repeated {
                    self.let_carried_go(true);
                }
            }
            _ => {
                let Some(step) = Step::of(key) else { return };
                if !self.in_frame && !self.is_settled() {
                    // What the last key has asked for: other items of a lazy column.
                    self.settle_early(None, host);
                }
                self.take_step(step, host);
            }
        }
    }

    fn take_step(&mut self, step: Step, host: &mut dyn Host) {
        let is_stale = (self.input.carrying.now.as_ref()).is_some_and(|carry| carry.is_stale);
        if is_stale && self.is_settled() {
            self.look_for_places(host);
        }
        let next = self.with_rest(|scene, rest| scene.place_after(rest, step, host));
        let Some(carry) = &mut self.input.carrying.now else {
            return;
        };
        if next.is_some() {
            carry.chosen = next;
            carry.reveals = true;
            self.say_place();
        }
    }

    /// Calls a function with the resting layout. Nothing changes that on the way, but the program may be asked.
    fn with_rest<T>(&mut self, f: impl FnOnce(&mut Self, &Rest) -> Option<T>) -> Option<T> {
        let rest = self.input.carrying.now.as_mut()?.rest.take()?;
        let result = f(self, &rest);
        if let Some(carry) = &mut self.input.carrying.now {
            carry.rest.get_or_insert(rest);
        }
        result
    }

    /// The targets that keys can go to, each with the handler that would take it, from first to last.
    fn open_targets(&mut self, rest: &Rest, host: &mut dyn Host) -> Vec<(usize, usize)> {
        let Some(from) = self.carried() else {
            return Vec::new();
        };
        let modal = self.front_modal();
        let mut open = Vec::new();
        for (at, target) in rest.targets.iter().enumerate() {
            let Some(ix) = self.there(target.view) else {
                continue;
            };
            if !self.is_reachable(ix, modal) {
                continue;
            }
            if let Some(fit) = self.fit_of(target, from, host) {
                open.push((at, fit));
            }
        }
        open
    }

    /// The place where it is.
    fn home_in(&mut self, rest: &Rest, host: &mut dyn Host) -> Option<Over> {
        let open = self.open_targets(rest, host);
        let mut homes = open.iter().rev().filter_map(|&(target, fit)| {
            let home = rest.targets[target].fits[fit].places.as_ref()?.home?;
            Some(At {
                target,
                fit,
                place: Some(home),
            })
        });
        let home = homes.next().map(|at| self.over_at(rest, at));
        home.or_else(|| {
            let whole = open.iter().rev().map(|&(target, fit)| At {
                target,
                fit,
                place: None,
            });
            let mut whole = whole.filter(|at| places_of(rest, *at).is_none());
            whole.find_map(|at| Some(self.over_at(rest, at)).filter(|over| over.is_home))
        })
    }

    fn over_at(&self, rest: &Rest, at: At) -> Over {
        let target = &rest.targets[at.target];
        self.over(target.view, &target.fits[at.fit], at.place.unwrap_or(0))
    }

    /// Looks for a place that was chosen, as long as its target takes it.
    pub(super) fn chosen_in(
        &mut self,
        rest: &Rest,
        chosen: &Over,
        host: &mut dyn Host,
    ) -> Option<Over> {
        let at = self.find_over(rest, chosen)?;
        let is_open = |(target, fit): &(usize, usize)| (*target, *fit) == (at.target, at.fit);
        if !self.open_targets(rest, host).iter().any(is_open) {
            return None;
        }
        let over = self.over_at(rest, at);
        if let Some(carry) = &mut self.input.carrying.now {
            carry.chosen = Some(over.clone());
        }
        Some(over)
    }

    fn find_over(&self, rest: &Rest, over: &Over) -> Option<At> {
        let target = (rest.targets.iter()).position(|target| target.view == over.target)?;
        let mut fits = rest.targets[target].fits.iter();
        let fit = fits.position(|fit| fit.handler == over.handler)?;
        let places = rest.targets[target].fits[fit].places.as_ref();
        let place = places.map(|places| {
            // Without a view behind it, it is the last one.
            let next = over
                .spot
                .as_ref()
                .and_then(|spot| spot.before.and(spot.next));
            let Some(next) = next else {
                return places.corners.len().saturating_sub(1);
            };
            let mut items = places.items.items.iter();
            let found = items.position(|(item, _)| *item == next);
            // That item is gone.
            found.unwrap_or_else(|| self.nearest_to_item(places))
        });
        Some(At { target, fit, place })
    }

    /// Where a step goes to from the place where it is now.
    fn place_after(&mut self, rest: &Rest, step: Step, host: &mut dyn Host) -> Option<Over> {
        let open = self.open_targets(rest, host);
        let carry = self.input.carrying.now.as_ref()?;
        let over = carry.chosen.as_ref().or(carry.over.as_ref());
        let now = over.and_then(|over| self.find_over(rest, over));
        let now = now.filter(|now| open.contains(&(now.target, now.fit)));
        let to = match now {
            Some(now) => self.step_from(rest, &open, now, step)?,
            // It isn't over any target, so each key goes to the nearest one.
            None => {
                let from = self.corner_of_item(false);
                let away = |&(target, _): &(usize, usize)| {
                    let r = &rest.targets[target].whole;
                    let x = from.x.min(r.x + r.width).max(r.x);
                    let y = from.y.min(r.y + r.height).max(r.y);
                    (from.x - x).hypot(from.y - y)
                };
                let targets = open.iter().copied();
                let nearest = targets.min_by(|a, b| away(a).total_cmp(&away(b)))?;
                at_nearest(rest, nearest, from)
            }
        };
        Some(self.over_at(rest, to))
    }

    fn step_from(&self, rest: &Rest, open: &[(usize, usize)], now: At, step: Step) -> Option<At> {
        let places = places_of(rest, now);
        let list = places.and_then(|places| self.nodes.find(places.items.list));
        let rtl = list.is_some_and(|ix| self.nodes[ix].is_rtl());
        let corner = places
            .zip(now.place)
            .and_then(|(places, at)| places.corners.get(at).copied());
        let corner = corner.filter(|corner| corner.x.is_finite());
        let corner = corner.unwrap_or_else(|| self.corner_of_item(rtl));
        let inside = (places.zip(now.place))
            .and_then(|(places, at)| step_in_list(&places.corners, at, step, rtl));
        if inside.is_some() {
            return Some(At {
                place: inside,
                ..now
            });
        }
        let next = match step {
            Step::First | Step::Last => None,
            Step::NextTarget | Step::TargetBefore => {
                let at = open.iter().position(|(target, _)| *target == now.target)?;
                let by = if step == Step::NextTarget {
                    1
                } else {
                    open.len() - 1
                };
                Some(open[(at + by) % open.len()])
            }
            _ => {
                let from = &rest.targets[now.target].whole;
                let others = open.iter().filter(|(target, _)| *target != now.target);
                let ahead = others
                    .filter_map(|&to| Some((way_to(from, &rest.targets[to.0].whole, step)?, to)));
                ahead.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, to)| to)
            }
        };
        next.filter(|(target, _)| *target != now.target)
            .map(|next| at_nearest(rest, next, corner))
    }

    // Where it is shown.

    /// Where the corner of the item belongs for the place that it is over, as of the last layout.
    pub(super) fn place_shown(&self) -> Option<Point> {
        let carry = self.input.carrying.now.as_ref()?;
        let over = carry.over.as_ref()?;
        let item = self.nodes.find(carry.item)?;
        let size = self.nodes[item].rect().size();
        let Some(spot) = &over.spot else {
            if over.is_home {
                let geometry = Geometry {
                    still: item,
                    ..self.geometry()
                };
                let r = geometry.window_rect(item, When::Now);
                return Some(Point::new(r.x, r.y));
            }
            // In the middle of what takes it as a whole.
            let r = (self.geometry()).window_rect(self.nodes.find(over.target)?, When::Now);
            return Some(Point::new(
                r.x + (r.width - size.width) / 2.0,
                r.y + (r.height - size.height) / 2.0,
            ));
        };
        let room = room_of(self, spot.list)?;
        let r = self.geometry().window_rect(room, When::Now);
        let list = self.nodes.find(spot.list)?;
        let x = match self.nodes[list].is_rtl() {
            true => r.x + r.width - size.width,
            false => r.x,
        };
        Some(Point::new(x, r.y))
    }

    /// Scrolls the place that keys have chosen into sight.
    pub(super) fn reveal_place(&mut self) {
        let Some(carry) = &self.input.carrying.now else {
            return;
        };
        if !carry.reveals || carry.chosen.is_none() || !self.in_frame || !self.is_settled() {
            return;
        }
        let Some(over) = &carry.over else { return };
        let ix = match &over.spot {
            Some(spot) => room_of(self, spot.list),
            None => self.nodes.find(over.target),
        };
        if let Some(ix) = ix {
            self.reveal(ix);
        }
    }

    /// Somebody scrolls. The place that keys have chosen may go out of sight now.
    pub(in crate::input) fn look_elsewhere(&mut self) {
        if let Some(carry) = &mut self.input.carrying.now {
            carry.reveals = false;
        }
    }

    // What is said.

    /// Tells assistive technology where it would go: "Offline maps, In progress, 3/5".
    fn say_place(&mut self) {
        if let Some(words) = self.words_for_place() {
            self.say(words.into(), true);
        }
    }

    fn words_for_place(&self) -> Option<String> {
        let carry = self.input.carrying.now.as_ref()?;
        let over = carry.chosen.as_ref()?;
        let rest = carry.rest.as_ref()?;
        let names = [carry.from, over.target].map(|view| {
            let ix = self.nodes.find(view);
            ix.map_or_else(String::new, |ix| access::name_of(self, ix).to_string())
        });
        let number = self
            .find_over(rest, over)
            .and_then(|at| self.number_of(places_of(rest, at)?, at.place?));
        let number = number.map(|(number, of)| format!("{number}/{of}"));
        let words = names.into_iter().chain(number);
        let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
        Some(words.join(", "))
    }

    /// Which place it is, from 1, and how many there are, also between items of a lazy container that don't exist.
    fn number_of(&self, places: &Places, place: usize) -> Option<(u32, u32)> {
        let list = self.nodes.find(places.items.list)?;
        let Some(lazy) = self.nodes[list].lazy() else {
            return Some((place as u32 + 1, places.corners.len() as u32));
        };
        let item = self.input.carrying.now.as_ref()?.item;
        let away = self.number_around(list, item);
        let others = lazy.count().saturating_sub(u32::from(away.is_some()));
        let next = places.items.items.get(place);
        let next = next.and_then(|(next, _)| self.number_around(list, *next));
        let number = next.map_or(others, |next| {
            next - u32::from(away.is_some_and(|away| away < next))
        });
        Some((number + 1, others + 1))
    }
}

fn places_of(rest: &Rest, at: At) -> Option<&Places> {
    let fit: &Fit = &rest.targets[at.target].fits[at.fit];
    fit.places.as_ref()
}

/// The place of a target that is nearest to a point.
fn at_nearest(rest: &Rest, (target, fit): (usize, usize), to: Point) -> At {
    let places = rest.targets[target].fits[fit].places.as_ref();
    At {
        target,
        fit,
        place: places.map(|places| nearest(&places.corners, to)),
    }
}

/// The places on each line, in their order. A line ends where the next corner isn't further along.
fn lines(corners: &[Point], rtl: bool) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut last: Option<f32> = None;
    for (at, corner) in corners.iter().enumerate() {
        if !corner.x.is_finite() || !corner.y.is_finite() {
            continue;
        }
        let goes_on = last.is_some_and(|last| match rtl {
            true => corner.x < last - 0.5,
            false => corner.x > last + 0.5,
        });
        last = Some(corner.x);
        match lines.last_mut() {
            Some(line) if goes_on => line.push(at),
            _ => lines.push(vec![at]),
        }
    }
    lines
}

/// Where a step goes to inside of a list. Nothing at its edge.
fn step_in_list(corners: &[Point], from: usize, step: Step, rtl: bool) -> Option<usize> {
    let lines = lines(corners, rtl);
    match step {
        Step::First => return lines.first()?.first().copied(),
        Step::Last => return lines.last()?.last().copied(),
        _ => {}
    }
    let at = lines.iter().position(|line| line.contains(&from))?;
    let line = match step {
        Step::Up => lines.get(at.checked_sub(1)?)?,
        Step::Down => lines.get(at + 1)?,
        Step::Left | Step::Right => {
            let line = &lines[at];
            let at = line.iter().position(|&place| place == from)?;
            let goes_back = (step == Step::Left) != rtl;
            let to = if goes_back {
                at.checked_sub(1)?
            } else {
                at + 1
            };
            return line.get(to).copied();
        }
        _ => return None,
    };
    let away = |place: usize| (corners[place].x - corners[from].x).abs();
    let places = line.iter().copied();
    places.min_by(|&a, &b| away(a).total_cmp(&away(b)))
}

/// How far it is from one box to another in the direction of a step. Nothing if the other isn't there.
fn way_to(from: &Rect, to: &Rect, step: Step) -> Option<f32> {
    let gap = |a: f32, a_size: f32, b: f32, b_size: f32| {
        (b - (a + a_size)).max(a - (b + b_size)).max(0.0)
    };
    let beside = gap(from.x, from.width, to.x, to.width);
    let above = gap(from.y, from.height, to.y, to.height);
    let (ahead, across) = match step {
        Step::Up => (from.y - (to.y + to.height), beside),
        Step::Down => (to.y - (from.y + from.height), beside),
        Step::Left => (from.x - (to.x + to.width), above),
        Step::Right => (to.x - (from.x + from.width), above),
        _ => return None,
    };
    // They may touch, and rounding is worth less than a pixel.
    (ahead >= -1.0).then_some(ahead.max(0.0) + 2.0 * across)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(all: &[(f32, f32)]) -> Vec<Point> {
        all.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    #[test]
    fn a_column_has_a_line_for_each_place() {
        let column = points(&[(8.0, 0.0), (8.0, 40.0), (8.0, 90.0)]);
        let go = |from, step| step_in_list(&column, from, step, false);
        assert_eq!(go(0, Step::Down), Some(1));
        assert_eq!(go(2, Step::Down), None);
        assert_eq!(go(2, Step::Up), Some(1));
        assert_eq!(go(1, Step::Left), None);
        assert_eq!(go(1, Step::Last), Some(2));
    }

    #[test]
    fn lines_of_a_flow() {
        // The second line has things of other widths, and one place is unknown.
        let flow = points(&[
            (0.0, 0.0),
            (50.0, 4.0),
            (90.0, 0.0),
            (0.0, 30.0),
            (70.0, 30.0),
            (f32::INFINITY, f32::INFINITY),
        ]);
        let go = |from, step| step_in_list(&flow, from, step, false);
        assert_eq!(go(2, Step::Down), Some(4));
        assert_eq!(go(4, Step::Up), Some(1));
        assert_eq!(go(0, Step::Right), Some(1));
        assert_eq!(go(2, Step::Right), None);
        assert_eq!(go(0, Step::Last), Some(4));
        assert_eq!(go(5, Step::Up), None);
        // From right to left, the same corners would each begin a line.
        assert_eq!(step_in_list(&flow, 1, Step::Down, true), Some(2));
    }

    #[test]
    fn boxes_in_a_direction() {
        let at = |x: f32, y: f32| Rect::new(x, y, 100.0, 50.0);
        let from = at(200.0, 200.0);
        assert_eq!(way_to(&from, &at(320.0, 200.0), Step::Right), Some(20.0));
        assert_eq!(way_to(&from, &at(320.0, 200.0), Step::Down), None);
        assert_eq!(way_to(&from, &at(200.0, 260.0), Step::Down), Some(10.0));
        // Further away for being on another line.
        assert_eq!(way_to(&from, &at(320.0, 260.0), Step::Right), Some(40.0));
    }
}
