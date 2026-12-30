//! `animate`, `enter` and `exit` of things, by the same rules as `motion/values.rs` and `motion/comings.rs` in `mosaic_scene`.

use std::rc::Rc;

use mosaic_abi::{Between, Kept, NodeKind, PropId, Space as _};
use mosaic_motion::{Flight, Leg, Motion};
use mosaic_space::Space;

/// What a property says. Nothing if nobody says anything.
pub(crate) type Said = Option<Rc<[f32]>>;

/// A value that moves.
pub(crate) struct Track {
    pub prop: PropId,
    /// What it will be in the end.
    goal: Said,
    /// The numbers of the end, for those that don't move.
    like: Rc<[f32]>,
    legs: Vec<Leg>,
    spots: Vec<(u32, Kept)>,
    flight: Flight,
    /// Where it would turn back to, and how much of the usual time it takes.
    back: Said,
    share: f64,
}

/// What there is between two values.
struct Way {
    like: Rc<[f32]>,
    legs: Vec<Leg>,
    spots: Vec<(u32, Kept)>,
}

/// Where something is and its angles are 0 where nobody says something else, and it is as large and as solid as it is.
fn usual(prop: PropId, count: usize) -> Said {
    match prop {
        PropId::At | PropId::Turn | PropId::Tilt | PropId::Roll => Some(vec![0.0; count].into()),
        PropId::Scale | PropId::Opacity => Some([1.0].into()),
        _ => None,
    }
}

impl Way {
    fn between(
        space: &Space,
        kind: NodeKind,
        prop: PropId,
        from: &Said,
        to: &Said,
    ) -> Option<Self> {
        let count = |other: &Said| other.as_ref().map_or(0, |other| other.len());
        let (from, to) = (
            from.clone().or_else(|| usual(prop, count(to)))?,
            to.clone().or_else(|| usual(prop, count(from)))?,
        );
        let mut found = Vec::new();
        if matches!(prop, PropId::Scale | PropId::Opacity) {
            found.push(Between {
                at: 0,
                kept: Kept::Plain,
                from: from[0],
                to: to[0],
            });
        } else {
            space.between(kind, prop, &from, &to, &mut |one| found.push(one));
        }
        let is_fine = |one: &Between| one.from.is_finite() && one.to.is_finite();
        (!found.is_empty() && found.iter().all(is_fine)).then(|| Self {
            spots: found.iter().map(|one| (one.at, one.kept)).collect(),
            legs: (found.iter())
                .map(|one| Leg::new(one.from, one.to, 0.0))
                .collect(),
            like: to,
        })
    }
}

impl Track {
    /// Lets a value go from the one that is shown now to another, in place of what it did `before`. Nothing if it gets there at once.
    pub fn start(
        space: &Space,
        kind: NodeKind,
        (prop, shown, goal): (PropId, &Said, Said),
        motion: Motion,
        before: Option<&Self>,
        now: f64,
    ) -> Option<Self> {
        let shown = before.map_or_else(|| shown.clone(), |before| Some(before.value(now)));
        let Way {
            like,
            mut legs,
            spots,
        } = Way::between(space, kind, prop, &shown, &goal)?;
        if let Some(before) = before.filter(|before| before.spots == spots) {
            let moment = before.flight.moment(now);
            for (leg, old) in legs.iter_mut().zip(&before.legs) {
                leg.speed = old.speed(&moment);
            }
        }
        let share = before.map_or(1.0, |before| before.share_back(&goal, now));
        let back = match before {
            Some(before) if share < 1.0 => before.goal.clone(),
            _ => shown,
        };
        let flight = Flight::new(&motion.shortened(share), 0.0, now, &mut legs);
        (!flight.is_over(now)).then_some(Self {
            prop,
            goal,
            like,
            legs,
            spots,
            flight,
            back,
            share,
        })
    }

    pub fn goes_to(&self, goal: &Said) -> bool {
        self.goal == *goal
    }

    pub fn is_over(&self, now: f64) -> bool {
        self.flight.is_over(now)
    }

    /// When it is somewhere else, or wants to be asked for the last time.
    pub fn next(&self, now: f64) -> f64 {
        self.flight.next(now).unwrap_or(now)
    }

    /// How much of the usual time a motion takes that turns back now: only what is behind it.
    fn share_back(&self, goal: &Said, now: f64) -> f64 {
        if self.back != *goal {
            return 1.0;
        }
        let gone = 1.0 - self.flight.moment(now).left;
        (gone * self.share + 1.0 - self.share).abs().min(1.0)
    }

    /// What it is now.
    pub fn value(&self, now: f64) -> Rc<[f32]> {
        let moment = self.flight.moment(now);
        let numbers: Vec<f32> = self.legs.iter().map(|leg| leg.at(&moment)).collect();
        let mut all = self.like.to_vec();
        for (i, (at, kept)) in self.spots.iter().enumerate() {
            all[*at as usize] = match kept {
                Kept::Plain => numbers[i],
                Kept::Logarithm => numbers[i].exp(),
                Kept::Opacity => numbers[i].clamp(0.0, 1.0),
                Kept::Tint(after) => {
                    let whole = numbers[i + usize::from(*after)].clamp(0.0, 1.0);
                    match whole > 0.0 {
                        true => (numbers[i] / whole).clamp(0.0, 1.0),
                        false => 0.0,
                    }
                }
            };
        }
        if self.prop == PropId::Opacity {
            all[0] = all[0].clamp(0.0, 1.0);
        }
        all.into()
    }
}
