//! Pictures on surfaces, packed so that a material needs three at most.

use std::sync::{Arc, OnceLock};

use crate::Error;
use crate::math::{Vec3, to_linear, to_srgb, vec3};
use crate::mesh::new_id;

/// A picture as it comes from a file: rows from top to bottom, without gaps.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Picture {
    /// Pixels per row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
    /// Red, green, blue and opacity, which the others aren't multiplied with.
    pub pixels: Vec<[u8; 4]>,
}

impl Picture {
    /// The most pixels to a side: what every graphics device can use.
    pub const LARGEST: u32 = 4096;

    fn check(&self) -> Result<(), Error> {
        let count = u64::from(self.width) * u64::from(self.height);
        if count == 0 || count != self.pixels.len() as u64 {
            return Err(Error::Damaged("a picture has the wrong number of pixels"));
        }
        if self.width.max(self.height) > Self::LARGEST {
            return Err(Error::TooLarge("a picture"));
        }
        Ok(())
    }

    /// One of its channels at a place, from 0 to 1, between its pixels.
    fn between(&self, u: f32, v: f32) -> [f32; 4] {
        let split = |t: f32, size: u32| {
            let p = (t * size as f32 - 0.5).clamp(0.0, (size - 1) as f32);
            let i = p as u32;
            (i, (i + 1).min(size - 1), p - i as f32)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (split(u, self.width), split(v, self.height));
        let at = |x: u32, y: u32| self.pixels[(y * self.width + x) as usize].map(f32::from);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|i| {
            let (top, bottom) = (a[i] + (b[i] - a[i]) * fx, c[i] + (d[i] - c[i]) * fx);
            (top + (bottom - top) * fy) / 255.0
        })
    }

    /// The pixel at the same place in a picture of another size.
    fn same_place(&self, x: u32, y: u32, size: (u32, u32)) -> [f32; 4] {
        if size == (self.width, self.height) {
            return self.pixels[(y * self.width + x) as usize].map(|v| f32::from(v) / 255.0);
        }
        self.between(
            (x as f32 + 0.5) / size.0 as f32,
            (y as f32 + 0.5) / size.1 as f32,
        )
    }

    /// With each pixel twice, the second time mirrored, for textures that change direction where they repeat. Their places
    /// have to be halved.
    ///
    /// # Errors
    /// If the result would be too large.
    pub fn mirrored(&self, right: bool, down: bool) -> Result<Self, Error> {
        self.check()?;
        let (width, height) = (
            self.width << u32::from(right),
            self.height << u32::from(down),
        );
        if width.max(height) > Self::LARGEST {
            return Err(Error::TooLarge("a mirrored picture"));
        }
        let back = |i: u32, size: u32| if i < size { i } else { 2 * size - 1 - i };
        let pixels = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (x, y) = (back(x, self.width), back(y, self.height));
                self.pixels[(y * self.width + x) as usize]
            })
            .collect();
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}

/// What the numbers in a texture mean. This decides how smaller versions are made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Meaning {
    /// Colors in sRGB, with opacity.
    Color,
    /// The first two numbers of a normal, roughness, and how much it is metal.
    Relief,
    /// Light in sRGB, and how much of what is around can be seen from there.
    Glow,
}

/// One size of a texture.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Level {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
}

/// A picture that is ready to be put on surfaces. It doesn't change, so many materials can share one.
pub struct Texture {
    id: u64,
    pub(crate) levels: Vec<Level>,
    /// Whether it repeats beyond its edges. Otherwise the outermost pixels continue.
    pub(crate) repeat: bool,
    /// Whether to show it with sharp pixels.
    pub(crate) sharp: bool,
}

impl std::fmt::Debug for Texture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Level { width, height, .. } = self.levels[0];
        write!(f, "Texture({width} x {height})")
    }
}

/// How a texture is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// Whether it repeats beyond its edges. Otherwise the outermost pixels continue.
    pub repeat: bool,
    /// Whether to show it with sharp pixels.
    pub sharp: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            repeat: true,
            sharp: false,
        }
    }
}

/// The values of all bytes in linear light.
fn linear_bytes() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| to_linear(i as f32 / 255.0)))
}

/// The linear value of a color between 0 and 1.
pub(crate) fn linear(v: f32) -> f32 {
    let table = linear_bytes();
    let p = v.clamp(0.0, 1.0) * 255.0;
    let i = p as usize;
    // Exact at whole bytes. Between them graphics devices interpolate before they convert, so that has to be done here too.
    if i as f32 == p {
        return table[i];
    }
    to_linear(v.clamp(0.0, 1.0))
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The byte of sRGB for linear light.
fn srgb_byte(v: f32) -> u8 {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    const STEPS: f32 = 8191.0;
    // By the square root, because dark colors need smaller steps.
    let table = TABLE.get_or_init(|| {
        let value = |i: u32| (i as f32 / STEPS) * (i as f32 / STEPS);
        (0..=STEPS as u32)
            .map(|i| byte(to_srgb(value(i))))
            .collect()
    });
    table[(v.clamp(0.0, 1.0).sqrt() * STEPS + 0.5) as usize]
}

/// The normal that two bytes stand for.
pub(crate) fn unpack_normal(x: f32, y: f32) -> Vec3 {
    // 128 is exactly 0, so that flat places stay flat.
    let (x, y) = ((x * 255.0 - 128.0) / 127.0, (y * 255.0 - 128.0) / 127.0);
    vec3(x, y, (1.0 - x * x - y * y).max(0.0).sqrt())
}

fn pack_normal(n: Vec3) -> [u8; 2] {
    [n.x, n.y].map(|v| (v.clamp(-1.0, 1.0) * 127.0 + 128.5) as u8)
}

impl Meaning {
    /// The average of some pixels.
    fn average(self, pixels: [[u8; 4]; 4]) -> [u8; 4] {
        let table = linear_bytes();
        let light = |p: [u8; 4], i: usize| table[usize::from(p[i])];
        let mean = |i: usize| pixels.iter().map(|p| f32::from(p[i])).sum::<f32>() * 0.25;
        match self {
            Self::Color => {
                if pixels[1..].iter().all(|p| *p == pixels[0]) {
                    return pixels[0];
                }
                // What can't be seen has no say in the color, unless nothing can be seen.
                let total: f32 = pixels.iter().map(|p| f32::from(p[3])).sum();
                let color = |i: usize| {
                    let sum: f32 = if total > 0.0 {
                        pixels.iter().map(|&p| light(p, i) * f32::from(p[3])).sum()
                    } else {
                        pixels.iter().map(|&p| light(p, i)).sum()
                    };
                    srgb_byte(sum / if total > 0.0 { total } else { 4.0 })
                };
                [color(0), color(1), color(2), (total * 0.25 + 0.5) as u8]
            }
            Self::Glow => {
                let color =
                    |i: usize| srgb_byte(pixels.iter().map(|&p| light(p, i)).sum::<f32>() * 0.25);
                [color(0), color(1), color(2), (mean(3) + 0.5) as u8]
            }
            Self::Relief => {
                let mut normal = Vec3::ZERO;
                let mut spread = 0.0;
                for p in pixels {
                    let [x, y, rough, _] = p.map(|v| f32::from(v) / 255.0);
                    normal += unpack_normal(x, y) * 0.25;
                    let a = rough * rough;
                    spread += a * a * 0.25;
                }
                // Normals that differ within a pixel make it look rougher. Toksvig, "Mipmapping Normal Maps", 2005, with
                // the width of the lobe that has the same mean.
                let length = normal.length().clamp(1e-3, 1.0);
                spread = (spread + 2.0 * (1.0 - length) / length).min(1.0);
                let [x, y] = pack_normal(normal * (1.0 / length));
                [x, y, byte(spread.sqrt().sqrt()), (mean(3) + 0.5) as u8]
            }
        }
    }
}

impl Texture {
    pub(crate) fn new(
        size: (u32, u32),
        pixels: Vec<[u8; 4]>,
        look: Look,
        meaning: Meaning,
    ) -> Arc<Self> {
        let mut levels = vec![Level {
            width: size.0,
            height: size.1,
            pixels,
        }];
        while !look.sharp {
            let from = &levels[levels.len() - 1];
            if from.width == 1 && from.height == 1 {
                break;
            }
            levels.push(from.half(look.repeat, meaning));
        }
        Arc::new(Self {
            id: new_id(),
            levels,
            repeat: look.repeat,
            sharp: look.sharp,
        })
    }

    /// A number that no other texture of this program has.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Pixels per row, and number of rows.
    pub fn size(&self) -> (u32, u32) {
        (self.levels[0].width, self.levels[0].height)
    }

    /// The four numbers at a place, from 0 to 1, as a graphics device would give them. `level` counts how often it was
    /// halved.
    pub(crate) fn sample(&self, uv: [f32; 2], level: f32) -> [f32; 4] {
        if self.sharp {
            let l = &self.levels[0];
            let (x, y) = (uv[0] * l.width as f32, uv[1] * l.height as f32);
            return l.get(x.floor() as i32, y.floor() as i32, self.repeat);
        }
        let level = level.clamp(0.0, (self.levels.len() - 1) as f32);
        let i = level as usize;
        let f = level - i as f32;
        let a = self.levels[i].between(uv, self.repeat);
        if f == 0.0 {
            return a;
        }
        let b = self.levels[i + 1].between(uv, self.repeat);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
    }
}

impl Level {
    fn get(&self, x: i32, y: i32, repeat: bool) -> [f32; 4] {
        let wrap = |i: i32, size: u32| {
            let size = size as i32;
            if (0..size).contains(&i) {
                i
            } else if repeat {
                i.rem_euclid(size)
            } else {
                i.clamp(0, size - 1)
            }
        };
        let (x, y) = (wrap(x, self.width), wrap(y, self.height));
        self.pixels[(y * self.width as i32 + x) as usize].map(|v| f32::from(v) * (1.0 / 255.0))
    }

    fn between(&self, uv: [f32; 2], repeat: bool) -> [f32; 4] {
        // Whole repetitions change nothing, and small numbers are exact.
        let place = |t: f32, size: u32| {
            let t = if repeat {
                t - t.floor()
            } else {
                t.clamp(-1.0, 2.0)
            };
            t * size as f32 - 0.5
        };
        let (x, y) = (place(uv[0], self.width), place(uv[1], self.height));
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let at = |dx: i32, dy: i32| self.get(x0 as i32 + dx, y0 as i32 + dy, repeat);
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        std::array::from_fn(|i| {
            let (top, bottom) = (a[i] + (b[i] - a[i]) * fx, c[i] + (d[i] - c[i]) * fx);
            top + (bottom - top) * fy
        })
    }

    /// Half as large, rounded down, which is what graphics devices expect.
    fn half(&self, repeat: bool, meaning: Meaning) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let next = |i: u32, size: u32| {
            if i + 1 < size {
                i + 1
            } else if repeat {
                0
            } else {
                i
            }
        };
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let y0 = (y * 2).min(self.height - 1);
            let rows = [y0, next(y0, self.height)].map(|y| (y * self.width) as usize);
            for x in 0..width {
                let x0 = (x * 2).min(self.width - 1);
                let columns = [x0, next(x0, self.width)].map(|x| x as usize);
                pixels.push(meaning.average([
                    self.pixels[rows[0] + columns[0]],
                    self.pixels[rows[0] + columns[1]],
                    self.pixels[rows[1] + columns[0]],
                    self.pixels[rows[1] + columns[1]],
                ]));
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

/// Pictures that say how a surface differs from place to place. All of them lie on it in the same way.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pictures<'a> {
    /// Color in sRGB, with opacity.
    pub color: Option<&'a Picture>,
    /// Directions of the surface: red to the right, green up, blue outwards.
    pub normal: Option<&'a Picture>,
    /// How rough it is, in green, and how much of it is metal, in blue.
    pub rough_metal: Option<&'a Picture>,
    /// How much of what is around can be seen, in red.
    pub occlusion: Option<&'a Picture>,
    /// Light that it gives off, in sRGB.
    pub glow: Option<&'a Picture>,
}

/// Where a texture lies on a surface.
#[derive(Clone, Debug)]
pub struct Laid {
    /// The texture.
    pub(crate) texture: Arc<Texture>,
    /// Takes places of vertices to places in the texture, in two rows.
    pub rows: [[f32; 3]; 2],
    /// Whether it uses the second places that vertices have.
    pub second: bool,
}

impl Laid {
    /// Where the vertices say.
    pub fn new(texture: Arc<Texture>) -> Self {
        Self {
            texture,
            rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            second: false,
        }
    }

    /// The place in the texture for the places of a vertex.
    pub(crate) fn place(&self, uv: [f32; 4]) -> [f32; 2] {
        let (u, v) = if self.second {
            (uv[2], uv[3])
        } else {
            (uv[0], uv[1])
        };
        self.rows.map(|r| r[0] * u + r[1] * v + r[2])
    }
}

/// The textures of a material.
#[derive(Clone, Debug, Default)]
pub struct Textures {
    /// Color and opacity. If `color_has_occlusion`, the latter is occlusion.
    pub color: Option<Laid>,
    /// Normals, roughness and metal.
    pub relief: Option<Laid>,
    /// Light and occlusion.
    pub glow: Option<Laid>,
    /// Whether there were normals. Otherwise the surface is as smooth as the mesh.
    pub(crate) uneven: bool,
    /// Whether occlusion is in the place of opacity.
    pub(crate) color_has_occlusion: bool,
}

/// The larger size of two pictures that go into one texture.
fn common_size(pictures: &[Option<&Picture>]) -> Result<Option<(u32, u32)>, Error> {
    let mut size = None;
    for p in pictures.iter().flatten() {
        p.check()?;
        let (w, h) = size.unwrap_or((1, 1));
        size = Some((w.max(p.width), h.max(p.height)));
    }
    Ok(size)
}

fn pixels(size: (u32, u32), at: impl Fn(u32, u32) -> [u8; 4]) -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity(size.0 as usize * size.1 as usize);
    for y in 0..size.1 {
        out.extend((0..size.0).map(|x| at(x, y)));
    }
    out
}

/// Normals, roughness and metal in one texture. Any of both pictures may be missing.
pub(crate) fn relief(
    normal: Option<&Picture>,
    rough_metal: Option<&Picture>,
    look: Look,
) -> Result<Option<Arc<Texture>>, Error> {
    let Some(size) = common_size(&[normal, rough_metal])? else {
        return Ok(None);
    };
    let pixels = pixels(size, |x, y| {
        let [x_normal, y_normal] = normal.map_or([128; 2], |p| {
            let [r, g, b, _] = p.same_place(x, y, size);
            // Files differ in what exactly stands for 0: 127 or 128.
            let flat = |v: f32| {
                let v = v * 255.0;
                if (126.99..=128.01).contains(&v) {
                    0.0
                } else {
                    v / 127.5 - 1.0
                }
            };
            pack_normal(vec3(flat(r), flat(g), b * 2.0 - 1.0).normalized_or(Vec3::Z))
        });
        let [rough, metal] = rough_metal.map_or([255; 2], |p| {
            let [_, g, b, _] = p.same_place(x, y, size);
            [byte(g), byte(b)]
        });
        [x_normal, y_normal, rough, metal]
    });
    Ok(Some(Texture::new(size, pixels, look, Meaning::Relief)))
}

/// Light and occlusion in one texture. Any of both pictures may be missing.
pub(crate) fn glow(
    glow: Option<&Picture>,
    occlusion: Option<&Picture>,
    look: Look,
) -> Result<Option<Arc<Texture>>, Error> {
    let Some(size) = common_size(&[glow, occlusion])? else {
        return Ok(None);
    };
    let pixels = pixels(size, |x, y| {
        let [r, g, b, _] = glow.map_or([1.0; 4], |p| p.same_place(x, y, size));
        let open = occlusion.map_or(1.0, |p| p.same_place(x, y, size)[0]);
        [r, g, b, open].map(byte)
    });
    Ok(Some(Texture::new(size, pixels, look, Meaning::Glow)))
}

/// Color, with opacity or occlusion.
pub(crate) fn color(
    color: Option<&Picture>,
    occlusion: Option<&Picture>,
    look: Look,
) -> Result<Option<Arc<Texture>>, Error> {
    let Some(size) = common_size(&[color, occlusion])? else {
        return Ok(None);
    };
    let Some(open) = occlusion else {
        let color = color.expect("one of both is there");
        let pixels = color.pixels.clone();
        return Ok(Some(Texture::new(size, pixels, look, Meaning::Color)));
    };
    let pixels = pixels(size, |x, y| {
        let [r, g, b, _] = color.map_or([1.0; 4], |p| p.same_place(x, y, size));
        [r, g, b, open.same_place(x, y, size)[0]].map(byte)
    });
    // Occlusion isn't opacity: colors count the same whatever it is, as with light.
    Ok(Some(Texture::new(size, pixels, look, Meaning::Glow)))
}

impl Textures {
    /// Packs pictures. If the material is `opaque`, the opacity of `color` doesn't count.
    ///
    /// # Errors
    /// If the size of a picture doesn't match its pixels or is more than [`Picture::LARGEST`].
    pub fn pack(pictures: &Pictures, opaque: bool, look: Look) -> Result<Self, Error> {
        let has_occlusion = pictures.occlusion.is_some();
        // Two textures are better than three.
        let color_has_occlusion = opaque && has_occlusion && pictures.glow.is_none();
        let (with_color, with_glow) = if color_has_occlusion {
            (pictures.occlusion, None)
        } else {
            (None, pictures.occlusion)
        };
        Ok(Self {
            color: color(pictures.color, with_color, look)?.map(Laid::new),
            relief: relief(pictures.normal, pictures.rough_metal, look)?.map(Laid::new),
            glow: glow(pictures.glow, with_glow, look)?.map(Laid::new),
            uneven: pictures.normal.is_some(),
            color_has_occlusion,
        })
    }

    /// Changes where all of them lie: turned, so many times repeated, and moved.
    pub fn lay(&mut self, repeat: [f32; 2], degrees: f32, at: [f32; 2]) {
        let (sin, cos) = crate::math::sin_cos(f64::from(degrees));
        let (sin, cos) = (sin as f32, cos as f32);
        let rows = [
            [cos * repeat[0], sin * repeat[1], at[0]],
            [-sin * repeat[0], cos * repeat[1], at[1]],
        ];
        let all = [&mut self.color, &mut self.relief, &mut self.glow];
        for laid in all.into_iter().flatten() {
            laid.rows = rows;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Picture {
        Picture {
            width,
            height,
            pixels: pixels((width, height), at),
        }
    }

    #[test]
    fn smaller_versions() {
        // Black and white are gray in linear light, not in sRGB.
        let stripes = picture(
            4,
            4,
            |x, _| if x % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] },
        );
        let t = color(Some(&stripes), None, Look::default())
            .unwrap()
            .unwrap();
        assert_eq!(t.levels.len(), 3);
        assert_eq!(t.levels[2].pixels, [[188, 188, 188, 255]]);
        // What is transparent doesn't darken what isn't.
        let holes = picture(
            2,
            2,
            |x, _| if x == 0 { [0; 4] } else { [200, 100, 50, 255] },
        );
        let t = color(Some(&holes), None, Look::default()).unwrap().unwrap();
        let [r, g, b, a] = t.levels[1].pixels[0];
        assert!(r.abs_diff(200) <= 1 && g.abs_diff(100) <= 1 && b.abs_diff(50) <= 1);
        assert_eq!(a, 128);
        let odd = color(Some(&picture(5, 3, |_, _| [9; 4])), None, Look::default());
        let sizes: Vec<_> = odd
            .unwrap()
            .unwrap()
            .levels
            .iter()
            .map(|l| (l.width, l.height))
            .collect();
        assert_eq!(sizes, [(5, 3), (2, 1), (1, 1)]);
    }

    #[test]
    fn normals_that_differ_look_rough() {
        let bumps = picture(2, 2, |x, _| [if x == 0 { 218 } else { 38 }, 128, 218, 255]);
        let smooth = picture(2, 2, |_, _| [0, 26, 0, 255]);
        let t = relief(Some(&bumps), Some(&smooth), Look::default());
        let t = t.unwrap().unwrap();
        let [x, y, rough, _] = t.levels[1].pixels[0];
        assert!(x.abs_diff(128) <= 1 && y == 128, "{x} {y}");
        assert!(rough > 200, "{rough}");
        let flat = picture(2, 2, |_, _| [127, 127, 255, 255]);
        let t = relief(Some(&flat), Some(&smooth), Look::default());
        assert_eq!(t.unwrap().unwrap().levels[1].pixels[0], [128, 128, 26, 0]);
    }

    #[test]
    fn packing() {
        let white = picture(2, 2, |_, _| [255; 4]);
        let dark = picture(4, 1, |_, _| [51, 0, 0, 255]);
        let pictures = Pictures {
            color: Some(&white),
            occlusion: Some(&dark),
            ..Pictures::default()
        };
        let packed = Textures::pack(&pictures, true, Look::default()).unwrap();
        assert!(packed.color_has_occlusion && packed.glow.is_none());
        let t = &packed.color.unwrap().texture;
        assert_eq!(t.size(), (4, 2));
        assert_eq!(t.levels[0].pixels[0], [255, 255, 255, 51]);
        // Opacity needs its place.
        let packed = Textures::pack(&pictures, false, Look::default()).unwrap();
        assert!(!packed.color_has_occlusion);
        let t = &packed.glow.unwrap().texture;
        assert_eq!(t.levels[0].pixels[0], [255, 255, 255, 51]);
        let mut wrong = white.clone();
        wrong.pixels.pop();
        assert!(color(Some(&wrong), None, Look::default()).is_err());
    }

    #[test]
    fn looking_between_pixels() {
        let two = picture(2, 1, |x, _| [if x == 0 { 0 } else { 255 }, 0, 0, 255]);
        let look = |repeat, sharp| Look { repeat, sharp };
        let red = |t: &Texture, u: f32| t.sample([u, 0.5], 0.0)[0];
        let t = color(Some(&two), None, look(false, false))
            .unwrap()
            .unwrap();
        for (u, right) in [
            (0.25, 0.0),
            (0.5, 0.5),
            (0.75, 1.0),
            (3.0, 1.0),
            (-1.0, 0.0),
        ] {
            assert!((red(&t, u) - right).abs() < 1e-6, "{u}");
        }
        let t = color(Some(&two), None, look(true, false)).unwrap().unwrap();
        for (u, right) in [(1.25, 0.0), (0.0, 0.5), (-0.25, 1.0), (7.5, 0.5)] {
            assert!((red(&t, u) - right).abs() < 1e-5, "{u}");
        }
        let t = color(Some(&two), None, look(true, true)).unwrap().unwrap();
        for (u, right) in [(0.49, 0.0), (0.51, 1.0), (-0.01, 1.0)] {
            assert_eq!(red(&t, u), right);
        }
    }

    #[test]
    fn mirrors() {
        let p = picture(2, 1, |x, _| [x as u8, 0, 0, 255]);
        let m = p.mirrored(true, true).unwrap();
        assert_eq!((m.width, m.height), (4, 2));
        let reds: Vec<u8> = m.pixels.iter().map(|p| p[0]).collect();
        assert_eq!(reds, [0, 1, 1, 0, 0, 1, 1, 0]);
    }
}
