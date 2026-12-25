//! How surfaces reflect light. `gpu/shade.glsl` does the same, line by line: whoever changes one changes the other.
//!
//! Light is linear and has three parts. Surfaces have a diffuse part and microfacets (GGX), and what the microfacets reflect
//! the diffuse part doesn't get. Reflection from one facet to the next is counted too, so that rough metal isn't too dark:
//! Fdez-Agüera, "A Multiple-Scattering Microfacet Model for Real-Time Image-Based Lighting", 2019.

use std::f32::consts::FRAC_1_PI;
use std::sync::OnceLock;

use crate::environment::{TABLE_SIZE, falling, reflected};
use crate::math::{Vec3, from_half, to_srgb, vec3};

/// The smallest roughness. Reflections of points would otherwise be too small to be seen.
pub(crate) const SMOOTHEST: f32 = 0.045;

/// A place on a surface.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Surface {
    pub at: Vec3,
    /// Of the surface with its relief, with length 1.
    pub normal: Vec3,
    /// Of the mesh.
    pub smooth_normal: Vec3,
    /// To the viewer, with length 1.
    pub view: Vec3,
    pub color: Vec3,
    pub roughness: f32,
    pub metal: f32,
    pub reflection: f32,
    pub coat: f32,
    pub coat_roughness: f32,
    /// How much of what is around can be seen from here.
    pub open: f32,
}

impl Surface {
    /// The same, but of white paper.
    pub fn as_paper(self) -> Self {
        Self {
            normal: self.smooth_normal,
            color: Vec3::ONE,
            roughness: 1.0,
            metal: 0.0,
            reflection: 0.0,
            coat: 0.0,
            open: 1.0,
            ..self
        }
    }
}

/// What can be computed before the lights are known, for one layer of microfacets.
#[derive(Clone, Copy)]
struct Layer {
    normal: Vec3,
    /// The cosine to the viewer.
    nv: f32,
    /// Roughness, and its square.
    roughness: f32,
    a: f32,
    /// Reflection from straight ahead.
    f0: Vec3,
    /// Reflection of light from all sides.
    whole: Vec3,
    /// How much more there is after several reflections.
    more: Vec3,
}

/// Kinds of light, as the numbers that shaders get.
pub(crate) const SUN: f32 = 0.0;
pub(crate) const POINT: f32 = 1.0;
pub(crate) const RECTANGLE: f32 = 2.0;

/// A light, as shaders get it: five times four numbers.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Lamp {
    /// Kind, the first of its shadows or -1, the number of its shadows, and how soft they are.
    pub kind: [f32; 4],
    /// Position, or direction to a sun; and one divided by the square of how far it reaches.
    pub at: [f32; 4],
    /// Color times strength, and the factor for the angle of a cone.
    pub light: [f32; 4],
    /// The direction in which it shines, and what is added to that factor.
    pub to: [f32; 4],
    /// The direction to the right with half the width as length, and half the height, for a rectangle. For a point, the first
    /// one is 1 if it is as strong at every distance.
    pub right: [f32; 4],
}

fn xyz([x, y, z, _]: [f32; 4]) -> Vec3 {
    vec3(x, y, z)
}

/// `tables.bin` as numbers.
pub(crate) fn tables() -> &'static [[f32; 8]] {
    static TABLES: OnceLock<Vec<[f32; 8]>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let bytes = include_bytes!("tables.bin");
        let halves = bytes.as_chunks::<2>().0.iter();
        let numbers: Vec<f32> = halves.map(|&b| from_half(u16::from_le_bytes(b))).collect();
        numbers.as_chunks().0.to_vec()
    })
}

/// Looks up a roughness and a cosine.
fn table(roughness: f32, cos: f32) -> [f32; 8] {
    let last = (TABLE_SIZE - 1) as f32;
    let (x, y) = ((1.0 - cos.sqrt()) * last, roughness * last);
    let (x0, y0) = (
        (x as usize).min(TABLE_SIZE - 2),
        (y as usize).min(TABLE_SIZE - 2),
    );
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let t = tables();
    let i = y0 * TABLE_SIZE + x0;
    let (a, b) = (&t[i], &t[i + 1]);
    let (c, d) = (&t[i + TABLE_SIZE], &t[i + TABLE_SIZE + 1]);
    std::array::from_fn(|k| {
        let (top, bottom) = (a[k] + (b[k] - a[k]) * fx, c[k] + (d[k] - c[k]) * fx);
        top + (bottom - top) * fy
    })
}

impl Layer {
    fn new(normal: Vec3, view: Vec3, roughness: f32, f0: Vec3) -> (Self, [f32; 8]) {
        let nv = normal.dot(view).clamp(1e-4, 1.0);
        let roughness = roughness.clamp(SMOOTHEST, 1.0);
        let t = table(roughness, nv);
        let (one, two) = (t[4], t[5]);
        // Something that reflects nothing from straight ahead reflects nothing at all.
        let edge = two * (f0.largest() * 50.0).min(1.0);
        // What is reflected once, and what is lost by that if nothing else happened to the light.
        let whole = f0 * one + Vec3::splat(edge);
        let more = Vec3::ONE + f0 * (1.0 / (one + two) - 1.0);
        (
            Self {
                normal,
                nv,
                roughness,
                a: roughness * roughness,
                f0,
                whole: whole * more,
                more,
            },
            t,
        )
    }

    /// What it reflects from a direction, not times the cosine to it. The light has a size of its own if `a` is larger
    /// than that of the layer.
    fn facets(&self, view: Vec3, light: Vec3, nl: f32, a: f32) -> Vec3 {
        // What lies between both directions isn't divided by its length, which is 0 for light from right behind.
        let half = view + light;
        let square = half.dot(half);
        let a2 = self.a * self.a;
        let d = {
            // With the cross product, which is exact where the cosine is nearly 1.
            let c = self.normal.cross(half);
            let k = self.normal.dot(half).max(0.0) * self.a;
            let k = self.a * square / (c.dot(c) + k * k).max(1e-20);
            // A light with a size has a wider and lower reflection.
            let less = self.a / a;
            k * k * FRAC_1_PI * less * less
        };
        let lambda = |c: f32| ((c - a2 * c) * c + a2).sqrt();
        let v = 0.5 / (nl * lambda(self.nv) + self.nv * lambda(nl)).max(1e-7);
        let edge = 1.0 - square.sqrt() * 0.5;
        let edge = edge * edge * edge * edge * edge;
        let f90 = (self.f0.largest() * 50.0).min(1.0);
        (self.f0 + (Vec3::splat(f90) - self.f0) * edge) * self.more * (d * v)
    }
}

/// How bright a point of a surface is under a rectangle, divided by its light: the rectangle's shape on the half of all
/// directions that the surface sees, by the cosine, divided by pi. The corners go around it.
fn rectangle(corners: [Vec3; 4]) -> f32 {
    // The integral of the cosine over a polygon is a sum over its edges, if all of it is above the surface. If not, a ball
    // with the same light in the same direction is cut instead: Hill and Heitz, "Real-Time Area Lighting: a Journey from
    // Research to Production", 2016.
    let p = corners.map(Vec3::normalized);
    let sum = edge(p[0], p[1]) + edge(p[1], p[2]) + edge(p[2], p[3]) + edge(p[3], p[0]);
    let length = sum.length();
    if length < 1e-7 {
        return 0.0;
    }
    ball(length, sum.z / length)
}

/// The angle between two directions, as a vector at right angles to both, divided by two pi.
fn edge(a: Vec3, b: Vec3) -> Vec3 {
    let x = a.dot(b);
    let y = x.abs();
    // A fit of the angle divided by its sine, which is good to 0.0001 and needs no arc cosine.
    let v = 0.854_398_5 + (0.496_515_5 + 0.014_520_6 * y) * y;
    let w = 3.417_594 + (4.161_672_4 + y) * y;
    let r = v / w;
    let k = if x > 0.0 {
        r
    } else {
        0.5 / (1.0 - x * x).max(1e-7).sqrt() - r
    };
    a.cross(b) * k
}

/// The light of a ball that takes the share `share` of the half of all directions if it is straight ahead, for a cosine to
/// its middle, when a part of it may be below the surface.
fn ball(share: f32, cos: f32) -> f32 {
    // All of it is visible above `sin`, and nothing below `-sin`. Between them this follows Snyder's formula, "Area Light
    // Sources for Real-Time Graphics", 1996, to 0.011, without arc functions: a parabola with a bump that makes the middle
    // right, and a straight line for something that is nearly all around.
    let share = share.min(1.0);
    let sin = share.sqrt();
    if cos >= sin {
        return share * cos;
    }
    if cos <= -sin {
        return 0.0;
    }
    let t = (cos + sin) / (2.0 * sin);
    let c = (1.0 - share).sqrt();
    let k = 1.0 - c;
    let bump = 0.25 - c * (0.465 + k * (-0.88 + k * 1.704));
    let curve = t * t * (1.0 + 16.0 * bump * (1.0 - t) * (1.0 - t));
    let straight = k * k * (0.848 + k * (-1.221 + k * 1.1475));
    share * sin * (curve + (t - curve) * straight)
}

/// Looks at a surface.
pub(crate) struct Shader {
    s: Surface,
    base: Layer,
    coat: Layer,
    /// Both parts of the tables for the base.
    bend: [f32; 8],
    coat_bend: [f32; 8],
    /// The color of the diffuse part.
    diffuse: Vec3,
    /// How much light goes through the coat, twice.
    through: f32,
}

/// Light in two parts: from the surface itself, and mirrored by it. The second one stays if the surface is transparent.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Shine {
    pub diffuse: Vec3,
    pub mirrored: Vec3,
}

impl Shine {
    /// This and a part of another.
    pub fn plus(self, o: Self, k: f32) -> Self {
        Self {
            diffuse: self.diffuse + o.diffuse * k,
            mirrored: self.mirrored + o.mirrored * k,
        }
    }
}

impl Shader {
    pub fn new(s: Surface) -> Self {
        let f0 = Vec3::splat(s.reflection).mix(s.color, s.metal);
        let (base, bend) = Layer::new(s.normal, s.view, s.roughness, f0);
        let (coat, coat_bend) = if s.coat > 0.0 {
            Layer::new(s.smooth_normal, s.view, s.coat_roughness, Vec3::splat(0.04))
        } else {
            (base, bend)
        };
        Self {
            diffuse: s.color * (Vec3::ONE - base.whole) * (1.0 - s.metal),
            through: 1.0 - s.coat * coat.whole.x,
            s,
            base,
            coat,
            bend,
            coat_bend,
        }
    }

    /// The light from all around, turned around the axis that goes up by an angle with this sine and cosine.
    pub fn around(&self, sheet: &[Vec3], strength: f32, (sin, cos): (f32, f32)) -> Shine {
        let s = &self.s;
        let turned = |d: Vec3| vec3(d.x * cos - d.z * sin, d.y, d.x * sin + d.z * cos);
        // Rough surfaces reflect more along themselves than from where a mirror would.
        let mirror = |l: &Layer| {
            let r = l.normal * (2.0 * l.normal.dot(s.view)) - s.view;
            turned(r.mix(l.normal, l.a * l.a).normalized())
        };
        // Where little can be seen, mirrored light is missing too, but less for smooth surfaces and flat angles: Lagarde and
        // de Rousiers, "Moving Frostbite to Physically Based Rendering", 2014.
        let shade = |l: &Layer| {
            if s.open >= 1.0 {
                return 1.0;
            }
            let v = crate::math::pow(l.nv + s.open, crate::math::exp2(-16.0 * l.a - 1.0));
            (v - 1.0 + s.open).clamp(0.0, 1.0)
        };
        let k = strength * self.through;
        let mut out = Shine {
            diffuse: self.diffuse * falling(sheet, turned(s.normal)) * (s.open * k),
            mirrored: self.base.whole
                * reflected(sheet, mirror(&self.base), self.base.roughness)
                * (shade(&self.base) * k),
        };
        if s.coat > 0.0 {
            out.mirrored += self.coat.whole
                * reflected(sheet, mirror(&self.coat), self.coat.roughness)
                * (s.coat * shade(&self.coat) * strength);
        }
        out
    }

    /// The light of a lamp, without shadows. There is none if it is black.
    pub fn lamp(&self, lamp: &Lamp) -> Shine {
        if lamp.kind[0] == RECTANGLE {
            return self.rectangle(lamp);
        }
        let s = &self.s;
        let mut light = xyz(lamp.light);
        let mut l = xyz(lamp.at);
        // How much of the half of all directions its radius takes.
        let mut size = lamp.kind[3];
        if lamp.kind[0] == POINT {
            l -= s.at;
            let d2 = l.dot(l).max(1e-8);
            // Goes down to nothing at the distance that it reaches, as glTF recommends.
            let far = d2 * lamp.at[3];
            let window = (1.0 - far * far).clamp(0.0, 1.0);
            l *= 1.0 / d2.sqrt();
            let cone = (l.dot(-xyz(lamp.to)) * lamp.light[3] + lamp.to[3]).clamp(0.0, 1.0);
            size /= d2.sqrt();
            // Within the light itself it isn't brighter than at its surface.
            let falls = if lamp.right[0] != 0.0 {
                1.0
            } else {
                d2.max(lamp.kind[3] * lamp.kind[3])
            };
            light *= window * cone * cone / falls;
        }
        if light == Vec3::ZERO {
            return Shine::default();
        }
        let mut out = Shine::default();
        let nl = s.normal.dot(l);
        let smooth = s.smooth_normal.dot(l);
        if nl > 0.0 && smooth > 0.0 {
            // A relief doesn't get light from below the surface that it is on, and has it from there without an edge.
            let edge = (8.0 * smooth / nl).min(1.0);
            let light = light * (nl * edge * self.through);
            out.diffuse = self.diffuse * light * FRAC_1_PI;
            out.mirrored = self.point(&self.base, l, nl, size) * light;
        }
        if s.coat > 0.0 && smooth > 0.0 {
            out.mirrored += self.point(&self.coat, l, smooth, size) * light * (smooth * s.coat);
        }
        out
    }

    /// The reflection of a ball: it is that of the point on it that is nearest to the mirrored direction, but wider. Karis,
    /// "Real Shading in Unreal Engine 4", 2013.
    fn point(&self, layer: &Layer, l: Vec3, nl: f32, size: f32) -> Vec3 {
        let view = self.s.view;
        if size <= 0.0 {
            return layer.facets(view, l, nl, layer.a);
        }
        let r = layer.normal * (2.0 * layer.normal.dot(view)) - view;
        let aside = r * l.dot(r) - l;
        let distance = aside.length().max(1e-6);
        let nearest = (l + aside * (size / distance).min(1.0)).normalized();
        let a = (layer.a + size * 0.5).min(1.0);
        layer.facets(view, nearest, nl, a)
    }

    fn rectangle(&self, lamp: &Lamp) -> Shine {
        let s = &self.s;
        let to = xyz(lamp.to);
        let at = xyz(lamp.at) - s.at;
        // It shines to one side only.
        if at.dot(to) >= 0.0 {
            return Shine::default();
        }
        let right = xyz(lamp.right);
        let up = right.normalized().cross(to) * lamp.right[3];
        let corners = [
            at - right - up,
            at + right - up,
            at + right + up,
            at - right + up,
        ];
        let light = xyz(lamp.light);
        let window = {
            let far = at.dot(at) * lamp.at[3];
            (1.0 - far * far).clamp(0.0, 1.0)
        };
        let light = light * window;
        // The corners seen from the surface, with the viewer between the first axis and the third.
        let seen = |n: Vec3| {
            let x = (s.view - n * s.view.dot(n)).normalized_or(n.across().0);
            let y = n.cross(x);
            corners.map(|c| vec3(c.dot(x), c.dot(y), c.dot(n)))
        };
        let bent = |corners: [Vec3; 4], t: &[f32; 8]| {
            rectangle(corners.map(|c| vec3(t[0] * c.x + t[1] * c.z, c.y, t[2] * c.x + t[3] * c.z)))
        };
        let own = seen(s.normal);
        let mut out = Shine {
            diffuse: self.diffuse * light * (rectangle(own) * self.through),
            mirrored: self.base.whole * light * (bent(own, &self.bend) * self.through),
        };
        if s.coat > 0.0 {
            let own = seen(s.smooth_normal);
            out.mirrored += self.coat.whole * light * (bent(own, &self.coat_bend) * s.coat);
        }
        out
    }
}

/// Makes light fit onto a screen. Up to about 0.8 colors stay as they are, so that a white thing in white light is white.
/// Brighter ones come closer to white the brighter they are.
///
/// Khronos, "PBR Neutral Tone Mapper", 2024.
pub(crate) fn tone(c: Vec3) -> Vec3 {
    const START: f32 = 0.76;
    let x = c.smallest();
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let c = c - Vec3::splat(offset);
    let peak = c.largest();
    if peak < START {
        return c;
    }
    let d = 1.0 - START;
    let new = 1.0 - d * d / (peak + d - START);
    let g = 1.0 / (0.15 * (peak - new) + 1.0);
    Vec3::splat(new).mix(c * (new / peak), g)
}

/// The pixel for light, as red, green, blue and opacity from 0 to 1, multiplied with the opacity.
pub(crate) fn pixel(light: Shine, glow: Vec3, opacity: f32, plain: bool, glass: bool) -> [f32; 4] {
    let screen = |c: Vec3| {
        let c = if plain { c } else { tone(c.max(Vec3::ZERO)) };
        c.array().map(|v| to_srgb(v.clamp(0.0, 1.0)))
    };
    let whole = screen(light.diffuse + glow + light.mirrored);
    if !glass || opacity >= 1.0 {
        let [r, g, b] = whole.map(|v| v * opacity);
        return [r, g, b, opacity];
    }
    // What is mirrored is there as if nothing were transparent.
    let mirrored = screen(light.mirrored);
    let mix = |i: usize| whole[i] * opacity + mirrored[i] * (1.0 - opacity);
    let c = [mix(0), mix(1), mix(2)];
    [c[0], c[1], c[2], opacity.max(c[0]).max(c[1]).max(c[2])]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use std::f64::consts::PI as PI64;

    use crate::environment::Environment;
    use crate::math::sin_cos;

    fn surface(color: Vec3, roughness: f32, metal: f32, view: Vec3) -> Surface {
        Surface {
            at: Vec3::ZERO,
            normal: Vec3::Z,
            smooth_normal: Vec3::Z,
            view: view.normalized(),
            color,
            roughness,
            metal,
            reflection: 0.04,
            coat: 0.0,
            coat_roughness: 0.0,
            open: 1.0,
        }
    }

    fn views() -> [Vec3; 4] {
        [
            Vec3::Z,
            vec3(0.5, 0.0, 1.0),
            vec3(-1.0, 1.0, 1.0),
            vec3(0.0, 3.0, 1.0),
        ]
    }

    /// Adds up what a sun from everywhere above the surface gives.
    fn all_suns(s: Surface) -> Shine {
        let shader = Shader::new(s);
        let mut sum = Shine::default();
        // Even over the half of all directions, with smaller steps near the mirrored one.
        let mirrored = s.normal * (2.0 * s.normal.dot(s.view)) - s.view;
        let (x, y) = mirrored.across();
        let (rings, around) = (600, 240);
        for i in 0..rings {
            // The angle grows with the square.
            let edge = |i: i32| f64::from(i * i) / f64::from(rings * rings) * 180.0;
            let cos = |i: i32| sin_cos(edge(i)).1;
            let area = (cos(i) - cos(i + 1)) as f32 * 2.0 * PI / around as f32;
            let (sin, cos) = sin_cos((edge(i) + edge(i + 1)) * 0.5);
            for j in 0..around {
                let (s, c) = sin_cos((f64::from(j) + 0.5) * 360.0 / f64::from(around));
                let d = x * (sin * c) as f32 + y * (sin * s) as f32 + mirrored * cos as f32;
                let part = shader.lamp(&Lamp {
                    kind: [SUN, -1.0, 0.0, 0.0],
                    at: d.with(0.0),
                    light: [1.0; 4],
                    ..Lamp::default()
                });
                sum.diffuse += part.diffuse * area;
                sum.mirrored += part.mirrored * area;
            }
        }
        sum
    }

    #[test]
    fn white_things_in_white_light_are_white() {
        let white = Environment::even(Vec3::ONE);
        for view in views() {
            for r in [0.1, 0.3, 0.6, 1.0] {
                for metal in [0.0, 1.0] {
                    for coat in [0.0, 1.0] {
                        let s = Surface {
                            coat,
                            coat_roughness: 0.2,
                            ..surface(Vec3::ONE, r, metal, view)
                        };
                        let sum = |l: Shine| l.diffuse + l.mirrored;
                        let around = sum(Shader::new(s).around(white.sheet(), 1.0, (0.0, 1.0)));
                        assert!((around.x - 1.0).abs() < 1e-3, "{view:?} {r} {around:?}");
                        // The same light from very many suns: what tables say has to be what lamps do.
                        let suns = sum(all_suns(s));
                        assert!(
                            (suns.x - 1.0).abs() < 0.03,
                            "{view:?} {r} {metal} {coat} {suns:?}"
                        );
                    }
                }
            }
        }
    }

    /// The light of a rectangle, as that of many points on it.
    fn many_points(s: Surface, lamp: &Lamp) -> Shine {
        let shader = Shader::new(s);
        let (right, to) = (xyz(lamp.right), xyz(lamp.to));
        let up = right.normalized().cross(to) * lamp.right[3];
        let n = 300;
        let area = 4.0 * right.length() * up.length() / (n * n) as f32;
        let mut sum = Shine::default();
        for i in 0..n * n {
            let at = |i: i32| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let p = xyz(lamp.at) + right * at(i % n) + up * at(i / n) - s.at;
            let d2 = p.dot(p);
            let l = p * (1.0 / d2.sqrt());
            let part = shader.lamp(&Lamp {
                kind: [SUN, -1.0, 0.0, 0.0],
                at: l.with(0.0),
                light: [area * (-l.dot(to)).max(0.0) / d2; 4],
                ..Lamp::default()
            });
            sum.diffuse += part.diffuse;
            sum.mirrored += part.mirrored;
        }
        sum
    }

    #[test]
    fn rectangles_are_like_many_points() {
        let lamp = |at: Vec3, w: f32, h: f32| {
            let to = (-at).normalized();
            let right = Vec3::Y.cross(to).normalized_or(Vec3::X);
            Lamp {
                kind: [RECTANGLE, -1.0, 0.0, 0.0],
                at: at.with(0.0),
                light: [1.0; 4],
                to: to.with(0.0),
                right: (right * w).with(h),
            }
        };
        let mut worst = (0.0_f32, 0.0_f32);
        for lamp in [
            lamp(vec3(0.0, 0.0, 2.0), 0.5, 0.5),
            lamp(vec3(-1.0, 0.3, 1.0), 0.8, 0.2),
            lamp(vec3(2.0, 0.0, 0.7), 0.3, 0.6),
            // A part of it is below the surface.
            lamp(vec3(-1.5, 0.0, 0.2), 0.4, 0.8),
        ] {
            for view in views() {
                for r in [0.2, 0.5, 0.9] {
                    let s = surface(Vec3::splat(0.8), r, 0.0, view);
                    let (is, right) = (Shader::new(s).lamp(&lamp), many_points(s, &lamp));
                    // Compared with the light that a white surface reflects.
                    let off = (is.diffuse.x - right.diffuse.x).abs();
                    worst.0 = worst.0.max(off);
                    let scale = 1.0 / Shader::new(s).base.whole.x;
                    let off = (is.mirrored.x - right.mirrored.x).abs() * scale;
                    worst.1 = worst.1.max(off);
                }
            }
        }
        println!("rectangles are off by {worst:?} at most");
        assert!(worst.0 < 0.02 && worst.1 < 0.08, "{worst:?}");
    }

    /// Where a surface is seen from the side, its normals may already point to a light that is right behind it.
    #[test]
    fn light_from_right_behind() {
        for up in [-0.3, -1e-3, 0.0, 1e-3, 0.3] {
            for roughness in [0.0, 0.5, 1.0] {
                let s = surface(Vec3::ONE, roughness, 0.5, vec3(1.0, 0.2, up));
                let light = Shader::new(s).lamp(&Lamp {
                    kind: [SUN, -1.0, 0.0, 0.0],
                    at: (-s.view).with(0.0),
                    light: [1.0; 4],
                    ..Lamp::default()
                });
                let all = light.diffuse + light.mirrored;
                assert!(
                    all.array().iter().all(|v| (0.0..100.0).contains(v)),
                    "{up} {roughness} {light:?}"
                );
                assert_eq!(all.largest() > 0.0, up < 0.0);
            }
        }
    }

    #[test]
    fn balls_at_the_horizon() {
        let mut worst = 0.0_f64;
        for i in 1..90 {
            for j in 0..=180 {
                let (s, w) = (f64::from(i).to_radians(), f64::from(j).to_radians());
                let whole = w.cos() * s.sin().powi(2);
                let right = if w <= PI64 / 2.0 - s {
                    whole
                } else if w >= PI64 / 2.0 + s {
                    0.0
                } else {
                    let g = (s.cos() / w.sin()).min(1.0).asin();
                    let a = -2.0 * w.sin() * s.cos() * g.cos() + PI64 / 2.0 - g + g.sin() * g.cos();
                    let r = (s.sin().powi(2) - g.cos().powi(2)).max(0.0).sqrt();
                    let q = (g.cos() / s.sin()).min(1.0).asin();
                    let b = w.cos() * (g.cos() * r + s.sin().powi(2) * q);
                    let sum = if w < PI64 / 2.0 {
                        whole + (a - b) / PI64
                    } else {
                        (a + b) / PI64
                    };
                    sum.max(0.0)
                };
                let is = f64::from(ball(s.sin().powi(2) as f32, w.cos() as f32));
                worst = worst.max((is - right).abs());
            }
        }
        println!("balls are off by {worst:.4} at most");
        assert!(worst < 0.0115);
    }

    #[test]
    fn colors_stay_what_they_are() {
        // A picture in the middle of light that is 1 everywhere: what is white is white, and mid tones hardly change.
        let white = tone(Vec3::splat(1.0));
        assert!(white.x > 0.85 && white.x < 1.0);
        for v in [0.1, 0.3, 0.6] {
            let c = tone(vec3(v + 0.04, 0.12, 0.2));
            assert!((c - vec3(v, 0.08, 0.16)).length() < 1e-6);
        }
        let mut last = 0.0;
        for i in 0..1000 {
            let v = tone(Vec3::splat(i as f32 * 0.02)).x;
            assert!(v >= last && v <= 1.0);
            last = v;
        }
        // Reflections stay on glass that is clear, but not on what isn't there.
        let light = Shine {
            diffuse: Vec3::splat(0.5),
            mirrored: Vec3::splat(0.9),
        };
        let p = pixel(light, Vec3::ZERO, 0.0, false, true);
        assert!(p[0] > 0.8 && p[3] >= p[0]);
        assert_eq!(pixel(light, Vec3::ZERO, 0.0, false, false), [0.0; 4]);
    }
}
