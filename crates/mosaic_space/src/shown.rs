//! What a finished picture shows: which thing is at a point of it, and where a thing is in it.
//!
//! A picture belongs together with the answers about it. While the next one is painted, the things have moved on, but people
//! still press what they see.

use std::collections::HashMap;
use std::sync::Arc;

use mosaic_3d::{Id, Lens, Matrix, Scene, Vec3, View, vec3};
use mosaic_abi::{Met, Shot, Spot};

use crate::camera::Sight;

/// What the renderer knew of the things of a scene when a picture was painted.
#[derive(Default, Debug)]
pub(crate) struct Things {
    by_number: HashMap<u32, Known>,
    by_id: HashMap<Id, u32>,
}

/// A thing in a picture.
#[derive(Clone, Copy, Debug)]
struct Known {
    id: Id,
    /// Which one with this number it was.
    made: u64,
    /// The point from which places in it count.
    origin: Vec3,
}

impl Things {
    pub fn add(&mut self, number: u32, made: u64, id: Id, origin: Vec3) {
        self.by_number.insert(number, Known { id, made, origin });
        self.by_id.insert(id, number);
    }

    /// What the renderer calls a thing, and its origin.
    pub fn find(&self, number: u32) -> Option<(Id, Vec3)> {
        let known = self.by_number.get(&number)?;
        Some((known.id, known.origin))
    }
}

/// A picture that was painted, with everything in it.
pub(crate) struct Shown {
    scene: Scene,
    things: Arc<Things>,
    /// How it is seen. Nothing if there is nothing to see.
    seen: Option<(View, Vec3)>,
    size: [f32; 2],
}

impl Shown {
    pub fn new(scene: Scene, things: Arc<Things>, sight: &Sight, shot: &Shot) -> Self {
        let larger = sight.view(shot);
        Self {
            scene,
            things,
            // How much the painted picture has more at its left and at its top.
            seen: larger.map(|l| (l.view, vec3(l.left as f32, l.top as f32, 0.0))),
            size: [shot.width as f32, shot.height as f32],
        }
    }

    /// The first thing at a point that counts.
    pub fn meet(&mut self, [x, y]: [f32; 2], counts: &dyn Fn(u32, u64) -> bool) -> Option<Met> {
        let (view, more) = self.seen.as_ref()?;
        let things = &self.things;
        let ray = view.ray(x + more.x, y + more.y);
        let hit = self.scene.hit_where(&ray, &|id| {
            // The renderer has things of its own, which nobody can press.
            let known = things.by_id.get(&id);
            known.is_some_and(|number| counts(*number, things.by_number[number].made))
        })?;
        Some(Met {
            number: *things.by_id.get(&hit.object)?,
            at: hit.at.array(),
            normal: hit.normal.array(),
        })
    }

    /// Where the eye is for a point, and the direction in which it looks there.
    pub fn ray(&self, [x, y]: [f32; 2]) -> Option<(Vec3, Vec3)> {
        let (view, more) = self.seen.as_ref()?;
        let ray = view.ray(x + more.x, y + more.y);
        Some((ray.from, ray.to.normalized()))
    }

    /// Takes places of the scene to those in a thing, and says from where they count there.
    pub fn matrix(&mut self, number: u32, made: u64) -> Option<(Matrix, Vec3)> {
        let known = *self.things.by_number.get(&number)?;
        let world = self.scene.matrix(known.id)?;
        (known.made == made).then_some((world, known.origin))
    }

    /// The box around what is seen of a thing and of everything in it: left, top, right and bottom.
    pub fn area(&mut self, number: u32, made: u64) -> Option<[f32; 4]> {
        let known = self.things.by_number.get(&number)?;
        let (view, more) = self.seen.as_ref().filter(|_| known.made == made)?;
        let area = self.scene.area_in(known.id, view)?;
        let [width, height] = self.size;
        let [left, right] = [area.left, area.right].map(|x| (x - more.x).clamp(0.0, width));
        let [top, bottom] = [area.top, area.bottom].map(|y| (y - more.y).clamp(0.0, height));
        (left < right && top < bottom).then_some([left, top, right, bottom])
    }

    /// Where the origin of a thing is seen.
    pub fn spot(&mut self, number: u32, made: u64) -> Option<Spot> {
        let (world, origin) = self.matrix(number, made)?;
        let (view, more) = self.seen.as_ref()?;
        let at = world.point(origin);
        let toward = match view.camera.lens {
            Lens::Parallel(_) => view.camera.place.turn.apply(Vec3::Z),
            _ => view.camera.place.at - at,
        };
        let point = view.point(at).filter(|point| point.is_finite());
        Some(Spot {
            place: at.array(),
            toward: toward.normalized_or(Vec3::Z).array(),
            seen: point.map(|point| [point.x - more.x, point.y - more.y, point.z]),
            is_free: point.is_some() && self.scene.is_seen(at, view),
        })
    }
}
