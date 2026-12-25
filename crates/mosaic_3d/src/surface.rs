//! The color of a pixel. `gpu/scene.frag` does the same, line by line.

use crate::environment::reflected;
use crate::frame::{Draw, Frame};
use crate::material::{Cover, Material};
use crate::math::{Vec3, floor, log2, to_srgb, vec3};
use crate::mesh::Vertex;
use crate::shade::{Shader, Shine, Surface, pixel};
use crate::shadow::Shadows;
use crate::texture::{Laid, linear, unpack_normal};

/// What a vertex gives to the pixels between it and others.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Varying {
    /// Relative to the viewer.
    pub at: Vec3,
    pub normal: Vec3,
    pub tangent: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
}

impl Varying {
    pub fn of(v: &Vertex, draw: &Draw) -> Self {
        let m = &draw.world;
        // Normals of mirrored things point outwards too, but what is to the right is on the left then.
        let sign = if draw.is_mirrored() { -1.0 } else { 1.0 };
        let t = v.tangent;
        Self {
            at: m.point(v.at),
            normal: (m.normals().vector(v.normal) * sign).normalized(),
            tangent: m
                .vector(vec3(t[0], t[1], t[2]))
                .normalized()
                .with(t[3] * sign),
            uv: v.uv,
            color: std::array::from_fn(|i| {
                f32::from(v.color[i]) / f32::from(Vertex::FULL) * draw.color[i]
            }),
        }
    }

    /// Between three of them.
    pub fn mix(v: &[Self; 3], s: [f32; 3]) -> Self {
        let four = |get: fn(&Self) -> &[f32; 4]| -> [f32; 4] {
            let [a, b, c] = [get(&v[0]), get(&v[1]), get(&v[2])];
            std::array::from_fn(|i| a[i] * s[0] + b[i] * s[1] + c[i] * s[2])
        };
        Self {
            at: v[0].at * s[0] + v[1].at * s[1] + v[2].at * s[2],
            normal: v[0].normal * s[0] + v[1].normal * s[1] + v[2].normal * s[2],
            tangent: four(|v| &v.tangent),
            uv: four(|v| &v.uv),
            color: four(|v| &v.color),
        }
    }
}

/// A pixel of a triangle: its own values, and those of the next ones to the right and down.
pub(crate) struct Spot {
    pub own: Varying,
    pub right: Varying,
    pub down: Varying,
    /// At right angles to the triangle, to the outer side.
    pub flat: Vec3,
    /// Whether the outer side is seen.
    pub front: bool,
    /// Column and row.
    pub pixel: [u32; 2],
}

impl Spot {
    fn sample(&self, laid: &Laid) -> [f32; 4] {
        let [here, right, down] = [&self.own, &self.right, &self.down].map(|v| laid.place(v.uv));
        let (w, h) = laid.texture.size();
        let length = |to: [f32; 2]| {
            let (x, y) = ((to[0] - here[0]) * w as f32, (to[1] - here[1]) * h as f32);
            x * x + y * y
        };
        let level = log2(length(right).max(length(down)).max(1e-12)) * 0.5;
        laid.texture.sample(here, level)
    }

    /// The color of the surface and its opacity, without light.
    fn color(&self, m: &Material) -> ([f32; 4], [f32; 4]) {
        let texture = m
            .textures
            .color
            .as_ref()
            .map_or([1.0; 4], |t| self.sample(t));
        let of = |i: usize| m.color[i] * self.own.color[i];
        // In a texture without opacity there is something else.
        let opacity = if m.textures.color_has_occlusion {
            of(3)
        } else {
            of(3) * texture[3]
        };
        if m.textures.color.is_none() {
            return ([of(0), of(1), of(2), opacity], texture);
        }
        let color = |i: usize| of(i) * linear(texture[i]);
        ([color(0), color(1), color(2), opacity], texture)
    }

    /// Whether something with holes is there.
    pub fn is_there(&self, m: &Material) -> bool {
        match m.cover {
            Cover::Cut(least) => self.color(m).0[3] >= least,
            _ => true,
        }
    }

    /// The pixel, from 0 to 1 and multiplied with its opacity, and how much is left of each part of what is behind it.
    pub fn shade(
        &self,
        m: &Material,
        lamps: u32,
        frame: &Frame,
        sheet: &[Vec3],
        shadows: &Shadows,
    ) -> [[f32; 4]; 2] {
        let (color, color_texture) = self.color(m);
        let base = vec3(color[0], color[1], color[2]);
        let opacity = match m.cover {
            Cover::Whole | Cover::Cut(_) => 1.0,
            _ => color[3].clamp(0.0, 1.0),
        };
        if m.cover == Cover::Shadow {
            let dark = opacity * self.darkness(m, lamps, frame, sheet, shadows);
            return [[0.0, 0.0, 0.0, dark], [1.0 - dark; 4]];
        }
        let glow_texture = m
            .textures
            .glow
            .as_ref()
            .map_or([1.0; 4], |t| self.sample(t));
        let glow = if m.glow == Vec3::ZERO {
            m.glow
        } else {
            let [r, g, b, _] = glow_texture.map(linear);
            m.glow * vec3(r, g, b)
        };
        let glass = m.cover == Cover::Glass;
        let mut clear = 1.0;
        let out = if m.plain {
            pixel(
                Shine {
                    diffuse: base,
                    mirrored: Vec3::ZERO,
                },
                glow,
                opacity,
                true,
                glass,
            )
        } else {
            let relief = m.textures.relief.as_ref().map(|t| self.sample(t));
            let open = match (&m.textures.glow, &m.textures.color) {
                (Some(_), _) => glow_texture[3],
                (None, Some(_)) if m.textures.color_has_occlusion => color_texture[3],
                _ => 1.0,
            };
            let surface = self.surface(m, frame, base, relief, 1.0 + (open - 1.0) * m.occlusion);
            // Metal lets nothing through.
            clear = 1.0 - surface.metal;
            let light = self.light(surface, lamps, frame, sheet, shadows);
            pixel(light, glow * frame.view.exposure, opacity, false, glass)
        };
        let rest = 1.0 - out[3];
        match m.cover {
            Cover::Add => {
                let [r, g, b, _] = out;
                [[r, g, b, 0.0], [1.0; 4]]
            }
            Cover::Glass => {
                // Colors on the screen are roughly powers of light, so what is true for products of light is for these.
                let [r, g, b] = base
                    .array()
                    .map(|v| to_srgb(v.clamp(0.0, 1.0)) * rest * clear);
                let rest = r.max(g).max(b);
                [[out[0], out[1], out[2], 1.0 - rest], [r, g, b, rest]]
            }
            _ => [out, [rest; 4]],
        }
    }

    fn surface(
        &self,
        m: &Material,
        frame: &Frame,
        color: Vec3,
        relief: Option<[f32; 4]>,
        open: f32,
    ) -> Surface {
        let v = &self.own;
        let outward = if self.front { 1.0 } else { -1.0 };
        let normal = v.normal.normalized_or(self.flat);
        // Where the normal changes much within a pixel, reflections would flicker: Kaplanyan and others, "Filtering
        // Distributions of Normals for Shading Antialiasing", 2016.
        let change = |o: &Varying| {
            let d = o.normal.normalized_or(self.flat) - normal;
            d.dot(d)
        };
        let blur = ((change(&self.right) + change(&self.down)) * 0.5).min(0.2);
        let rough = |r: f32| {
            let a = r * r;
            (a * a + blur).min(1.0).sqrt().sqrt()
        };
        let smooth_normal = normal * outward;
        let (mut n, mut roughness, mut metal) = (smooth_normal, m.roughness, m.metal);
        if let Some([x, y, r, k]) = relief {
            let bump = unpack_normal(x, y);
            let t = vec3(v.tangent[0], v.tangent[1], v.tangent[2]);
            let up = normal.cross(t) * v.tangent[3];
            let slope = t * (bump.x * m.relief) + up * (bump.y * m.relief);
            n = ((slope + normal * bump.z) * outward).normalized_or(smooth_normal);
            roughness *= r;
            metal *= k;
        }
        let view = if frame.ahead[3] != 0.0 {
            (-v.at).normalized()
        } else {
            -vec3(frame.ahead[0], frame.ahead[1], frame.ahead[2])
        };
        Surface {
            at: v.at,
            normal: n,
            smooth_normal,
            view,
            color,
            roughness: rough(roughness.clamp(0.0, 1.0)),
            metal: metal.clamp(0.0, 1.0),
            reflection: m.reflection,
            coat: m.coat,
            coat_roughness: rough(m.coat_roughness.clamp(0.0, 1.0)),
            open,
        }
    }

    fn light(
        &self,
        s: Surface,
        lamps: u32,
        frame: &Frame,
        sheet: &[Vec3],
        shadows: &Shadows,
    ) -> Shine {
        let [out, _] = self.lights(s, lamps, frame, sheet, shadows);
        Shine::default().plus(out, frame.view.exposure)
    }

    /// The light of everything, and how much that would be if there were no shadows.
    fn lights(
        &self,
        s: Surface,
        lamps: u32,
        frame: &Frame,
        sheet: &[Vec3],
        shadows: &Shadows,
    ) -> [Shine; 2] {
        let flat = if self.front { self.flat } else { -self.flat };
        let shader = Shader::new(s);
        let around = match frame.around {
            Some((_, strength, turn)) => shader.around(sheet, strength, turn),
            None => Shine::default(),
        };
        let (mut out, mut open) = (around, around);
        let noise = noise(self.pixel);
        for (i, lamp) in frame.lamps.iter().enumerate() {
            if lamps >> i & 1 == 0 {
                continue;
            }
            let own = shader.lamp(lamp);
            if own != Shine::default() {
                out = out.plus(own, shadows.light(lamp, s.at, flat, noise));
                open = open.plus(own, 1.0);
            }
        }
        [out, open]
    }

    /// How much darker shadows make white paper here on a screen, from 0 to 1.
    fn darkness(
        &self,
        m: &Material,
        lamps: u32,
        frame: &Frame,
        sheet: &[Vec3],
        shadows: &Shadows,
    ) -> f32 {
        if m.plain {
            return 0.0;
        }
        let paper = Surface {
            roughness: 1.0,
            metal: 0.0,
            reflection: 0.0,
            coat: 0.0,
            ..self.surface(m, frame, Vec3::ONE, None, 1.0)
        };
        let [lit, open] = self
            .lights(paper, lamps, frame, sheet, shadows)
            .map(|s| s.diffuse.dot(vec3(0.2126, 0.7152, 0.0722)));
        if open > 0.0 {
            1.0 - to_srgb((lit / open).clamp(0.0, 1.0))
        } else {
            0.0
        }
    }
}

/// A number from 0 to 1 for each pixel, such that all that are next to each other differ: Jimenez, "Next Generation Post
/// Processing in Call of Duty: Advanced Warfare", 2014.
fn noise([x, y]: [u32; 2]) -> f32 {
    let fract = |v: f32| v - floor(v);
    fract(52.982_918 * fract(0.067_110_56 * x as f32 + 0.005_837_15 * y as f32))
}

/// What is behind everything, in the direction of a pixel.
pub(crate) fn background(
    frame: &Frame,
    sheet: &[Vec3],
    direction: Vec3,
    roughness: f32,
) -> [f32; 4] {
    let Some((_, strength, (sin, cos))) = frame.around else {
        return [0.0, 0.0, 0.0, 1.0];
    };
    let d = direction;
    let d = vec3(d.x * cos - d.z * sin, d.y, d.x * sin + d.z * cos).normalized();
    let light = Shine {
        diffuse: reflected(sheet, d, roughness) * (strength * frame.view.exposure),
        mirrored: Vec3::ZERO,
    };
    pixel(light, Vec3::ZERO, 1.0, false, false)
}
