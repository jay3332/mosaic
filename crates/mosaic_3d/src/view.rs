//! From where a scene is seen, and how carefully it is painted.

use mosaic_paint::Rect;

use crate::hit::Ray;
use crate::math::{Bounds, Matrix, Place, Projection, Turn, Vec3, tan, vec3};

/// How far things that are farther away look smaller.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lens {
    /// As for an eye. The angle is that of the shorter side of the picture, in degrees, so that what fits into a square
    /// can be seen in every format. What is nearer than a 5,000th of the way to the farthest thing is cut away, because
    /// distances aren't exact enough for both.
    Angle(f32),
    /// Not at all: so much fits into the shorter side of the picture.
    Parallel(f32),
}

/// A viewer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    /// Where it is. It looks towards its own -Z, and Y is up.
    pub place: Place,
    /// What it sees at once.
    pub lens: Lens,
}

impl Default for Camera {
    fn default() -> Self {
        Self::looking(Vec3::new(0.0, 0.0, 3.0), Vec3::ZERO)
    }
}

impl Camera {
    /// At a position, looking at a point, with an angle of 40 degrees.
    pub fn looking(from: Vec3, at: Vec3) -> Self {
        Self {
            place: Place {
                at: from,
                turn: Turn::looking(at - from, Vec3::Y),
                scale: Vec3::ONE,
            },
            lens: Lens::Angle(40.0),
        }
    }

    /// The same with another angle for the shorter side of the picture, in degrees.
    #[must_use]
    pub const fn with_angle(self, degrees: f32) -> Self {
        Self {
            lens: Lens::Angle(degrees),
            ..self
        }
    }

    /// As near as possible to something in a box, so that all of it can be seen, looking in a direction.
    pub fn showing(bounds: &Bounds, direction: Vec3, degrees: f32) -> Self {
        let center = if bounds.is_empty() {
            Vec3::ZERO
        } else {
            bounds.center()
        };
        let direction = direction.normalized_or(-Vec3::Z);
        let turn = Turn::looking(direction, Vec3::Y);
        // The same limits as those of the lens.
        let half = tan(degrees.clamp(0.1, 179.0) * 0.5);
        // Every corner has to be within the picture: how far away that is for each of them.
        let (right, up) = (turn.apply(Vec3::X), turn.apply(Vec3::Y));
        let far = bounds.corners().iter().fold(1e-3_f32, |far, &c| {
            let c = c - center;
            let aside = c.dot(right).abs().max(c.dot(up).abs());
            let needed = aside / half - c.dot(direction);
            if needed.is_finite() {
                far.max(needed)
            } else {
                far
            }
        });
        Self {
            place: Place {
                at: center - direction * far,
                turn,
                scale: Vec3::ONE,
            },
            lens: Lens::Angle(degrees),
        }
    }

    /// How many times the shorter side's half something takes that is one unit wide, and one unit away if far things look
    /// smaller.
    fn zoom(&self) -> f32 {
        match self.lens {
            Lens::Angle(degrees) => 1.0 / tan(degrees.clamp(0.1, 179.0) * 0.5),
            Lens::Parallel(size) => 2.0 / size.max(1e-6),
        }
    }

    /// Everything that can be behind a point of a picture with this size, counted from its upper left corner.
    pub fn ray(&self, width: f32, height: f32, x: f32, y: f32) -> Ray {
        let size = self.zoom() * width.min(height);
        let (x, y) = (
            (x / width * 2.0 - 1.0) / (size / width),
            (1.0 - y / height * 2.0) / (size / height),
        );
        let axis = |v: Vec3| self.place.turn.apply(v);
        let (right, up, ahead) = (axis(Vec3::X), axis(Vec3::Y), -axis(Vec3::Z));
        match self.lens {
            Lens::Angle(_) => Ray {
                from: self.place.at,
                to: (right * x + up * y + ahead).normalized(),
            },
            // From far behind, because everything can be seen that is not behind the viewer.
            Lens::Parallel(_) => Ray {
                from: self.place.at + right * x + up * y,
                to: ahead,
            },
        }
    }
}

/// What is where there is nothing.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Background {
    /// Whatever is behind the picture.
    #[default]
    Clear,
    /// A color in sRGB from 0 to 1, with opacity.
    Color([f32; 4]),
    /// The environment, from 0 for sharp to 1 for blurred.
    Environment(f32),
}

/// How much work goes into a picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Quality {
    /// Samples per pixel along edges: 1 or 4.
    pub samples: u32,
    /// Texels to a side of the texture that all shadows share, or 0 for no shadows.
    pub shadows: u32,
    /// How often a shadow is looked at for each pixel, up to 64. More make soft shadows smooth. With 0, all shadows have the
    /// same narrow edge, however large the light is.
    pub shadow_samples: u32,
}

impl Quality {
    /// For previews, and for things that move while the processor paints them.
    pub const LOW: Self = Self {
        samples: 4,
        shadows: 1024,
        shadow_samples: 0,
    };
    /// For phones, and computers without a graphics card of their own.
    pub const MEDIUM: Self = Self {
        samples: 4,
        shadows: 2048,
        shadow_samples: 24,
    };
    /// For graphics cards.
    pub const HIGH: Self = Self {
        samples: 4,
        shadows: 4096,
        shadow_samples: 48,
    };

    /// With numbers that can be used.
    pub(crate) fn checked(self) -> Self {
        Self {
            samples: if self.samples > 1 { 4 } else { 1 },
            shadows: if self.shadows < 64 {
                0
            } else {
                // A power of two, because it is divided into halves.
                1 << self.shadows.min(8192).ilog2()
            },
            shadow_samples: self.shadow_samples.min(64),
        }
    }
}

/// One picture of a scene.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    /// Pixels per row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
    /// Who looks at it.
    pub camera: Camera,
    /// The box in the picture that the lens is for, in pixels from the upper left corner, if that isn't all of it. The scene
    /// goes on around it, as under the border of a view.
    pub content: Option<Rect>,
    /// What is where there is nothing.
    pub background: Background,
    /// How bright everything is, as a factor.
    pub exposure: f32,
    /// How many pixels a [`Line`](crate::Line) takes that is 1 wide.
    pub scale: f32,
    /// How much work goes into it.
    pub quality: Quality,
}

impl View {
    /// With a clear background and medium quality.
    pub const fn new(width: u32, height: u32, camera: Camera) -> Self {
        Self {
            width,
            height,
            camera,
            content: None,
            background: Background::Clear,
            exposure: 1.0,
            scale: 1.0,
            quality: Quality::MEDIUM,
        }
    }

    /// Everything that can be behind the middle of a pixel, or any other point of the picture.
    pub fn ray(&self, x: f32, y: f32) -> Ray {
        let area = self.area();
        self.camera
            .ray(area.width(), area.height(), x - area.left, y - area.top)
    }

    /// Where a place of the world is in the picture: how many pixels from its left and its upper edge, and how far ahead of
    /// the viewer. Nothing if it isn't ahead, and so can't be seen.
    pub fn point(&self, at: Vec3) -> Option<Vec3> {
        let at = self.around().point(at - self.camera.place.at);
        let depth = -at.z;
        let (area, size) = (self.area(), self.zoom());
        let size = if self.is_wide() { size / depth } else { size };
        let middle = area.center();
        (depth > 0.0).then(|| vec3(middle.x + at.x * size, middle.y - at.y * size, depth))
    }

    /// The box that the lens is for.
    fn area(&self) -> Rect {
        let whole = Rect::new(
            0.0,
            0.0,
            self.width.max(1) as f32,
            self.height.max(1) as f32,
        );
        let is_size = |v: f32| v > 0.0 && v.is_finite();
        self.content
            .filter(|r| is_size(r.width()) && is_size(r.height()))
            .unwrap_or(whole)
    }

    /// How many pixels something takes that is one unit wide, and one unit away if far things look smaller.
    pub(crate) fn zoom(&self) -> f32 {
        let area = self.area();
        self.camera.zoom() * area.width().min(area.height()) * 0.5
    }

    /// Whether far things look smaller.
    pub(crate) fn is_wide(&self) -> bool {
        matches!(self.camera.lens, Lens::Angle(_))
    }

    /// Takes places around the viewer to its space, where X goes to the right, Y up, and Z back.
    pub(crate) fn around(&self) -> Matrix {
        let place = Place {
            at: Vec3::ZERO,
            turn: self.camera.place.turn.normalized(),
            scale: Vec3::ONE,
        };
        place.matrix().inverse().unwrap_or_default()
    }

    /// To the right and up, in a picture whose edges are at -1 and 1: how much something takes that is one unit wide, and
    /// where what is straight ahead is.
    fn axes(&self) -> [(f32, f32); 2] {
        let (width, height) = (self.width.max(1) as f32, self.height.max(1) as f32);
        let area = self.area();
        let size = self.camera.zoom() * area.width().min(area.height());
        [
            (size / width, (area.left + area.right) / width - 1.0),
            (size / height, 1.0 - (area.top + area.bottom) / height),
        ]
    }

    /// Takes places around the viewer to the picture, for things between these distances.
    pub(crate) fn projection(&self, near: f32, far: f32) -> Projection {
        let [(x, right), (y, up)] = self.axes();
        let view = self.around();
        let Projection([mut a, mut b, depth, w]) = if self.is_wide() {
            Projection::perspective(&view, x, y, near, far)
        } else {
            Projection::parallel(&view, x, y, near, far)
        };
        for i in 0..4 {
            a[i] += w[i] * right;
            b[i] += w[i] * up;
        }
        Projection([a, b, depth, w])
    }

    /// What is one unit ahead of the viewer: in the middle of the picture, and from there to its right and its upper edge.
    pub(crate) fn window(&self) -> [Vec3; 3] {
        let axis = |v: Vec3| self.camera.place.turn.normalized().apply(v);
        let [(x, right), (y, up)] = self.axes();
        let (to_right, to_top) = (axis(Vec3::X) * (1.0 / x), axis(Vec3::Y) * (1.0 / y));
        [
            axis(-Vec3::Z) - to_right * right - to_top * up,
            to_right,
            to_top,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Views of the same with both kinds of lenses, and for a box within a larger picture.
    fn views(width: u32, height: u32, camera: Camera) -> Vec<View> {
        let box_within = Rect::new(20.0, 70.0, width as f32 - 90.0, height as f32 - 80.0);
        [camera.lens, Lens::Parallel(4.0)]
            .into_iter()
            .flat_map(|lens| [None, Some(box_within)].map(|content| (lens, content)))
            .map(|(lens, content)| View {
                content,
                ..View::new(width, height, Camera { lens, ..camera })
            })
            .collect()
    }

    #[test]
    fn rays_go_to_what_is_shown_there() {
        let camera = Camera::looking(vec3(3.0, 2.0, 4.0), vec3(0.5, 0.0, 0.0)).with_angle(50.0);
        for view in views(300, 200, camera) {
            let p = view.projection(0.1, 100.0);
            for place in [
                vec3(0.0, 0.0, 0.0),
                vec3(1.0, 0.5, -1.0),
                vec3(0.3, -0.4, 1.0),
            ] {
                let at = view.point(place).unwrap();
                let ray = view.ray(at.x, at.y);
                let nearest = ray.at((place - ray.from).dot(ray.to));
                assert!((nearest - place).length() < 1e-4, "{view:?} {place:?}");
                // What is painted is there too.
                let [x, y, z, w] = p.apply(place - camera.place.at);
                assert!(z > 0.0 && z < w);
                let shown = vec3(
                    (x / w * 0.5 + 0.5) * 300.0,
                    (0.5 - y / w * 0.5) * 200.0,
                    at.z,
                );
                assert!((shown - at).length() < 1e-3, "{shown:?} {at:?}");
                let ahead = camera.place.turn.apply(-Vec3::Z);
                assert!((at.z - (place - camera.place.at).dot(ahead)).abs() < 1e-5);
            }
            // The edges are as far from the middle as the window says.
            let [middle, to_right, to_top] = view.window();
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 1.0)] {
                let place = camera.place.at + middle + to_right * x + to_top * y;
                let at = view.point(place).unwrap();
                let right = vec3(150.0 + 150.0 * x, 100.0 - 100.0 * y, 1.0);
                assert!((at - right).length() < 1e-3, "{at:?} {right:?}");
            }
        }
    }

    /// The box that the lens is for shows the same as a picture of its size, moved to where it is.
    #[test]
    fn a_box_within_the_picture() {
        let camera = Camera::looking(vec3(1.0, 5.0, 9.0), vec3(0.0, 1.0, 0.0));
        let place = vec3(-0.7, 0.4, 1.9);
        let alone = View::new(120, 80, camera).point(place).unwrap();
        let mut view = View::new(500, 90, camera);
        view.content = Some(Rect::new(310.5, 7.0, 120.0, 80.0));
        let moved = view.point(place).unwrap();
        assert!((moved - alone - vec3(310.5, 7.0, 0.0)).length() < 1e-3);
        // A box without a size is none.
        for size in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            view.content = Some(Rect::new(5.0, 5.0, size, 80.0));
            let whole = View {
                content: None,
                ..view
            };
            assert_eq!(view.point(place), whole.point(place));
        }
    }

    #[test]
    fn what_is_behind_the_viewer_has_no_point() {
        let camera = Camera::looking(vec3(0.0, 0.0, 3.0), Vec3::ZERO);
        for view in views(300, 200, camera) {
            assert_eq!(view.point(vec3(0.5, 0.0, 3.5)), None);
            assert_eq!(view.point(vec3(0.5, 0.0, 3.0)), None);
            assert!(view.point(vec3(0.5, 0.0, 2.5)).is_some());
        }
    }

    #[test]
    fn showing_a_box() {
        let b = Bounds::of([vec3(-1.0, 0.0, 2.0), vec3(3.0, 1.0, 3.0)]);
        for d in [vec3(0.0, 0.0, -1.0), vec3(1.0, -0.5, 0.3), -Vec3::Y] {
            let view = View::new(100, 100, Camera::showing(&b, d, 35.0));
            let largest = b.corners().iter().fold(0.0_f32, |m, &c| {
                let at = view.point(c).unwrap();
                m.max((at.x - 50.0).abs()).max((at.y - 50.0).abs())
            });
            assert!((largest - 50.0).abs() < 0.05, "{d:?} {largest}");
        }
    }
}
