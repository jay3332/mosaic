//! Lines that are as wide from afar as from near.
//!
//! Painters only know triangles. So before each picture, a line becomes a ribbon that shows its front to the viewer, and whose width is counted in pixels.

use crate::material::Material;
use crate::math::{Matrix, Vec3, atan2, sin_cos, vec3};
use crate::mesh::{Mesh, Parts};
use crate::view::View;

/// From one place to the next, in its color, whatever light there is. Rays go through it, and it casts no shadow.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// Where it goes along. If the last one is where the first one is, its ends are joined.
    pub points: Vec<Vec3>,
    /// In linear light, with its opacity, as [`Material::color`](crate::Material::color).
    pub color: [f32; 4],
    /// In pixels of a view with the scale 1.
    pub width: f32,
}

/// What a line was laid for.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct LaidFor {
    view: View,
    world: Matrix,
}

impl LaidFor {
    pub fn new(view: &View, world: &Matrix) -> Self {
        Self {
            view: *view,
            world: *world,
        }
    }
}

/// Nothing is narrower, because parts of it would be missing. It is fainter instead.
const LEAST: f32 = 1.0;
/// How far a round corner may be from a circle, in pixels.
const OFF: f32 = 0.2;
/// It is nearer to the viewer than its points, by so many times half of its width. So one that lies on something isn't half inside of it.
const NEARER: f32 = 4.0;

/// A point of a line, as the viewer sees it.
#[derive(Clone, Copy)]
struct Seen {
    /// Around the viewer: X goes to the right, Y up, and Z back.
    at: Vec3,
    /// In the picture, in pixels.
    x: f32,
    y: f32,
    /// What a pixel is there.
    pixel: f32,
}

impl Line {
    /// How much of it there is where it would be narrower than a pixel, and because of its color.
    pub(crate) fn part(&self, view: &View) -> f32 {
        // Also for what isn't a number.
        let part = |v: f32| if v > 0.0 { v.min(1.0) } else { 0.0 };
        part(self.width * view.scale / LEAST) * part(self.color[3])
    }

    /// What its ribbon is made of. Its opacity is that of the object, so that nothing of it is seen through itself.
    pub(crate) fn material(&self) -> Material {
        let [red, green, blue, _] = self.color;
        Material {
            color: [red, green, blue, 1.0],
            plain: true,
            both_sides: true,
            casts_shadow: false,
            ..Material::default()
        }
    }

    /// Its ribbon in the world, where it has this matrix there.
    pub(crate) fn lay(&self, view: &View, world: &Matrix) -> Mesh {
        let around = view.around();
        let eye = view.camera.place.at;
        let half = (self.width * view.scale).max(LEAST) * 0.5;
        let (zoom, is_wide) = (view.zoom(), view.is_wide());
        let places: Vec<Vec3> = self
            .points
            .iter()
            .map(|point| around.point(world.point(*point) - eye))
            .collect();
        // What isn't ahead of the viewer can't be seen, and has no place in the picture.
        let farthest = places.iter().fold(0.0, |far: f32, p| far.max(-p.z));
        let nearest = farthest * 1e-4;
        let seen = |at: Vec3| {
            let pixel = if is_wide { -at.z / zoom } else { 1.0 / zoom };
            Seen {
                at,
                x: at.x / pixel,
                y: at.y / pixel,
                pixel,
            }
        };
        let mut ribbon = Ribbon {
            positions: Vec::new(),
            indices: Vec::new(),
            half,
            is_wide,
        };
        // Where the last piece went, unless there is a gap after it. And how the first one began, if
        // that is at the place of the first point.
        let mut before: Option<[f32; 2]> = None;
        let mut first: Option<[f32; 2]> = None;
        let mut is_first = true;
        for ends in places.windows(2) {
            let [mut a, mut b] = [ends[0], ends[1]];
            if !(a.is_finite() && b.is_finite()) {
                (before, is_first) = (None, false);
                continue;
            }
            let mut goes_on = true;
            if is_wide {
                let (da, db) = (-a.z, -b.z);
                if da <= nearest && db <= nearest {
                    (before, is_first) = (None, false);
                    continue;
                }
                if da < nearest {
                    a = a + (b - a) * ((nearest - da) / (db - da));
                    (before, is_first) = (None, false);
                } else if db < nearest {
                    b = b + (a - b) * ((nearest - db) / (da - db));
                    goes_on = false;
                }
            }
            let (from, to) = (seen(a), seen(b));
            let (x, y) = (to.x - from.x, to.y - from.y);
            let length = (x * x + y * y).sqrt();
            // It goes straight away from the viewer, or nowhere.
            if !(length > 1e-3 && length.is_finite()) {
                continue;
            }
            let way = [x / length, y / length];
            if let Some(before) = before {
                ribbon.corner(&from, before, way);
            } else if is_first {
                first = Some(way);
            }
            is_first = false;
            ribbon.piece(&from, &to, way);
            before = goes_on.then_some(way);
        }
        if let (Some(last), Some(first)) = (before, first)
            && self.points.len() > 3
            && self.points.first() == self.points.last()
        {
            ribbon.corner(&seen(places[0]), last, first);
        }
        // Back into the world.
        let turn = view.camera.place.turn.normalized();
        let toward = turn.apply(Vec3::Z);
        let positions: Vec<Vec3> = ribbon
            .positions
            .iter()
            .map(|p| turn.apply(*p) + eye)
            .collect();
        let parts = Parts {
            normals: vec![toward; positions.len()],
            positions,
            indices: ribbon.indices,
            ..Parts::default()
        };
        Mesh::for_one_view(parts)
    }
}

struct Ribbon {
    /// Around the viewer.
    positions: Vec<Vec3>,
    indices: Vec<u32>,
    /// Half of its width in pixels.
    half: f32,
    is_wide: bool,
}

impl Ribbon {
    /// Adds a place that is so many pixels beside a point.
    fn add(&mut self, point: &Seen, x: f32, y: f32) -> u32 {
        let at = point.at + vec3(x * point.pixel, y * point.pixel, 0.0);
        let nearer = NEARER * self.half * point.pixel;
        let at = if self.is_wide {
            // Toward the eye, so it is still at the same place of the picture.
            at * (1.0 - (nearer / -point.at.z).min(0.5))
        } else {
            at + Vec3::Z * nearer
        };
        self.positions.push(at);
        self.positions.len() as u32 - 1
    }

    fn piece(&mut self, from: &Seen, to: &Seen, [x, y]: [f32; 2]) {
        let (x, y) = (x * self.half, y * self.half);
        let a = self.add(from, y, -x);
        let b = self.add(to, y, -x);
        let c = self.add(to, -y, x);
        let d = self.add(from, -y, x);
        self.indices.extend([a, b, c, a, c, d]);
    }

    /// Fills the gap at the outer side of a corner, as a part of a circle.
    fn corner(&mut self, at: &Seen, before: [f32; 2], after: [f32; 2]) {
        let half = self.half;
        let across = before[0] * after[1] - before[1] * after[0];
        let along = before[0] * after[0] + before[1] * after[1];
        let angle = atan2(f64::from(across), f64::from(along));
        let long = angle.abs().to_radians() as f32;
        // So wide is the gap.
        if long * half < OFF {
            return;
        }
        // A line between two points of a circle is r (1 - cos(a / 2)) away from it, which is nearly r a^2 / 8.
        let step = (8.0 * OFF / half).sqrt();
        let steps = (long / step).ceil().clamp(1.0, 64.0) as u32;
        // The outer side is the right one where it turns to the left.
        let side = if angle > 0.0 { 1.0 } else { -1.0 };
        let (x, y) = (before[1] * half * side, -before[0] * half * side);
        let middle = self.add(at, 0.0, 0.0);
        let mut last = self.add(at, x, y);
        for i in 1..=steps {
            let (sin, cos) = sin_cos(angle * f64::from(i) / f64::from(steps));
            let (sin, cos) = (sin as f32, cos as f32);
            let next = self.add(at, x * cos - y * sin, x * sin + y * cos);
            let turned = if angle > 0.0 {
                [middle, last, next]
            } else {
                [middle, next, last]
            };
            self.indices.extend(turned);
            last = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{Camera, Id, Material, Painter, Place, Scene, Thing};

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

    fn line(points: &[Vec3], color: [f32; 4], width: f32) -> Thing {
        Thing::Line(Arc::new(Line {
            points: points.to_vec(),
            color,
            width,
        }))
    }

    /// From straight ahead, at this distance.
    fn view(distance: f32) -> View {
        let camera = Camera::looking(vec3(0.0, 0.0, distance), Vec3::ZERO);
        View::new(100, 100, camera)
    }

    /// How much there is of everything in a row or a column through a place, in pixels, and the strongest color there.
    fn across(scene: &mut Scene, view: &View, x: usize, is_row: bool) -> (f32, [u8; 4]) {
        let picture = Painter::new().paint(scene, view);
        let all: Vec<[u8; 4]> = (0..100)
            .map(|i| if is_row { x * 100 + i } else { i * 100 + x })
            .map(|at| picture.pixels()[at].to_ne_bytes())
            .collect();
        let most = *all.iter().max_by_key(|p| p[3]).expect("pixels");
        let sum = all.iter().map(|p| f32::from(p[3])).sum::<f32>() / 255.0;
        (sum, most)
    }

    #[test]
    fn as_wide_from_afar_as_from_near() {
        let mut scene = Scene::new();
        let ends = [vec3(-50.0, 0.1, 0.0), vec3(50.0, 0.1, 0.0)];
        let id = scene.add(line(&ends, RED, 6.0), Place::ORIGIN);
        for distance in [2.0, 10.0, 60.0] {
            let (width, color) = across(&mut scene, &view(distance), 50, false);
            assert!((width - 6.0).abs() < 0.3, "{width} from {distance}");
            assert_eq!(color, [255, 0, 0, 255]);
        }
        // Not wider if it is larger, but if pixels are smaller.
        scene.set_place(
            id,
            Place {
                scale: Vec3::splat(3.0),
                ..Place::ORIGIN
            },
        );
        let sharp = View {
            scale: 2.0,
            ..view(10.0)
        };
        assert!((across(&mut scene, &view(10.0), 50, false).0 - 6.0).abs() < 0.3);
        assert!((across(&mut scene, &sharp, 50, false).0 - 12.0).abs() < 0.3);
        let flat = View {
            camera: Camera {
                lens: crate::Lens::Parallel(5.0),
                ..view(10.0).camera
            },
            ..view(10.0)
        };
        assert!((across(&mut scene, &flat, 50, false).0 - 6.0).abs() < 0.3);
    }

    #[test]
    fn a_thin_one_is_fainter() {
        let mut scene = Scene::new();
        let ends = [vec3(-50.0, 0.0, 0.0), vec3(50.0, 0.0, 0.0)];
        scene.add(line(&ends, RED, 0.5), Place::ORIGIN);
        let (sum, _) = across(&mut scene, &view(10.0), 50, false);
        assert!((sum - 0.5).abs() < 0.1, "{sum}");
        // The same one, once it is wide enough.
        let sharp = View {
            scale: 8.0,
            ..view(10.0)
        };
        let (sum, color) = across(&mut scene, &sharp, 50, false);
        assert!((sum - 4.0).abs() < 0.3 && color[3] == 255, "{sum}");
    }

    /// Nothing is seen twice where its pieces lie on each other.
    #[test]
    fn half_of_a_color_is_the_same_everywhere() {
        let mut scene = Scene::new();
        let points = [
            vec3(-3.0, 0.0, 0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(-3.0, 0.5, 0.0),
            vec3(1.0, -2.0, 0.0),
        ];
        scene.add(line(&points, [1.0, 0.0, 0.0, 0.5], 10.0), Place::ORIGIN);
        let picture = Painter::new().paint(&mut scene, &view(10.0));
        let most = picture.pixels().iter().map(|p| p.to_ne_bytes()[3]).max();
        assert!(most.is_some_and(|a| (126..=129).contains(&a)), "{most:?}");
    }

    #[test]
    fn corners_are_round() {
        let laid = |points: &[Vec3], width: f32| {
            let line = Line {
                points: points.to_vec(),
                color: RED,
                width,
            };
            line.lay(&view(10.0), &Matrix::IDENTITY).triangles()
        };
        let (a, b, c) = (Vec3::ZERO, Vec3::X, vec3(1.0, 1.0, 0.0));
        assert_eq!(laid(&[a, b, b, vec3(2.0, 0.0, 0.0)], 8.0), 4);
        let one = laid(&[a, b, c], 8.0) - 4;
        assert!((2..12).contains(&one), "{one}");
        // One that ends where it began has a corner there too.
        assert_eq!(
            laid(&[a, b, c, a], 8.0) - 6,
            laid(&[a, b, c, a, b], 8.0) - 8
        );
        assert_eq!(laid(&[a, a, b, c, a], 8.0), laid(&[a, b, c, a], 8.0));
        assert_eq!(laid(&[a], 8.0) + laid(&[], 8.0) + laid(&[a, a], 8.0), 0);
        assert_eq!(laid(&[a, Vec3::splat(f32::NAN), b], 8.0), 0);
    }

    #[test]
    fn passes_the_viewer() {
        let mut scene = Scene::new();
        // From behind the viewer to far ahead, below the eye.
        let points = [vec3(0.0, -1.0, 40.0), vec3(0.0, -1.0, -40.0)];
        scene.add(line(&points, RED, 6.0), Place::ORIGIN);
        for turned in [false, true] {
            let (sum, _) = across(&mut scene, &view(10.0), 95, true);
            assert!((sum - 6.0).abs() < 0.3, "{sum} {turned}");
        }
        let behind = [vec3(0.0, -1.0, 40.0), vec3(3.0, -1.0, 20.0)];
        let mut scene = Scene::new();
        scene.add(line(&behind, RED, 6.0), Place::ORIGIN);
        assert_eq!(across(&mut scene, &view(10.0), 95, true).0, 0.0);
    }

    /// On something, it is seen as a whole, and behind it not at all. Rays go through it.
    #[test]
    fn lies_on_things() {
        let mut scene = Scene::new();
        let blue = Arc::new(Material::plain(0x00_00ff));
        let floor = Arc::new(Mesh::plane(20.0, 20.0));
        let floor: Id = scene.add((floor, blue), Place::ORIGIN);
        let ends = [vec3(-50.0, 0.0, 0.0), vec3(50.0, 0.0, 0.0)];
        scene.add(line(&ends, RED, 6.0), Place::ORIGIN);
        let from = |y: f32| {
            let camera = Camera::looking(vec3(0.0, y, 10.0), Vec3::ZERO);
            View::new(100, 100, camera)
        };
        let red = |scene: &mut Scene, view: &View| {
            let picture = Painter::new().paint(scene, view);
            let column = (0..100).map(|y| picture.pixels()[y * 100 + 50].to_ne_bytes());
            column.filter(|p| p[0] > 200 && p[2] < 50).count()
        };
        assert!((5..=6).contains(&red(&mut scene, &from(5.0))));
        let hit = scene.hit(&from(5.0).ray(50.0, 50.0));
        assert_eq!(hit.map(|hit| hit.object), Some(floor));
        // From below the floor, which has only an upper side.
        scene.set_thing(
            floor,
            (
                Arc::new(Mesh::cuboid(20.0, 6.0, 20.0)),
                Arc::new(Material::plain(0x00_00ff)),
            ),
        );
        assert_eq!(red(&mut scene, &from(-5.0)), 0);
    }
}
