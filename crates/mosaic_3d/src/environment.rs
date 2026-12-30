//! Light that comes from all around.
//!
//! All directions are unfolded onto a square: Cigolle and others, "A Survey of Efficient Representations for Independent
//! Unit Vectors", 2014. Several of these squares, for surfaces from smooth to rough, lie side by side on a *sheet*, which
//! graphics devices get as one texture. [`crate::shade`] and the shaders look at it in the same way.

use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

use crate::Error;
use crate::math::{Vec3, exp2, log2, sin_cos, vec3};
use crate::mesh::new_id;
use crate::threads::{Work, threads};

/// Texels per row of the sheet.
pub(crate) const SHEET_WIDTH: usize = 512;
/// Rows of the sheet that have squares and tables. Below them are the numbers of lights.
pub(crate) const SHEET_ROWS: usize = 258;
/// Where the two tables of `tables.bin` are.
#[cfg(any(test, feature = "gpu"))]
pub(crate) const TABLES: [(usize, usize); 2] = [(258, 132), (276, 132)];
/// Their width and height.
pub(crate) const TABLE_SIZE: usize = 16;
/// The number of squares, for roughness from 0 to 1. The last one is also what surfaces that aren't metal get, because both
/// are averages by the cosine.
const LEVELS: usize = 6;

/// Where a square is, and how many steps of one texel there are from its one side to the other.
pub(crate) const fn square(level: usize) -> (usize, usize, usize) {
    let i = if level < 3 { level } else { 3 };
    let size = 256 >> i;
    (512 - 2 * size + 2 * i, (level - i) * 34, size)
}

/// The square for a roughness, between two of them if it has a fraction.
pub(crate) fn level_for(roughness: f32) -> f32 {
    roughness * (7.2 - 2.2 * roughness)
}

/// The roughness that a square is for.
fn roughness_for(level: usize) -> f32 {
    // The inverse of `level_for`.
    (7.2 - (7.2_f32 * 7.2 - 8.8 * level as f32).max(0.0).sqrt()) / 4.4
}

/// Where a direction is on the unfolded square, from 0 to 1. Up is in the middle, down in the corners.
pub(crate) fn unfold(d: Vec3) -> [f32; 2] {
    let k = 1.0 / (d.x.abs() + d.y.abs() + d.z.abs());
    let (x, z) = (d.x * k, d.z * k);
    let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    let (u, v) = if d.y < 0.0 {
        ((1.0 - z.abs()) * sign(x), (1.0 - x.abs()) * sign(z))
    } else {
        (x, z)
    };
    [u * 0.5 + 0.5, v * 0.5 + 0.5]
}

/// The direction for a place on the square, not with length 1.
fn fold([u, v]: [f32; 2]) -> Vec3 {
    let (x, z) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
    let y = 1.0 - x.abs() - z.abs();
    let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    if y < 0.0 {
        vec3((1.0 - z.abs()) * sign(x), y, (1.0 - x.abs()) * sign(z))
    } else {
        vec3(x, y, z)
    }
}

/// Light from all directions. The outermost texels lie on the edges, where the square is folded, and those in the middle on
/// the axes, so that what is between them is right there too.
struct Square {
    /// Steps from one side to the other: there is one more texel than that.
    size: usize,
    texels: Vec<Vec3>,
}

impl Square {
    fn new(size: usize, light: impl Fn(Vec3) -> Vec3 + Sync) -> Self {
        let mut texels = vec![Vec3::ZERO; (size + 1) * (size + 1)];
        let rows: Vec<_> = texels.chunks_mut(size + 1).map(Mutex::new).collect();
        Work::new(threads(), &|| false).share(rows.len(), |y| {
            let mut row = rows[y].lock().unwrap_or_else(|e| e.into_inner());
            for (x, texel) in row.iter_mut().enumerate() {
                *texel = light(Self::direction(size, x, y).normalized());
            }
        });
        drop(rows);
        Self { size, texels }
    }

    /// The direction of a texel, not with length 1.
    fn direction(size: usize, x: usize, y: usize) -> Vec3 {
        fold([x, y].map(|i| i as f32 / size as f32))
    }

    /// The texel at a place, which may be one step beyond the edges: each of them is folded in the middle.
    fn index(&self, x: isize, y: isize) -> usize {
        let n = self.size as isize;
        let around = |a: isize, b: isize| {
            if a < 0 {
                (-a, n - b)
            } else if a > n {
                (2 * n - a, n - b)
            } else {
                (a, b)
            }
        };
        let (x, y) = around(x, y);
        let (y, x) = around(y, x);
        (y * (n + 1) + x) as usize
    }

    /// Half the size.
    fn half(&self) -> Self {
        let n = self.size / 2;
        let mut texels = Vec::with_capacity((n + 1) * (n + 1));
        for y in 0..=n {
            for x in 0..=n {
                let (mut sum, mut total) = (Vec3::ZERO, 0.0);
                for j in -1..=1_isize {
                    for i in -1..=1_isize {
                        let at = self.index(x as isize * 2 + i, y as isize * 2 + j);
                        let w = ((2 - i.abs()) * (2 - j.abs())) as f32
                            * self.angle(at % (self.size + 1), at / (self.size + 1));
                        sum += self.texels[at] * w;
                        total += w;
                    }
                }
                texels.push(sum * (1.0 / total));
            }
        }
        Self { size: n, texels }
    }

    /// How much of all directions a step in both ways stands for, up to a factor that all have.
    fn angle(&self, x: usize, y: usize) -> f32 {
        let d = Self::direction(self.size, x, y);
        let l = 1.0 / d.length();
        l * l * l
    }

    /// The direction of each texel, how much of all directions it stands for, and its light, multiplied with that.
    fn even(&self) -> Vec<(Vec3, Vec3, f32)> {
        // Texels on the edges are there twice, and those in the corners four times.
        let share = |i: usize| if i == 0 || i == self.size { 0.5 } else { 1.0 };
        let texels = self.texels.iter().enumerate().map(|(i, &light)| {
            let (x, y) = (i % (self.size + 1), i / (self.size + 1));
            let share = share(x) * share(y) * self.angle(x, y);
            (
                Self::direction(self.size, x, y).normalized(),
                light * share,
                share,
            )
        });
        texels.collect()
    }

    fn sample(&self, d: Vec3) -> Vec3 {
        let [u, v] = unfold(d);
        let (size, row) = (self.size as f32, self.size + 1);
        between(&self.texels, [row, row], u * size, v * size)
    }
}

/// Between four texels, whose middles are at whole numbers. There are so many in a row, and so many rows.
fn between(texels: &[Vec3], [row, rows]: [usize; 2], x: f32, y: f32) -> Vec3 {
    // At the last one, it is all of the second one of two.
    let (x0, y0) = ((x as usize).min(row - 2), (y as usize).min(rows - 2));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let i = y0 * row + x0;
    let top = texels[i].mix(texels[i + 1], fx);
    let bottom = texels[i + row].mix(texels[i + row + 1], fx);
    top.mix(bottom, fy)
}

/// A picture of everything around, with light that may be brighter than white.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Panorama {
    /// Pixels per row, once around. The middle is ahead, towards -Z, and what is to the right is to the right.
    pub width: u32,
    /// Number of rows, from straight up to straight down.
    pub height: u32,
    /// Linear light.
    pub pixels: Vec<Vec3>,
}

impl Panorama {
    /// The most pixels it may have.
    const LARGEST: u64 = 1 << 26;

    /// Whether it can be averaged in a reasonable time. Of few columns or rows, each counts many times, so that a narrow
    /// picture with a million rows would take longer than the largest one with a usual shape.
    fn fits(width: u32, height: u32) -> bool {
        let (width, height) = (u64::from(width), u64::from(height));
        width * height <= Self::LARGEST && (width + 2048) * (height + 1024) <= 2 * Self::LARGEST
    }

    /// Reads a picture in Radiance's format, whose files end with `.hdr`.
    ///
    /// # Errors
    /// If it is damaged, too large, or has its rows in another order or other colors than red, green and blue.
    pub fn from_hdr(bytes: &[u8]) -> Result<Self, Error> {
        const END: Error = Error::Damaged("a panorama ends too early");
        if !bytes.starts_with(b"#?") {
            return Err(Error::Damaged("not a file in Radiance's format"));
        }
        // An empty line ends the header, and one more says the size.
        let start = bytes.windows(2).position(|w| w == b"\n\n").ok_or(END)? + 2;
        if bytes[..start].windows(16).any(|w| w == b"=32-bit_rle_xyze") {
            return Err(Error::Unsupported("a panorama with other colors".into()));
        }
        let line = bytes[start..].iter().take(64).position(|&b| b == b'\n');
        let line = line.ok_or(END)?;
        let size = std::str::from_utf8(&bytes[start..start + line]).unwrap_or_default();
        let mut words = size.split_ascii_whitespace();
        let mut side = |name: &str| {
            let (Some(axis), Some(n)) = (words.next(), words.next()) else {
                return Err(Error::Damaged("a panorama has no size"));
            };
            if axis != name {
                return Err(Error::Unsupported("a panorama with other rows".into()));
            }
            n.parse::<u32>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or(Error::Damaged("a panorama has no size"))
        };
        let (height, width) = (side("-Y")?, side("+X")?);
        if !Self::fits(width, height) {
            return Err(Error::TooLarge("a panorama"));
        }
        let mut data = &bytes[start + line + 1..];
        let mut take = |n: usize| {
            let (now, later) = data.split_at_checked(n).ok_or(END)?;
            data = later;
            Ok::<_, Error>(now)
        };
        let mut pixels = Vec::new();
        let n = width as usize;
        let mut row = vec![[0_u8; 4]; n];
        for _ in 0..height {
            let head = take(4)?;
            let long = usize::from(head[2]) << 8 | usize::from(head[3]);
            if head[..2] == [2, 2] && long == n && (8..0x8000).contains(&n) {
                // Each channel by itself, as runs of equal or different bytes.
                for channel in 0..4 {
                    let mut x = 0;
                    while x < n {
                        let count = usize::from(take(1)?[0]);
                        let (run, equal) = if count > 128 {
                            (count - 128, true)
                        } else {
                            (count, false)
                        };
                        if run == 0 || x + run > n {
                            return Err(Error::Damaged("a row of a panorama is too long"));
                        }
                        let values = take(if equal { 1 } else { run })?;
                        for (i, p) in row[x..x + run].iter_mut().enumerate() {
                            p[channel] = values[if equal { 0 } else { i }];
                        }
                        x += run;
                    }
                }
            } else {
                row[0] = [head[0], head[1], head[2], head[3]];
                let rest = take(4 * (n - 1))?;
                for (p, bytes) in row[1..].iter_mut().zip(rest.as_chunks().0) {
                    *p = *bytes;
                }
            }
            pixels.extend(row.iter().map(|&[r, g, b, e]| {
                if e == 0 {
                    return Vec3::ZERO;
                }
                let k = exp2(f32::from(e) - 136.0);
                vec3(f32::from(r), f32::from(g), f32::from(b)) * k
            }));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    fn check(&self) -> Result<(), Error> {
        let count = u64::from(self.width) * u64::from(self.height);
        if count == 0 || count != self.pixels.len() as u64 {
            return Err(Error::Damaged("a panorama has the wrong number of pixels"));
        }
        if !Self::fits(self.width, self.height) {
            return Err(Error::TooLarge("a panorama"));
        }
        Ok(())
    }

    /// Moves its light to a square: every pixel gives its share to the four nearest texels.
    fn square(&self, size: usize) -> Square {
        // Enough points that every texel gets some, also those on the edges.
        let step = |n: u32, wanted: usize| (wanted as u32 * 4).div_ceil(n).max(1);
        let (sx, sy) = (step(self.width, size * 2), step(self.height, size));
        let row_length = size + 1;
        let mut sums = vec![(Vec3::ZERO, 0.0_f32); row_length * row_length];
        let columns: Vec<(f32, f32)> = (0..self.width * sx)
            .map(|x| {
                let turn = (f64::from(x) + 0.5) / f64::from(self.width * sx) * 360.0 - 180.0;
                let (sin, cos) = sin_cos(turn);
                (sin as f32, -cos as f32)
            })
            .collect();
        for y in 0..self.height * sy {
            let down = (f64::from(y) + 0.5) / f64::from(self.height * sy) * 180.0;
            let (sin, cos) = sin_cos(down);
            let (sin, cos) = (sin as f32, cos as f32);
            let row =
                &self.pixels[(y / sy) as usize * self.width as usize..][..self.width as usize];
            for (x, &(dx, dz)) in columns.iter().enumerate() {
                let light = row[x / sx as usize];
                let [u, v] = unfold(vec3(dx * sin, cos, dz * sin));
                let i = |t: f32| ((t * size as f32 + 0.5) as usize).min(size);
                let sum = &mut sums[i(v) * row_length + i(u)];
                // Rows are shorter towards the poles.
                sum.0 += light.max(Vec3::ZERO).min(Vec3::splat(60_000.0)) * sin;
                sum.1 += sin;
            }
        }
        // Texels on the edges are there twice, and those in the corners four times.
        let add = |a: (Vec3, f32), b: (Vec3, f32)| (a.0 + b.0, a.1 + b.1);
        let mut join = |places: &[(usize, usize)]| {
            let all = places.iter().map(|(x, y)| sums[y * row_length + x]);
            let all = all.fold((Vec3::ZERO, 0.0), add);
            for (x, y) in places {
                sums[y * row_length + x] = all;
            }
        };
        for i in 1..size / 2 {
            for edge in [0, size] {
                join(&[(i, edge), (size - i, edge)]);
                join(&[(edge, i), (edge, size - i)]);
            }
        }
        join(&[(0, 0), (size, 0), (0, size), (size, size)]);
        let light = |&(light, weight): &(Vec3, f32)| light * (1.0 / weight.max(1e-9));
        Square {
            size,
            texels: sums.iter().map(light).collect(),
        }
    }
}

enum Source {
    Even(Vec3),
    Studio,
    Sky {
        sun: Vec3,
    },
    /// Empty when the sheet is there: that is all that is needed of it, and it can take hundreds of megabytes.
    Panorama(Mutex<Panorama>),
}

/// Light that comes from all around.
pub struct Environment {
    id: u64,
    source: Source,
    sheet: OnceLock<Vec<Vec3>>,
}

impl std::fmt::Debug for Environment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Environment({})", self.id)
    }
}

/// From 0 to 1 between two numbers, with soft ends.
fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A lamp of a studio: a bright rectangle with soft edges around a direction.
fn lamp(d: Vec3, center: Vec3, half: (f32, f32), light: f32) -> f32 {
    let z = center.normalized();
    let x = Vec3::Y.cross(z).normalized_or(Vec3::X);
    let y = z.cross(x);
    let ahead = d.dot(z);
    if ahead <= 0.05 {
        return 0.0;
    }
    let (u, v) = (d.dot(x).abs() / ahead, d.dot(y).abs() / ahead);
    light * smooth(half.0 * 1.12, half.0 * 0.92, u) * smooth(half.1 * 1.12, half.1 * 0.92, v)
}

fn studio(d: Vec3) -> Vec3 {
    // Gray walls, a darker floor and a lighter ceiling.
    let room = 0.32 + 0.2 * smooth(-0.6, 0.2, d.y) + 0.18 * smooth(0.1, 1.0, d.y);
    let light = room
        + lamp(d, vec3(-0.55, 0.85, 0.6), (0.55, 0.4), 6.5)
        + lamp(d, vec3(1.0, 0.35, 0.35), (0.22, 0.6), 3.6)
        + lamp(d, vec3(-0.25, 0.4, -1.0), (0.8, 0.14), 3.0);
    // Lamps are a little warmer than the room.
    let warm = smooth(0.7, 3.0, light);
    vec3(1.0, 1.0 - 0.015 * warm, 1.0 - 0.045 * warm) * light
}

fn sky(d: Vec3, sun: Vec3) -> Vec3 {
    let up = d.y.max(0.0);
    let near = d.dot(sun).max(0.0);
    // From a white horizon to blue, with a glow around the sun. The sun itself is a light of its own.
    let haze = exp2(-6.0 * up);
    let air = vec3(0.22, 0.42, 0.85).mix(vec3(0.9, 0.97, 1.05), haze);
    let n4 = near * near * near * near;
    let glow = vec3(1.0, 0.85, 0.65) * (0.35 * n4 + 1.4 * n4 * n4 * n4 * n4);
    let ground = vec3(0.32, 0.3, 0.27);
    (air + glow).mix(ground, smooth(0.02, -0.06, d.y))
}

impl Environment {
    fn new(source: Source) -> Arc<Self> {
        Arc::new(Self {
            id: new_id(),
            source,
            sheet: OnceLock::new(),
        })
    }

    /// The same light from everywhere, in linear light. White makes a white thing white.
    pub fn even(light: Vec3) -> Arc<Self> {
        let light = light.max(Vec3::ZERO).min(Vec3::splat(60_000.0));
        Self::new(Source::Even(light))
    }

    /// A gray room with large lamps, for showing things.
    pub fn studio() -> Arc<Self> {
        static ONE: OnceLock<Arc<Environment>> = OnceLock::new();
        ONE.get_or_init(|| Self::new(Source::Studio)).clone()
    }

    /// A clear sky, without the sun, which is a light of its own. `sun` is the direction to it.
    pub fn sky(sun: Vec3) -> Arc<Self> {
        Self::new(Source::Sky {
            sun: sun.normalized_or(Vec3::Y),
        })
    }

    /// What a picture shows.
    ///
    /// # Errors
    /// If the size doesn't match the number of pixels, or is too large.
    pub fn panorama(picture: Panorama) -> Result<Arc<Self>, Error> {
        picture.check()?;
        Ok(Self::new(Source::Panorama(Mutex::new(picture))))
    }

    /// A number that no other environment of this program has.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The first rows of the sheet, computed when they are needed for the first time.
    pub(crate) fn sheet(&self) -> &[Vec3] {
        self.sheet.get_or_init(|| self.compute())
    }

    fn compute(&self) -> Vec<Vec3> {
        let size = square(0).2;
        let sharp = match &self.source {
            // Nothing to compute, but everything has its place.
            Source::Even(light) => return vec![*light; SHEET_WIDTH * SHEET_ROWS],
            Source::Studio => Square::new(size, studio),
            Source::Sky { sun } => Square::new(size, |d| sky(d, *sun)),
            Source::Panorama(picture) => {
                let mut picture = picture.lock().unwrap_or_else(|e| e.into_inner());
                std::mem::take(&mut *picture).square(size)
            }
        };
        let mut smaller = vec![sharp];
        while smaller[smaller.len() - 1].size > 8 {
            let half = smaller[smaller.len() - 1].half();
            smaller.push(half);
        }
        let mut sheet = vec![Vec3::ZERO; SHEET_WIDTH * SHEET_ROWS];
        let mut put = |level: usize, from: &Square| {
            let (x, y, size) = square(level);
            for (i, row) in from.texels.chunks_exact(size + 1).enumerate() {
                sheet[(y + i) * SHEET_WIDTH + x..][..=size].copy_from_slice(row);
            }
        };
        put(0, &smaller[0]);
        for (level, count) in [(1, 48), (2, 64), (3, 96)] {
            let lobe = Lobe::new(roughness_for(level), count, smaller.len());
            let size = square(level).2;
            put(level, &Square::new(size, |d| lobe.average(d, &smaller)));
        }
        // Wide lobes see everything, so nothing is left to chance.
        let all = smaller[3].even();
        for level in 4..LEVELS {
            let size = square(level).2;
            let a = roughness_for(level).powi(2);
            let weight = |cos: f32| {
                // The half vector is between both: its angle to the normal is half of that to the light.
                let half2 = (1.0 + cos) * 0.5;
                let d = half2 * (a * a - 1.0) + 1.0;
                cos / (d * d)
            };
            put(level, &Square::new(size, |d| average(d, &all, weight)));
        }
        sheet
    }
}

/// The average of the light from half of all directions, by the cosine to the middle one.
fn average(d: Vec3, all: &[(Vec3, Vec3, f32)], weight: impl Fn(f32) -> f32) -> Vec3 {
    let (mut sum, mut total) = (Vec3::ZERO, 0.0);
    for &(l, light, share) in all {
        let cos = l.dot(d);
        if cos > 0.0 {
            let w = weight(cos);
            sum += light * w;
            total += share * w;
        }
    }
    sum * (1.0 / total)
}

/// Directions from which a surface of some roughness reflects light towards its normal.
struct Lobe {
    /// Directions around Z, their weights, which are 1 together, in which picture to look, and how much the next one, which is
    /// half as large, counts.
    samples: Vec<(Vec3, f32, usize, f32)>,
}

impl Lobe {
    fn new(roughness: f32, count: u32, pictures: usize) -> Self {
        let a = roughness * roughness;
        let texels = (square(0).2 * square(0).2) as f32;
        let samples = (0..count).filter_map(|i| {
            // Hammersley's points: even in one direction, and with reversed bits in the other.
            let u = (i as f32 + 0.5) / count as f32;
            let v = i.reverse_bits() as f32 / 4_294_967_296.0;
            let cos2 = (1.0 - u) / (1.0 + (a * a - 1.0) * u);
            let (cos, sin) = (cos2.sqrt(), (1.0 - cos2).max(0.0).sqrt());
            let (s, c) = sin_cos(f64::from(v) * 360.0);
            let half = vec3(sin * c as f32, sin * s as f32, cos);
            let light = half * (2.0 * cos) - Vec3::Z;
            let d = cos2 * (a * a - 1.0) + 1.0;
            let density = a * a / (PI * d * d) * 0.25;
            // Half as large as the part of all directions that this one stands for: larger ones blur more than the lobe.
            let level = 0.5 * log2(texels / (4.0 * PI * density * count as f32)) - 0.8;
            let level = level.clamp(0.0, (pictures - 1) as f32);
            let whole = level as usize;
            (light.z > 0.0).then_some((light, light.z, whole, level - whole as f32))
        });
        let mut samples: Vec<_> = samples.collect();
        let total: f32 = samples.iter().map(|s| s.1).sum();
        for s in &mut samples {
            s.1 /= total;
        }
        Self { samples }
    }

    fn average(&self, d: Vec3, smaller: &[Square]) -> Vec3 {
        let (x, y) = d.across();
        let mut sum = Vec3::ZERO;
        for &(l, weight, i, next) in &self.samples {
            let l = x * l.x + y * l.y + d * l.z;
            let mut light = smaller[i].sample(l);
            if next > 0.0 {
                light = light.mix(smaller[i + 1].sample(l), next);
            }
            sum += light * weight;
        }
        sum
    }
}

/// Looks at one square of a sheet.
fn look(sheet: &[Vec3], level: usize, uv: [f32; 2]) -> Vec3 {
    let (x, y, size) = square(level);
    between(
        sheet,
        [SHEET_WIDTH, SHEET_ROWS],
        x as f32 + uv[0] * size as f32,
        y as f32 + uv[1] * size as f32,
    )
}

/// The light that a surface of some roughness reflects, if it reflected everything, for the direction in which a mirror
/// would.
pub(crate) fn reflected(sheet: &[Vec3], d: Vec3, roughness: f32) -> Vec3 {
    let uv = unfold(d);
    let level = level_for(roughness);
    let i = (level as usize).min(LEVELS - 2);
    look(sheet, i, uv).mix(look(sheet, i + 1, uv), level - i as f32)
}

/// The mean light that falls onto a surface with a normal, nearly straight light counting more.
pub(crate) fn falling(sheet: &[Vec3], normal: Vec3) -> Vec3 {
    look(sheet, LEVELS - 1, unfold(normal))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directions(n: u32) -> impl Iterator<Item = Vec3> {
        (0..n).map(move |i| {
            let y = 1.0 - (i as f32 + 0.5) / n as f32 * 2.0;
            let (s, c) = sin_cos(f64::from(i) * 137.507_764);
            let r = (1.0 - y * y).sqrt();
            vec3(r * c as f32, y, r * s as f32)
        })
    }

    #[test]
    fn panoramas_go_when_the_sheet_is_there() {
        let white = Panorama {
            width: 4,
            height: 2,
            pixels: vec![Vec3::ONE; 8],
        };
        let e = Environment::panorama(white).unwrap();
        assert!((falling(e.sheet(), Vec3::Y) - Vec3::ONE).length() < 1e-3);
        let Source::Panorama(picture) = &e.source else {
            panic!("it was made of one");
        };
        assert_eq!(picture.lock().unwrap().pixels.capacity(), 0);
    }

    #[test]
    fn texels_are_what_they_were_made_of() {
        let square = Square::new(8, |d| d);
        for (i, &texel) in square.texels.iter().enumerate() {
            let at = square.sample(Square::direction(8, i % 9, i / 9));
            assert!((at - texel).length() < 1e-5, "{i}: {at:?} {texel:?}");
        }
    }

    #[test]
    fn squares_are_apart_and_folding_goes_back() {
        for d in directions(500) {
            let [u, v] = unfold(d);
            assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
            assert!((fold([u, v]).normalized() - d).length() < 1e-5);
        }
        let mut used = vec![false; SHEET_WIDTH * SHEET_ROWS];
        let squares = (0..LEVELS).map(|i| {
            let (x, y, s) = square(i);
            (x, y, s + 1)
        });
        for (x, y, size) in squares.chain(TABLES.map(|(x, y)| (x, y, TABLE_SIZE))) {
            for j in y..y + size {
                for i in x..x + size {
                    assert!(i < SHEET_WIDTH);
                    assert!(!std::mem::replace(&mut used[j * SHEET_WIDTH + i], true));
                }
            }
        }
        for level in 0..LEVELS {
            assert!((level_for(roughness_for(level)) - level as f32).abs() < 1e-3);
        }
        assert!((roughness_for(LEVELS - 1) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn narrow_panoramas_would_take_forever() {
        for (width, height, fits) in [
            (1, 1, true),
            (11_584, 5792, true),
            (8192, 8192, true),
            (1, 1 << 20, false),
            (1 << 20, 1, false),
        ] {
            assert_eq!(Panorama::fits(width, height), fits, "{width} {height}");
        }
        let file = [b"#?RADIANCE\n\n-Y 1048576 +X 1\n", &[128; 4 << 20][..]].concat();
        let error = Panorama::from_hdr(&file).unwrap_err();
        assert_eq!(error.to_string(), "too large: a panorama");
    }

    #[test]
    fn continues_around_the_edges() {
        // A light that changes evenly looks even everywhere, also between the edges.
        let s = Square::new(64, |d| d * 0.5 + Vec3::splat(0.5));
        for d in directions(5000) {
            let off = (s.sample(d) - (d * 0.5 + Vec3::splat(0.5))).length();
            assert!(off < 0.004, "{d:?} {off}");
        }
    }

    #[test]
    fn rough_surfaces_see_averages() {
        // Compared with adding up everything for light that has sharp edges.
        let e = Environment::studio();
        let sheet = e.sheet();
        let fine: Vec<(Vec3, Vec3)> = directions(60_000).map(|d| (d, studio(d))).collect();
        let mut worst = [0.0_f32; LEVELS];
        for n in directions(40) {
            for (level, worst) in worst.iter_mut().enumerate().skip(2) {
                let a = roughness_for(level).powi(2);
                let (mut sum, mut total) = (0.0, 0.0);
                for (l, light) in &fine {
                    let cos = l.dot(n);
                    if cos <= 0.0 {
                        continue;
                    }
                    let d = (1.0 + cos) * 0.5 * (a * a - 1.0) + 1.0;
                    let w = cos / (d * d);
                    sum += light.x * w;
                    total += w;
                }
                let right = sum / total;
                let is = reflected(sheet, n, roughness_for(level));
                *worst = worst.max((is.x / right - 1.0).abs());
            }
        }
        println!("{worst:?}");
        assert!(worst.iter().all(|&w| w < 0.05), "{worst:?}");
    }

    #[test]
    fn panoramas() {
        // Bright straight ahead and to the right, for a viewer who looks towards -Z.
        let (w, h) = (64, 32);
        let mut pixels = vec![Vec3::ZERO; w * h];
        for y in 12..20 {
            for x in 28..36 {
                pixels[y * w + x] = vec3(1.0, 0.0, 0.0);
                pixels[y * w + x + 16] = vec3(0.0, 1.0, 0.0);
            }
        }
        for row in &mut pixels[..4 * w].chunks_mut(w) {
            row.fill(vec3(0.0, 0.0, 1.0));
        }
        let picture = Panorama {
            width: w as u32,
            height: h as u32,
            pixels,
        };
        let e = Environment::panorama(picture.clone()).unwrap();
        let see = |d| reflected(e.sheet(), d, 0.0);
        for (d, light) in [
            (-Vec3::Z, vec3(1.0, 0.0, 0.0)),
            (Vec3::X, vec3(0.0, 1.0, 0.0)),
            (Vec3::Y, vec3(0.0, 0.0, 1.0)),
            (-Vec3::Y, Vec3::ZERO),
        ] {
            assert!((see(d) - light).length() < 1e-5, "{d:?} {:?}", see(d));
        }

        // The same through a file, once with runs and once without.
        let bytes = |v: Vec3| {
            let part = |c: f32| (c * 128.0) as u8;
            let e = if v == Vec3::ZERO { 0 } else { 129 };
            [part(v.x), part(v.y), part(v.z), e]
        };
        let mut plain = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 32 +X 64\n".to_vec();
        let mut runs = plain.clone();
        for row in picture.pixels.chunks(w) {
            plain.extend(row.iter().flat_map(|&p| bytes(p)));
            runs.extend([2, 2, 0, w as u8]);
            for c in 0..4 {
                let line: Vec<u8> = row.iter().map(|&p| bytes(p)[c]).collect();
                if line.iter().all(|&b| b == line[0]) {
                    runs.extend([128 + w as u8, line[0]]);
                } else {
                    runs.push(w as u8);
                    runs.extend(line);
                }
            }
        }
        for file in [&plain, &runs] {
            assert_eq!(Panorama::from_hdr(file).unwrap(), picture);
            for n in 0..file.len() {
                assert!(Panorama::from_hdr(&file[..n]).is_err(), "{n}");
            }
        }
        for size in ["-Y 0 +X 5", "-Y 99999999 +X 99999999", "+Y 2 +X 2", "-Y 2"] {
            let file = format!("#?RADIANCE\n\n{size}\n");
            assert!(Panorama::from_hdr(file.as_bytes()).is_err());
        }
        // Other colors aren't taken for red, green and blue.
        let end = "\n\n-Y 1 +X 1\n\u{1}\u{2}\u{3}\u{4}";
        let read = |head: &str| Panorama::from_hdr(format!("#?RADIANCE\n{head}{end}").as_bytes());
        assert!(read("# was xyze\nFORMAT=32-bit_rle_rgbe").is_ok());
        let error = read("FORMAT=32-bit_rle_xyze").unwrap_err();
        assert!(matches!(error, Error::Unsupported(_)), "{error:?}");
    }
}
