//! From where a scene is seen, and how much room everything in it takes.

use mosaic_3d::math::{atan2, tan};
use mosaic_3d::{Bounds, Camera, Lens, Place, Turn, Vec3, View, vec3};
use mosaic_abi::{Around, Shot};

/// Half of what the camera sees along the shorter side of its room, in degrees.
const HALF_ANGLE: f32 = 20.0;

/// The camera, as a scene describes it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sight {
    /// What it looks at.
    pub middle: Vec3,
    /// How far away it is from there.
    pub distance: f32,
    /// How far it has gone around that, to the right and up.
    pub turn: f32,
    pub tilt: f32,
    pub parallel: bool,
    /// The thing that the middle counts from.
    pub follow: Option<u32>,
}

/// What to paint for a picture.
pub(crate) struct Larger {
    pub view: View,
    /// What the painted picture has more at its left and at its top.
    pub left: usize,
    pub top: usize,
}

impl Larger {
    /// Copies the wanted part of the painted picture, which is so wide.
    pub fn cut(&self, picture: &[u32], width: usize, to: &mut [u32]) {
        let rows = picture.chunks_exact(self.view.width as usize);
        for (row, from) in to.chunks_exact_mut(width).zip(rows.skip(self.top)) {
            row.copy_from_slice(&from[self.left..][..width]);
        }
    }
}

impl Sight {
    /// Nothing if there is nothing to see.
    pub fn view(&self, shot: &Shot) -> Option<Larger> {
        let [x, y, width, height] = shot.room.map(u64::from);
        let short = width.min(height) as f32;
        let fits = x + width <= shot.width.into() && y + height <= shot.height.into();
        if !fits || short == 0.0 || !(self.distance > 0.0 && self.distance.is_finite()) {
            return None;
        }
        // The renderer looks at the middle of its picture, and that has to be the middle of the room. So if there is more
        // around the room on one side, there has to be as much on the other.
        let grown = |from: u64, room: u64, all: u32| {
            let twice = 2 * from + room;
            let size = twice.max(2 * u64::from(all) - twice);
            (size as u32, ((size - twice) / 2) as usize)
        };
        let (width, left) = grown(x, width, shot.width);
        let (height, top) = grown(y, height, shot.height);
        // Of a distance of 1, so much is in half of the shorter side.
        let half = tan(HALF_ANGLE) * (width.min(height) as f32 / short);
        let lens = if self.parallel {
            Lens::Parallel(2.0 * half * self.distance)
        } else {
            Lens::Angle(2.0 * atan2(f64::from(half), 1.0) as f32)
        };
        let turn = Turn::y(self.turn) * Turn::x(-self.tilt);
        let place = Place {
            at: self.middle + turn.apply(Vec3::Z) * self.distance,
            turn,
            scale: Vec3::ONE,
        };
        let mut view = View::new(width, height, Camera { place, lens });
        view.scale = shot.scale;
        Some(Larger { view, left, top })
    }
}

/// How much farther out a corner may be without counting as outside: what comes from rounding while things turn.
const ROUNDING: f32 = 1e-5;

/// The upright cylinder around these corners, and around the one from before.
pub(crate) fn around(corners: &[Vec3], before: Option<Around>) -> Around {
    let far = |a: Vec3, b: Vec3| {
        let (x, z) = (a.x - b.x, a.z - b.z);
        (x * x + z * z).sqrt()
    };
    let mut all = Bounds::of(corners.iter().copied());
    if let Some(before) = before {
        let (middle, half) = (Vec3::from(before.middle), before.height * 0.5);
        let spare = (before.radius + half) * ROUNDING;
        let is_inside = |p: &Vec3| {
            far(*p, middle) <= before.radius + spare && (p.y - middle.y).abs() <= half + spare
        };
        if corners.iter().all(is_inside) {
            return before;
        }
        let side = vec3(before.radius, half, before.radius);
        all = all.with(middle - side).with(middle + side);
    }
    if all.is_empty() {
        return Around {
            middle: [0.0; 3],
            radius: 1.0,
            height: 0.0,
        };
    }
    let middle = all.center();
    let from_before = before.map_or(0.0, |b| far(b.middle.into(), middle) + b.radius);
    let radius = corners.iter().map(|p| far(*p, middle));
    Around {
        middle: middle.array(),
        radius: radius.fold(from_before, f32::max),
        height: all.size().y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(width: u32, height: u32, room: [u32; 4]) -> Shot {
        Shot {
            width,
            height,
            room,
            scale: 1.0,
        }
    }

    /// Where a place is seen, counted from the top left of the picture, by the formula of the specification.
    fn seen(sight: &Sight, room: [u32; 4], p: Vec3) -> (f32, f32) {
        let (turn, tilt) = (sight.turn.to_radians(), sight.tilt.to_radians());
        let toward = vec3(turn.sin() * tilt.cos(), tilt.sin(), turn.cos() * tilt.cos());
        let right = vec3(turn.cos(), 0.0, -turn.sin());
        let up = toward.cross(right);
        let [x, y, width, height] = room.map(|v| v as f32);
        let scale = width.min(height) / (2.0 * HALF_ANGLE.to_radians().tan());
        let q = p - sight.middle;
        let depth = if sight.parallel {
            sight.distance
        } else {
            sight.distance - q.dot(toward)
        };
        (
            x + width / 2.0 + scale * q.dot(right) / depth,
            y + height / 2.0 - scale * q.dot(up) / depth,
        )
    }

    #[test]
    fn places_are_seen_where_the_specification_says() {
        let rooms = [
            shot(300, 200, [0, 0, 300, 200]),
            shot(301, 200, [20, 30, 261, 160]),
            shot(300, 200, [100, 0, 150, 190]),
            shot(120, 333, [0, 200, 100, 100]),
        ];
        for shot in rooms {
            for (turn, tilt, parallel) in [
                (0.0, 0.0, false),
                (35.0, 28.0, false),
                (-120.0, -40.0, true),
                (200.0, 90.0, false),
            ] {
                let sight = Sight {
                    middle: vec3(1.0, 0.5, -2.0),
                    distance: 9.0,
                    turn,
                    tilt,
                    parallel,
                    follow: None,
                };
                let Larger { view, left, top } = sight.view(&shot).unwrap();
                assert!(view.width >= shot.width && view.height >= shot.height);
                for p in [vec3(1.0, 0.5, -2.0), vec3(2.0, 1.0, -2.5), Vec3::ZERO] {
                    let (x, y) = seen(&sight, shot.room, p);
                    // What the renderer has at this point is all that is behind it, and that place is on the way.
                    let ray = view.ray(x + left as f32, y + top as f32);
                    let nearest = ray.at((p - ray.from).dot(ray.to));
                    let beside = (nearest - p).length();
                    assert!(beside < 1e-4, "{shot:?} {turn} {p:?}: {beside}");
                }
            }
        }
    }

    #[test]
    fn nothing_is_seen_without_room() {
        let sight = Sight {
            distance: 1.0,
            ..Sight::default()
        };
        assert!(sight.view(&shot(10, 10, [0, 0, 10, 0])).is_none());
        assert!(sight.view(&shot(10, 10, [0, 0, 10, 10])).is_some());
        for distance in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let sight = Sight { distance, ..sight };
            assert!(sight.view(&shot(10, 10, [0, 0, 10, 10])).is_none());
        }
        // Nor where the room isn't in the picture.
        assert!(sight.view(&shot(10, 10, [90, u32::MAX, 5, 5])).is_none());
    }

    #[test]
    fn cylinders() {
        let empty = Around {
            middle: [0.0; 3],
            radius: 1.0,
            height: 0.0,
        };
        assert_eq!(around(&[], None), empty);
        let corners = [vec3(-1.0, 0.0, -1.0), vec3(3.0, 4.0, 2.0)];
        let first = around(&corners, None);
        assert_eq!((first.middle, first.height), ([1.0, 2.0, 0.5], 4.0));
        assert_eq!(first.radius, 2.5);
        // It stays while things move in it, and doesn't become smaller.
        assert_eq!(around(&[vec3(1.0, 1.0, 0.5)], Some(first)), first);
        assert_eq!(around(&[], Some(first)), first);
        // It takes in what goes out of it, and keeps what it had.
        let second = around(&[vec3(8.5, 1.0, 0.5)], Some(first));
        assert_eq!((second.middle, second.height), ([3.5, 2.0, 0.5], 4.0));
        assert_eq!(second.radius, 5.0);
        // Rounding is no reason for another camera.
        let turned = vec3(1.0 + 2.5 * (1.0 + 1e-6), 2.0, 0.5);
        assert_eq!(around(&[turned], Some(first)), first);
    }
}
