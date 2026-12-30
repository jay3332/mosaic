//! Keys that a gamepad stands for. They do what those of a keyboard do, but an arrow that nothing uses goes to the nearest view on that side, and scrolls
//! if there is none.

use super::keys::is_arrow;
use crate::{Host, Input, Key, Modifiers, NamedKey, NodeId, Point, Scene, Size};

/// A stretch from where it begins to where it ends.
type Stretch = (f32, f32);

fn middle((from, to): Stretch) -> f32 {
    f32::midpoint(from, to)
}

/// How much room is between two of them. Nothing if they have something in common.
fn between(a: Stretch, b: Stretch) -> f32 {
    (a.0 - b.1).max(b.0 - a.1).max(0.0)
}

/// How far something is in the direction of an arrow, or nothing if it isn't there. What is aside of the way counts twice. The runtime of pages has
/// the same rule in `gamepad.js`.
fn distance(from: (Point, Size), to: (Point, Size), arrow: NamedKey) -> Option<f32> {
    let across = |(at, size): (Point, Size)| (at.x, at.x + size.width);
    let along = |(at, size): (Point, Size)| (at.y, at.y + size.height);
    let turned = |(a, b): Stretch| (-b, -a);
    let (from, to, from_aside, to_aside) = match arrow {
        NamedKey::Down => (along(from), along(to), across(from), across(to)),
        NamedKey::Up => (
            turned(along(from)),
            turned(along(to)),
            across(from),
            across(to),
        ),
        NamedKey::Right => (across(from), across(to), along(from), along(to)),
        NamedKey::Left => (
            turned(across(from)),
            turned(across(to)),
            along(from),
            along(to),
        ),
        _ => return None,
    };
    // It begins behind the middle of the other one, so it isn't in the same line.
    (to.0 >= middle(from)).then(|| {
        let aside = (middle(from_aside) - middle(to_aside)).abs();
        // Of those that are equally far, the one in the middle.
        between(from, to) + 2.0 * between(from_aside, to_aside) + aside / 1000.0
    })
}

/// The keys by the numbers that `std/core/gamepad.mos` has for them, each with whether Shift is held.
const KEYS: [(NamedKey, bool); 8] = [
    (NamedKey::Up, false),
    (NamedKey::Down, false),
    (NamedKey::Left, false),
    (NamedKey::Right, false),
    (NamedKey::Enter, false),
    (NamedKey::Escape, false),
    (NamedKey::Tab, false),
    (NamedKey::Tab, true),
];

impl Scene {
    /// Presses a key for a gamepad, by its number in the library, and lets it go. True if a handler or something in the scene has used it, if the focus
    /// went somewhere else, or if it scrolls.
    pub fn press_for_pad(
        &mut self,
        time: f64,
        number: usize,
        repeated: bool,
        host: &mut dyn Host,
    ) -> bool {
        let Some(&(named, shift)) = KEYS.get(number) else {
            return false;
        };
        let key = Key {
            named,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            repeated,
            ..Key::default()
        };
        let input = Input::Key {
            time,
            key: key.clone(),
        };
        self.input.for_pad = true;
        let is_used = self.input(input, host);
        self.input.for_pad = false;
        if self.holds_keys() {
            let up = Input::KeyUp {
                time,
                key: key.clone(),
            };
            self.input(up, host);
        }
        is_used || self.go_to_the_next(named) || self.scroll_by_key(&key)
    }

    /// Gives the focus to the nearest view that Tab can go to on the side of an arrow, and to the first one if nothing has it.
    fn go_to_the_next(&mut self, arrow: NamedKey) -> bool {
        let stops = self.tab_stops();
        let to: Option<NodeId> = match self.focused().and_then(|node| self.rect(node)) {
            None if !is_arrow(arrow) => None,
            None => stops.first().copied(),
            Some(from) => {
                let places = stops.iter();
                let ahead = places
                    .filter_map(|&stop| Some((distance(from, self.rect(stop)?, arrow)?, stop)));
                ahead
                    .min_by(|(a, _), (b, _)| a.total_cmp(b))
                    .map(|(_, stop)| stop)
            }
        };
        if to.is_some() {
            self.focus(to, true);
            self.input.focus.by_person = true;
        }
        to.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_on_that_side() {
        let at = |x, y| (Point::new(x, y), Size::new(100.0, 40.0));
        let from = at(200.0, 200.0);
        let far = |x, y, arrow| distance(from, at(x, y), arrow);
        assert_eq!(far(200.0, 300.0, NamedKey::Down), Some(60.0));
        assert_eq!(far(200.0, 300.0, NamedKey::Up), None);
        assert_eq!(far(200.0, 100.0, NamedKey::Up), Some(60.0));
        assert_eq!(far(50.0, 200.0, NamedKey::Left), Some(50.0));
        assert_eq!(far(350.0, 200.0, NamedKey::Right), Some(50.0));
        // In the same line, a little lower.
        assert_eq!(far(350.0, 210.0, NamedKey::Down), None);
        assert_eq!(distance(from, from, NamedKey::Down), None);
        // One that is a little further, but not aside, comes first.
        assert!(far(200.0, 340.0, NamedKey::Down) < far(350.0, 300.0, NamedKey::Down));
        // Of two that are equally far, the one in the middle.
        assert!(far(200.0, 300.0, NamedKey::Down) < far(120.0, 300.0, NamedKey::Down));
    }
}
