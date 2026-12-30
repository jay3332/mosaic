//! A finger that comes in from the edge of the screen, as people go back with on an iPhone. The system leaves that to each program.
//!
//! It works before the scene, so it comes first where something else moves sideways, too: a row that can be swiped, a carousel, a scroll. Those have
//! the rest of the screen.

use mosaic_shell::{Pointer, PointerKind, PointerPhase};

/// How wide the edge is, in px: about what a finger covers there.
const EDGE: f32 = 24.0;
/// How far the finger has to move before it is clear that it doesn't press, in px. No scroll and no gesture begins earlier.
const NEAR: f32 = 10.0;
/// This fast it goes back however short the way was, in px per ms.
const FAST: f32 = 0.3;
/// A finger that rested for so long before it was lifted isn't fast any more, in ms.
const SOON: f64 = 100.0;

/// What becomes of a finger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Way {
    /// It is for the program, as always.
    Through,
    /// From now on it goes back. The program hears that it is gone.
    Taken,
    /// Nobody else hears of it.
    Kept,
    /// It has gone back.
    Back,
}

/// A finger that began at the edge.
struct Finger {
    id: u32,
    /// How far from the edge it began, and how far down.
    start: (f32, f32),
    is_taken: bool,
    /// Where it was in the last moments, and when.
    track: Vec<(f64, f32)>,
}

/// The finger at the edge of a window.
#[derive(Default)]
pub(super) struct Swipe {
    finger: Option<Finger>,
    /// How many fingers are on the screen.
    count: u32,
}

impl Swipe {
    /// Follows a finger in a window that is so wide. Pages begin at the right edge if `from_right`. `may` says whether there is somewhere to go.
    pub(super) fn follow(
        &mut self,
        pointer: &Pointer,
        width: f32,
        from_right: bool,
        may: impl FnOnce() -> bool,
    ) -> Way {
        if pointer.kind != PointerKind::Touch {
            return Way::Through;
        }
        let across = if from_right {
            width - pointer.position.x
        } else {
            pointer.position.x
        };
        let down = pointer.position.y;
        if pointer.phase == PointerPhase::Down {
            // With a second finger it is something else, unless it goes back already.
            let is_taken = self.finger.as_ref().is_some_and(|finger| finger.is_taken);
            self.count += 1;
            if !is_taken {
                self.finger = (self.count == 1 && across <= EDGE).then(|| Finger {
                    id: pointer.id,
                    start: (across, down),
                    is_taken: false,
                    track: Vec::new(),
                });
            }
            return Way::Through;
        }
        if pointer.phase != PointerPhase::Move {
            self.count = self.count.saturating_sub(1);
        }
        let Some(finger) = &mut self.finger else {
            return Way::Through;
        };
        if finger.id != pointer.id {
            return Way::Through;
        }
        let way = across - finger.start.0;
        let aside = (down - finger.start.1).abs();
        let track = &mut finger.track;
        track.push((pointer.time, across));
        track.retain(|(time, _)| pointer.time - time <= SOON);
        match pointer.phase {
            PointerPhase::Move if finger.is_taken => Way::Kept,
            PointerPhase::Move => {
                if way.abs().max(aside) <= NEAR {
                    return Way::Through;
                }
                if way > aside && may() {
                    finger.is_taken = true;
                    return Way::Taken;
                }
                self.finger = None;
                Way::Through
            }
            _ => {
                let speed = match (track.first(), track.last()) {
                    (Some(first), Some(last)) if last.0 > first.0 => {
                        (last.1 - first.1) / (last.0 - first.0) as f32
                    }
                    _ => 0.0,
                };
                let is_taken = finger.is_taken;
                self.finger = None;
                let goes = speed > FAST || speed >= -FAST && way > width / 3.0;
                match is_taken {
                    false => Way::Through,
                    true if pointer.phase == PointerPhase::Up && goes => Way::Back,
                    true => Way::Kept,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mosaic_shell::Point;

    use super::*;

    /// What becomes of a finger that is at these places, each `every` ms after the last one, in a window of 390 px.
    fn swipe(places: &[(f32, f32)], every: f64, from_right: bool, may: bool) -> Vec<Way> {
        let mut swipe = Swipe::default();
        let last = places.len() - 1;
        let step = |(at, (x, y)): (usize, &(f32, f32))| {
            let pointer = Pointer {
                kind: PointerKind::Touch,
                id: 1,
                phase: match at {
                    0 => PointerPhase::Down,
                    _ if at == last => PointerPhase::Up,
                    _ => PointerPhase::Move,
                },
                position: Point::new(*x, *y),
                time: at as f64 * every,
                ..Pointer::default()
            };
            swipe.follow(&pointer, 390.0, from_right, || may)
        };
        places.iter().enumerate().map(step).collect()
    }

    #[test]
    fn a_finger_from_the_edge_goes_back() {
        use Way::{Back, Kept, Taken, Through};
        let far = [(5.0, 300.0), (12.0, 301.0), (60.0, 305.0), (200.0, 310.0)];
        let slow = [Through, Through, Taken, Back];
        assert_eq!(swipe(&far, 1000.0, false, true), slow);
        // Fast, a short way is enough.
        let short = [(5.0, 300.0), (30.0, 300.0), (60.0, 300.0), (60.0, 300.0)];
        assert_eq!(
            swipe(&short, 16.0, false, true),
            [Through, Taken, Kept, Back]
        );
        assert_eq!(
            swipe(&short, 1000.0, false, true),
            [Through, Taken, Kept, Kept]
        );
        // Whoever moves it back again wants to stay.
        let back = [(5.0, 300.0), (260.0, 300.0), (250.0, 300.0), (150.0, 300.0)];
        assert_eq!(
            swipe(&back, 50.0, false, true),
            [Through, Taken, Kept, Kept]
        );
    }

    #[test]
    fn other_fingers_are_for_the_program() {
        let far = [(5.0, 300.0), (60.0, 300.0), (200.0, 300.0), (300.0, 300.0)];
        let through = [Way::Through; 4];
        // At the first page.
        assert_eq!(swipe(&far, 50.0, false, false), through);
        // Pages of a language that is written from right to left begin at the other edge.
        assert_eq!(swipe(&far, 50.0, true, true), through);
        let mirrored = far.map(|(x, y)| (390.0 - x, y));
        assert_eq!(swipe(&mirrored, 50.0, true, true)[1], Way::Taken);
        // In the middle, down at the edge, and a press there.
        let inside = far.map(|(x, y)| (x + 40.0, y));
        assert_eq!(swipe(&inside, 50.0, false, true), through);
        let down = [(5.0, 300.0), (9.0, 320.0), (60.0, 380.0), (200.0, 400.0)];
        assert_eq!(swipe(&down, 50.0, false, true), through);
        let press = [(5.0, 300.0), (7.0, 303.0), (7.0, 303.0), (7.0, 303.0)];
        assert_eq!(swipe(&press, 50.0, false, true), through);
    }

    #[test]
    fn a_second_finger_ends_it() {
        let mut swipe = Swipe::default();
        let mut follow = |id, phase, x| {
            let pointer = Pointer {
                kind: PointerKind::Touch,
                id,
                phase,
                position: Point::new(x, 300.0),
                ..Pointer::default()
            };
            swipe.follow(&pointer, 390.0, false, || true)
        };
        follow(1, PointerPhase::Down, 5.0);
        follow(2, PointerPhase::Down, 200.0);
        assert_eq!(follow(1, PointerPhase::Move, 60.0), Way::Through);
    }
}
