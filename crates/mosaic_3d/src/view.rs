//! From where a scene is seen, and how carefully it is painted.

use crate::hit::Ray;
use crate::math::{Bounds, Matrix, Place, Projection, Turn, Vec3, tan};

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

    /// Takes the world to the space of the viewer, where X goes to the right, Y up, and Z back.
    pub(crate) fn matrix(&self) -> Matrix {
        let place = Place {
            scale: Vec3::ONE,
            turn: self.place.turn.normalized(),
            ..self.place
        };
        place.matrix().inverse().unwrap_or_default()
    }

    /// The same camera at the origin.
    pub(crate) fn centered(&self) -> Self {
        Self {
            place: Place {
                at: Vec3::ZERO,
                ..self.place
            },
            ..*self
        }
    }

    /// How much of the picture's width and height something takes that is one unit wide and one unit away.
    fn zoom(&self, width: f32, height: f32) -> (f32, f32) {
        let short = width.min(height);
        let k = match self.lens {
            Lens::Angle(degrees) => 1.0 / tan(degrees.clamp(0.1, 179.0) * 0.5),
            Lens::Parallel(size) => 2.0 / size.max(1e-6),
        };
        (k * short / width, k * short / height)
    }

    /// For a picture with this size, and things between these distances.
    pub(crate) fn projection(&self, width: f32, height: f32, near: f32, far: f32) -> Projection {
        let (x, y) = self.zoom(width, height);
        let view = self.matrix();
        match self.lens {
            Lens::Angle(_) => Projection::perspective(&view, x, y, near, far),
            Lens::Parallel(_) => Projection::parallel(&view, x, y, near, far),
        }
    }

    /// Everything that can be behind a point of a picture with this size, counted from its upper left corner.
    pub fn ray(&self, width: f32, height: f32, x: f32, y: f32) -> Ray {
        let zoom = self.zoom(width, height);
        let (x, y) = (
            (x / width * 2.0 - 1.0) / zoom.0,
            (1.0 - y / height * 2.0) / zoom.1,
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
    /// What is where there is nothing.
    pub background: Background,
    /// How bright everything is, as a factor.
    pub exposure: f32,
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
            background: Background::Clear,
            exposure: 1.0,
            quality: Quality::MEDIUM,
        }
    }

    /// Everything that can be behind the middle of a pixel, or any other point of the picture.
    pub fn ray(&self, x: f32, y: f32) -> Ray {
        self.camera
            .ray(self.width.max(1) as f32, self.height.max(1) as f32, x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec3;

    #[test]
    fn rays_go_to_what_is_shown_there() {
        for lens in [Lens::Angle(50.0), Lens::Parallel(4.0)] {
            let mut camera = Camera::looking(vec3(3.0, 2.0, 4.0), vec3(0.5, 0.0, 0.0));
            camera.lens = lens;
            let p = camera.projection(300.0, 200.0, 0.1, 100.0);
            for point in [
                vec3(0.0, 0.0, 0.0),
                vec3(1.0, 0.5, -1.0),
                vec3(0.3, -0.4, 1.0),
            ] {
                let [x, y, z, w] = p.apply(point);
                assert!(z > 0.0 && z < w);
                let ray = camera.ray(
                    300.0,
                    200.0,
                    (x / w * 0.5 + 0.5) * 300.0,
                    (0.5 - y / w * 0.5) * 200.0,
                );
                let nearest = ray.at((point - ray.from).dot(ray.to));
                assert!((nearest - point).length() < 1e-4);
            }
        }
    }

    #[test]
    fn showing_a_box() {
        let b = Bounds::of([vec3(-1.0, 0.0, 2.0), vec3(3.0, 1.0, 3.0)]);
        for d in [vec3(0.0, 0.0, -1.0), vec3(1.0, -0.5, 0.3), -Vec3::Y] {
            let camera = Camera::showing(&b, d, 35.0);
            let p = camera.projection(100.0, 100.0, 0.01, 100.0);
            let largest = b.corners().iter().fold(0.0_f32, |m, &c| {
                let [x, y, _, w] = p.apply(c);
                m.max((x / w).abs()).max((y / w).abs())
            });
            assert!((largest - 1.0).abs() < 1e-3, "{d:?} {largest}");
        }
    }
}
