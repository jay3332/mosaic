//! Pictures on surfaces, packed so that a material needs three at most.

use std::sync::{Arc, OnceLock};

use crate::Error;
use crate::math::{Vec3, floor, to_linear, to_srgb, vec3};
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
    /// The most pixels to a side: what nearly every graphics device can use, though OpenGL ES 3.0 only promises 2048.
    pub const LARGEST: u32 = 4096;

    /// A white spot that gets less towards its edge, `size` pixels wide and high: for particles.
    pub fn spot(size: u32) -> Self {
        let size = size.clamp(1, Self::LARGEST);
        let to = |v: u32| (v as f32 + 0.5) / size as f32 * 2.0 - 1.0;
        let pixels = pixels((size, size), |x, y| {
            let (x, y) = (to(x), to(y));
            let k = (1.0 - x * x - y * y).max(0.0);
            [255, 255, 255, byte(k * k * (3.0 - 2.0 * k))]
        });
        Self {
            width: size,
            height: size,
            pixels,
        }
    }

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

    /// From a file: PNG or JPEG, or another format that `mosaic_image` was built with. The numbers are those of the file,
    /// whatever color profile it has. Halved until it isn't too large.
    ///
    /// # Errors
    /// If the file can't be decoded, or has more than 2^26 pixels: 8192 by 8192.
    #[cfg(feature = "gltf")]
    pub fn decode(file: &[u8]) -> Result<Self, Error> {
        Self::decode_up_to(file, u64::MAX).map(Self::small_enough)
    }

    /// The same if it has at most so many pixels, but with all of them.
    #[cfg(feature = "gltf")]
    pub(crate) fn decode_up_to(file: &[u8], most: u64) -> Result<Self, Error> {
        let options = mosaic_image::Options {
            raw: true,
            max_pixels: most.min(1 << 26),
            ..mosaic_image::Options::default()
        };
        let raw = mosaic_image::decode(file, options).map_err(|e| match e {
            mosaic_image::Error::TooLarge | mosaic_image::Error::OutOfMemory => {
                Error::TooLarge("a picture")
            }
            e => Error::Unsupported(format!("a picture: {e}")),
        })?;
        Ok(Self {
            width: raw.width,
            height: raw.height,
            pixels: raw.data.as_chunks().0.to_vec(),
        })
    }

    /// Halved until it isn't too large.
    #[cfg(feature = "gltf")]
    pub(crate) fn small_enough(mut self) -> Self {
        while self.width.max(self.height) > Self::LARGEST {
            self = self.halved();
        }
        self
    }

    /// Half as wide and high, with averages.
    #[cfg(feature = "gltf")]
    fn halved(&self) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let at = |x: u32, y: u32| {
            let (x, y) = (x.min(self.width - 1), y.min(self.height - 1));
            self.pixels[(y * self.width + x) as usize].map(u16::from)
        };
        let pixels = pixels((width, height), |x, y| {
            let (x, y) = (x * 2, y * 2);
            let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            std::array::from_fn(|i| ((four.iter().map(|p| p[i]).sum::<u16>() + 2) >> 2) as u8)
        });
        Self {
            width,
            height,
            pixels,
        }
    }

    /// The averages of its four numbers, from 0 to 1.
    #[cfg(feature = "gltf")]
    pub(crate) fn mean(&self) -> [f32; 4] {
        let mut sums = [0_u64; 4];
        for p in &self.pixels {
            for (sum, v) in sums.iter_mut().zip(p) {
                *sum += u64::from(*v);
            }
        }
        let count = self.pixels.len().max(1) as f64 * 255.0;
        sums.map(|s| (s as f64 / count) as f32)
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
}

/// What the numbers in a texture mean. This decides how smaller versions are made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Meaning {
    /// Colors in sRGB, with opacity.
    Color,
    /// The same if the opacity doesn't count.
    Solid,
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
    /// What is beyond its edges.
    pub(crate) edges: [Edge; 2],
    /// Whether to show it with sharp pixels.
    pub(crate) sharp: bool,
}

impl std::fmt::Debug for Texture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Level { width, height, .. } = self.levels[0];
        write!(f, "Texture({width} x {height})")
    }
}

/// What is beyond the edges of a texture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Edge {
    /// The outermost pixels continue.
    Hold,
    /// It begins again.
    Repeat,
    /// It goes back, and then begins again.
    Mirror,
}

impl Edge {
    /// The pixel that is there, for any whole number.
    fn wrap(self, i: i32, size: i32) -> i32 {
        if (0..size).contains(&i) {
            return i;
        }
        match self {
            Self::Hold => i.clamp(0, size - 1),
            Self::Repeat => i.rem_euclid(size),
            Self::Mirror => {
                let i = i.rem_euclid(2 * size);
                i.min(2 * size - 1 - i)
            }
        }
    }

    /// A place near the texture that looks the same, because small numbers are exact.
    fn near(self, t: f32) -> f32 {
        match self {
            Self::Hold => t.clamp(-1.0, 2.0),
            Self::Repeat => t - floor(t),
            Self::Mirror => t - 2.0 * floor(t * 0.5),
        }
    }
}

/// How a texture is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Look {
    /// What is beyond its edges: to the sides, and above and below.
    pub edges: [Edge; 2],
    /// Whether to show it with sharp pixels.
    pub sharp: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            edges: [Edge::Repeat; 2],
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
    /// The average of some pixels, each with how much it counts, which is 1 together.
    fn average<const N: usize>(self, pixels: [([u8; 4], f32); N]) -> [u8; 4] {
        let table = linear_bytes();
        let light = |p: [u8; 4], i: usize| table[usize::from(p[i])];
        let even = |i: usize| pixels.iter().map(|&(p, k)| light(p, i) * k).sum::<f32>();
        let mean = |i: usize| pixels.iter().map(|(p, k)| f32::from(p[i]) * k).sum::<f32>();
        match self {
            Self::Color | Self::Solid => {
                if pixels[1..].iter().all(|(p, _)| *p == pixels[0].0) {
                    return pixels[0].0;
                }
                // What can't be seen has no say in the color, unless nothing can be seen.
                let seen = |p: [u8; 4]| {
                    if self == Self::Solid {
                        255.0
                    } else {
                        f32::from(p[3])
                    }
                };
                let total = pixels.iter().map(|&(p, k)| seen(p) * k).sum::<f32>();
                let color = |i: usize| {
                    if total == 0.0 {
                        return srgb_byte(even(i));
                    }
                    let parts = pixels.iter().map(|&(p, k)| light(p, i) * (seen(p) * k));
                    srgb_byte(parts.sum::<f32>() / total)
                };
                [color(0), color(1), color(2), (total + 0.5) as u8]
            }
            Self::Glow => {
                let color = |i: usize| srgb_byte(even(i));
                [color(0), color(1), color(2), (mean(3) + 0.5) as u8]
            }
            Self::Relief => {
                let mut normal = Vec3::ZERO;
                let mut spread = 0.0;
                for (p, k) in pixels {
                    let [x, y, rough, _] = p.map(|v| f32::from(v) / 255.0);
                    normal += unpack_normal(x, y) * k;
                    let a = rough * rough;
                    spread += a * a * k;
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
        if !look.sharp {
            while let Some(from) = levels.last()
                && (from.width, from.height) != (1, 1)
            {
                levels.push(from.half(meaning));
            }
        }
        Arc::new(Self {
            id: new_id(),
            levels,
            edges: look.edges,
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

    /// How it is looked at.
    pub const fn look(&self) -> Look {
        Look {
            edges: self.edges,
            sharp: self.sharp,
        }
    }

    /// The four numbers at a place, from 0 to 1, as a graphics device would give them. `level` counts how often it was
    /// halved.
    pub(crate) fn sample(&self, uv: [f32; 2], level: f32) -> [f32; 4] {
        if self.sharp {
            let l = &self.levels[0];
            let (x, y) = (uv[0] * l.width as f32, uv[1] * l.height as f32);
            return l.get(floor(x) as i32, floor(y) as i32, self.edges);
        }
        let level = level.clamp(0.0, (self.levels.len() - 1) as f32);
        let i = level as usize;
        let f = level - i as f32;
        let a = self.levels[i].between(uv, self.edges);
        if f == 0.0 {
            return a;
        }
        let b = self.levels[i + 1].between(uv, self.edges);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
    }
}

/// Which pixels of a row come together in one of a row that is half as long, and how much each of them counts. The third one is
/// for odd sizes, where each new pixel has a bit more than two old ones: otherwise the last one would be left out every time.
fn merged(size: u32, i: u32) -> [(u32, f32); 3] {
    let half = size / 2;
    if half == 0 || size % 2 == 0 {
        let next = (i * 2 + 1).min(size - 1);
        return [(i * 2, 0.5), (next, 0.5), (next, 0.0)];
    }
    let part = |n: u32| n as f32 / size as f32;
    [
        (i * 2, part(half - i)),
        (i * 2 + 1, part(half)),
        (i * 2 + 2, part(i + 1)),
    ]
}

impl Level {
    fn get(&self, x: i32, y: i32, edges: [Edge; 2]) -> [f32; 4] {
        let x = edges[0].wrap(x, self.width as i32);
        let y = edges[1].wrap(y, self.height as i32);
        self.pixels[(y * self.width as i32 + x) as usize].map(|v| f32::from(v) * (1.0 / 255.0))
    }

    fn between(&self, uv: [f32; 2], edges: [Edge; 2]) -> [f32; 4] {
        let place = |i: usize, size: u32| edges[i].near(uv[i]) * size as f32 - 0.5;
        let (x, y) = (place(0, self.width), place(1, self.height));
        let (x0, y0) = (floor(x), floor(y));
        let (fx, fy) = (x - x0, y - y0);
        let at = |dx: i32, dy: i32| self.get(x0 as i32 + dx, y0 as i32 + dy, edges);
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        std::array::from_fn(|i| {
            let (top, bottom) = (a[i] + (b[i] - a[i]) * fx, c[i] + (d[i] - c[i]) * fx);
            top + (bottom - top) * fy
        })
    }

    /// Half as large, rounded down, which is what graphics devices expect.
    fn half(&self, meaning: Meaning) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let columns: Vec<_> = (0..width).map(|x| merged(self.width, x)).collect();
        let is_odd = |size: u32| size > 1 && size % 2 == 1;
        let three = is_odd(self.width) || is_odd(self.height);
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let rows = merged(self.height, y);
            for columns in &columns {
                let at = |x: usize, y: usize| {
                    let ((x, across), (y, down)) = (columns[x], rows[y]);
                    let pixel = self.pixels[(y * self.width + x) as usize];
                    (pixel, across * down)
                };
                pixels.push(if three {
                    meaning.average::<9>(std::array::from_fn(|i| at(i % 3, i / 3)))
                } else {
                    meaning.average::<4>(std::array::from_fn(|i| at(i % 2, i / 2)))
                });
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
    /// The texture that lies there.
    pub const fn texture(&self) -> &Arc<Texture> {
        &self.texture
    }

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

/// Color, with opacity or occlusion. If the material is `opaque`, the opacity doesn't count.
pub(crate) fn color(
    color: Option<&Picture>,
    occlusion: Option<&Picture>,
    opaque: bool,
    look: Look,
) -> Result<Option<Arc<Texture>>, Error> {
    let Some(size) = common_size(&[color, occlusion])? else {
        return Ok(None);
    };
    let Some(open) = occlusion else {
        let color = color.expect("one of both is there");
        let pixels = color.pixels.clone();
        let meaning = if opaque {
            Meaning::Solid
        } else {
            Meaning::Color
        };
        return Ok(Some(Texture::new(size, pixels, look, meaning)));
    };
    let pixels = pixels(size, |x, y| {
        let [r, g, b, _] = color.map_or([1.0; 4], |p| p.same_place(x, y, size));
        [r, g, b, open.same_place(x, y, size)[0]].map(byte)
    });
    // Occlusion isn't opacity: colors count the same whatever it is, as with light.
    Ok(Some(Texture::new(size, pixels, look, Meaning::Glow)))
}

/// Color, in sRGB, and opacity of something if a share of the light that isn't reflected goes through it. Where it isn't
/// there at all, light goes past it and keeps its own color.
#[cfg(feature = "gltf")]
pub(crate) fn as_glass([r, g, b, a]: [f32; 4], share: f32) -> [f32; 4] {
    let past = share * (1.0 - a);
    let lighter = |v: f32| v + (1.0 - v) * past;
    [lighter(r), lighter(g), lighter(b), a * (1.0 - share)]
}

/// Color of something that light goes through where `through` is red, as much as `factor` says at most: see [`as_glass`].
/// `cover` says what the opacity of the color means.
#[cfg(feature = "gltf")]
pub(crate) fn glass(
    color: Option<&Picture>,
    through: Option<&Picture>,
    factor: f32,
    cover: crate::material::Cover,
    look: Look,
) -> Result<Option<Arc<Texture>>, Error> {
    let Some(size) = common_size(&[color, through])? else {
        return Ok(None);
    };
    let pixels = pixels(size, |x, y| {
        let [r, g, b, a] = color.map_or([1.0; 4], |p| p.same_place(x, y, size));
        let through = through.map_or(1.0, |p| p.same_place(x, y, size)[0]);
        use crate::material::Cover;
        let a = match cover {
            Cover::Whole => 1.0,
            // Where there is a hole, reflections stay.
            Cover::Cut(least) => f32::from(a >= least),
            _ => a,
        };
        as_glass([r, g, b, a], factor * through).map(byte)
    });
    Ok(Some(Texture::new(size, pixels, look, Meaning::Color)))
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
            color: color(pictures.color, with_color, opaque, look)?.map(Laid::new),
            relief: relief(pictures.normal, pictures.rough_metal, look)?.map(Laid::new),
            glow: glow(pictures.glow, with_glow, look)?.map(Laid::new),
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
        let t = color(Some(&stripes), None, false, Look::default())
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
        let t = color(Some(&holes), None, false, Look::default())
            .unwrap()
            .unwrap();
        let [r, g, b, a] = t.levels[1].pixels[0];
        assert!(r.abs_diff(200) <= 1 && g.abs_diff(100) <= 1 && b.abs_diff(50) <= 1);
        assert_eq!(a, 128);
        // But where opacity doesn't count, everything is seen.
        let hidden = picture(2, 1, |x, _| [[255, 0, 0, 0], [0, 0, 255, 255]][x as usize]);
        for (opaque, right) in [(true, [188, 0, 188]), (false, [0, 0, 255])] {
            let pictures = Pictures {
                color: Some(&hidden),
                ..Pictures::default()
            };
            let t = Textures::pack(&pictures, opaque, Look::default()).unwrap();
            let [r, g, b, _] = t.color.unwrap().texture.levels[1].pixels[0];
            assert_eq!([r, g, b], right);
        }
        let odd = color(
            Some(&picture(5, 3, |_, _| [9; 4])),
            None,
            false,
            Look::default(),
        );
        let sizes: Vec<_> = odd
            .unwrap()
            .unwrap()
            .levels
            .iter()
            .map(|l| (l.width, l.height))
            .collect();
        assert_eq!(sizes, [(5, 3), (2, 1), (1, 1)]);
    }

    /// Each pixel counts as much as every other in the smallest version, whatever sizes are on the way there.
    #[test]
    fn odd_sizes() {
        for (width, height) in [(3, 1), (1, 3), (50, 50), (63, 1), (37, 21), (1000, 1)] {
            // Black in one corner, and white in the other.
            let all = picture(width, height, |x, y| {
                let v = if x + y < (width + height) / 2 { 0 } else { 255 };
                [v, v, v, 255]
            });
            let count = all.pixels.iter().filter(|p| p[0] > 0).count();
            let right = srgb_byte(count as f32 / all.pixels.len() as f32);
            let t = color(Some(&all), None, false, Look::default())
                .unwrap()
                .unwrap();
            let [is, _, _, a] = t.levels.last().unwrap().pixels[0];
            assert!(
                is.abs_diff(right) <= 2 && a == 255,
                "{width} by {height}: {is}, not {right}"
            );
        }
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
        assert!(color(Some(&wrong), None, false, Look::default()).is_err());
    }

    #[test]
    fn looking_between_pixels() {
        let two = picture(2, 1, |x, _| [if x == 0 { 0 } else { 255 }, 0, 0, 255]);
        let look = |edge, sharp| Look {
            edges: [edge; 2],
            sharp,
        };
        let red = |t: &Texture, u: f32| t.sample([u, 0.5], 0.0)[0];
        let t = color(Some(&two), None, false, look(Edge::Hold, false))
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
        let t = color(Some(&two), None, false, look(Edge::Repeat, false))
            .unwrap()
            .unwrap();
        for (u, right) in [(1.25, 0.0), (0.0, 0.5), (-0.25, 1.0), (7.5, 0.5)] {
            assert!((red(&t, u) - right).abs() < 1e-5, "{u}");
        }
        let t = color(Some(&two), None, false, look(Edge::Repeat, true))
            .unwrap()
            .unwrap();
        for (u, right) in [(0.49, 0.0), (0.51, 1.0), (-0.01, 1.0)] {
            assert_eq!(red(&t, u), right);
        }
    }

    #[test]
    fn beyond_the_edges() {
        let of = |edge: Edge| -> Vec<i32> { (-4..7).map(|i| edge.wrap(i, 3)).collect() };
        assert_eq!(of(Edge::Hold), [0, 0, 0, 0, 0, 1, 2, 2, 2, 2, 2]);
        assert_eq!(of(Edge::Repeat), [2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0]);
        assert_eq!(of(Edge::Mirror), [2, 2, 1, 0, 0, 1, 2, 2, 1, 0, 0]);
        // Each direction has its own.
        let four = picture(2, 2, |x, y| [(x * 100 + y * 50) as u8, 0, 0, 255]);
        let look = Look {
            edges: [Edge::Mirror, Edge::Hold],
            sharp: true,
        };
        let t = color(Some(&four), None, false, look).unwrap().unwrap();
        let red = |u, v| byte(t.sample([u, v], 0.0)[0]);
        assert_eq!([red(0.2, 0.2), red(0.8, 0.8)], [0, 150]);
        assert_eq!([red(1.2, 1.2), red(1.8, -0.8)], [150, 0]);
    }
}
