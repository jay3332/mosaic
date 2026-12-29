//! Lights.

use crate::math::{Matrix, Vec3, sin_cos, vec3};
use crate::shade::{Lamp, POINT, RECTANGLE, SUN};

/// Where the light comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// So far away that all of it comes from one direction. `size` is how large it looks, in degrees: that of the real sun
    /// is 0.5, and larger ones make softer shadows.
    Sun {
        /// Its diameter as seen from here, in degrees.
        size: f32,
    },
    /// A ball that shines in all directions.
    Point {
        /// Its radius, which makes shadows soft and reflections large.
        radius: f32,
    },
    /// A ball that shines in a cone. Its light is whole up to the angle `inner` to the middle, and ends at `outer`.
    Spot {
        /// Its radius, which makes shadows soft and reflections large.
        radius: f32,
        /// In degrees, at most `outer`.
        inner: f32,
        /// In degrees, less than 90.
        outer: f32,
    },
    /// A rectangle that shines to one side, like a window or a screen.
    Rectangle {
        /// Its size to the right.
        width: f32,
        /// Its size upwards.
        height: f32,
    },
}

/// A light. It is where its object is, and shines in `direction`, which turns with the object.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    /// Where the light comes from.
    pub shape: Shape,
    /// Where it goes, except for those that shine in all directions.
    pub direction: Vec3,
    /// Its color, in linear light.
    pub color: Vec3,
    /// How strong it is. A white surface that faces a sun of strength 3.14 is white. Points and spots give that at a
    /// distance of 1, and less with its square. For a rectangle it is how bright it looks, where white paper has 1.
    pub strength: f32,
    /// How far it reaches, or 0 for any distance. Setting this saves time where there are many lights.
    pub reach: f32,
    /// Whether points and spots are weaker farther away. If not, they are as strong everywhere as at a distance of 1.
    pub fades: bool,
    /// Whether things cast shadows in it.
    pub shadows: bool,
}

impl Light {
    const fn new(shape: Shape, strength: f32) -> Self {
        Self {
            shape,
            direction: vec3(0.0, 0.0, -1.0),
            color: Vec3::ONE,
            strength,
            reach: 0.0,
            fades: true,
            shadows: true,
        }
    }

    /// Light from one direction, given as where it goes.
    pub fn sun(direction: Vec3, strength: f32) -> Self {
        Self {
            direction,
            ..Self::new(Shape::Sun { size: 0.5 }, strength)
        }
    }

    /// Light in all directions.
    pub const fn point(strength: f32) -> Self {
        Self::new(Shape::Point { radius: 0.0 }, strength)
    }

    /// Light in a cone, up to an angle in degrees to its middle.
    pub fn spot(direction: Vec3, outer: f32, strength: f32) -> Self {
        let shape = Shape::Spot {
            radius: 0.0,
            inner: outer * 0.8,
            outer,
        };
        Self {
            direction,
            ..Self::new(shape, strength)
        }
    }

    /// Light from a rectangle, to one side.
    pub fn rectangle(direction: Vec3, width: f32, height: f32, strength: f32) -> Self {
        Self {
            direction,
            ..Self::new(Shape::Rectangle { width, height }, strength)
        }
    }

    /// The same, with another color in linear light.
    #[must_use]
    pub const fn colored(self, color: Vec3) -> Self {
        Self { color, ..self }
    }

    /// The same, but as strong everywhere as at a distance of 1, if it is a point or a spot.
    #[must_use]
    pub const fn without_fading(self) -> Self {
        Self {
            fades: false,
            ..self
        }
    }

    /// The same, but nothing casts shadows in it.
    #[must_use]
    pub const fn without_shadows(self) -> Self {
        Self {
            shadows: false,
            ..self
        }
    }

    /// What shaders need to know, for an object with this matrix. Nothing if there would be no light.
    pub(crate) fn lamp(&self, m: &Matrix) -> Option<Lamp> {
        let light = (self.color * self.strength).max(Vec3::ZERO);
        let to = m.vector(self.direction).normalized();
        if !light.is_finite() || light.largest() <= 0.0 || !m.at.is_finite() {
            return None;
        }
        // Sizes grow with the object.
        let scale = m.determinant().abs().max(0.0);
        let scale = crate::math::pow(scale, 1.0 / 3.0);
        let reach = if self.reach > 0.0 {
            1.0 / (self.reach * self.reach)
        } else {
            0.0
        };
        let lamp = |kind: f32, size: f32| Lamp {
            kind: [kind, -1.0, 0.0, size.max(0.0)],
            at: m.at.with(reach),
            light: light.with(0.0),
            to: to.with(1.0),
            right: [f32::from(!self.fades), 0.0, 0.0, 0.0],
        };
        Some(match self.shape {
            Shape::Sun { size } => {
                if to == Vec3::ZERO {
                    return None;
                }
                let (sin, cos) = sin_cos(f64::from(size.clamp(0.0, 90.0)) * 0.5);
                Lamp {
                    at: (-to).with(0.0),
                    ..lamp(SUN, (sin / cos) as f32)
                }
            }
            Shape::Point { radius } => lamp(POINT, radius * scale),
            Shape::Spot {
                radius,
                inner,
                outer,
            } => {
                if to == Vec3::ZERO {
                    return None;
                }
                let cos = |degrees: f32| sin_cos(f64::from(degrees.clamp(0.0, 89.0))).1 as f32;
                let (inner, outer) = (cos(inner.min(outer)), cos(outer));
                let k = 1.0 / (inner - outer).max(1e-4);
                Lamp {
                    light: light.with(k),
                    to: to.with(-outer * k),
                    ..lamp(POINT, radius * scale)
                }
            }
            Shape::Rectangle { width, height } => {
                // With its upper side as far up as possible, before the object is turned.
                let right = self
                    .direction
                    .cross(Vec3::Y)
                    .normalized_or(self.direction.cross(-Vec3::Z).normalized());
                let up = m.vector(right.cross(self.direction.normalized()));
                let right = m.vector(right);
                let (w, h) = (right.length() * width * 0.5, up.length() * height * 0.5);
                let right = (right - to * right.dot(to)).normalized();
                if to == Vec3::ZERO || right == Vec3::ZERO || !(w > 0.0 && h > 0.0) {
                    return None;
                }
                Lamp {
                    right: (right * w).with(h),
                    ..lamp(RECTANGLE, (w * h).sqrt())
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Place, Turn};

    #[test]
    fn turned_with_their_object() {
        let m = Place::at(1.0, 2.0, 3.0)
            .turned(Turn::y(90.0))
            .scaled(2.0)
            .matrix();
        let to = vec3(0.0, 0.0, -1.0);
        let sun = Light::sun(to, 3.0).lamp(&m).unwrap();
        assert!((vec3(sun.at[0], sun.at[1], sun.at[2]) - Vec3::X).length() < 1e-6);
        let window = Light::rectangle(to, 1.0, 3.0, 1.0).lamp(&m).unwrap();
        assert_eq!(window.at[..3], [1.0, 2.0, 3.0]);
        let right = vec3(window.right[0], window.right[1], window.right[2]);
        assert!((right - vec3(0.0, 0.0, -1.0)).length() < 1e-5, "{right:?}");
        assert!((window.right[3] - 3.0).abs() < 1e-5);
    }

    /// A white thing has the same light from a point at every distance, if that doesn't fade.
    #[test]
    fn fading() {
        use crate::shade::{Shader, Surface};
        let white = |away: f32, light: Light| {
            let lamp = light.lamp(&Matrix::IDENTITY).unwrap();
            let paper = Surface {
                at: vec3(0.0, -away, 0.0),
                normal: Vec3::Y,
                smooth_normal: Vec3::Y,
                view: Vec3::Y,
                color: Vec3::ONE,
                roughness: 1.0,
                metal: 0.0,
                reflection: 0.0,
                coat: 0.0,
                coat_roughness: 0.0,
                open: 1.0,
            };
            Shader::new(paper).lamp(&lamp).diffuse.x
        };
        let point = Light::point(std::f32::consts::PI);
        let spot = Light::spot(-Vec3::Y, 30.0, std::f32::consts::PI);
        for light in [point, spot] {
            for away in [0.5, 1.0, 3.0, 40.0] {
                let faded = white(away, light) * away * away;
                assert!((faded - 1.0).abs() < 1e-3, "{away} {faded}");
                let same = white(away, light.without_fading());
                assert!((same - 1.0).abs() < 1e-3, "{away} {same}");
            }
            // It still ends where it reaches.
            let near = Light {
                reach: 2.0,
                ..light.without_fading()
            };
            assert_eq!(white(3.0, near), 0.0);
        }
    }

    #[test]
    fn nothing_from_nothing() {
        let m = Matrix::IDENTITY;
        assert!(Light::point(0.0).lamp(&m).is_none());
        assert!(Light::point(f32::NAN).lamp(&m).is_none());
        assert!(Light::sun(Vec3::ZERO, 1.0).lamp(&m).is_none());
        assert!(Light::rectangle(Vec3::X, 0.0, 1.0, 1.0).lamp(&m).is_none());
        // Straight down there is no upper side, but it shines all the same.
        assert!(Light::rectangle(-Vec3::Y, 1.0, 1.0, 1.0).lamp(&m).is_some());
    }
}
