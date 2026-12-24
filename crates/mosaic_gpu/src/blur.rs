//! Blurring pictures.
//!
//! Large blurs first make the picture smaller, blur that, and enlarge it again while painting it; no detail is lost that
//! the blur wouldn't remove. So the work for a pixel hardly depends on the deviation, and is least for large ones. The
//! smaller picture's grid is fixed to the origin, so that things don't flicker when they move.

use mosaic_paint::IRect;

use crate::device::Texture;
use crate::sheet::{Place, Sheet};

/// Larger deviations make no visible difference.
pub(crate) const MAX_SIGMA: f32 = 500.0;
/// Pictures are made smaller until the deviation is less than this many pixels, as in the software renderer.
const SHARP: f32 = 6.0;
/// The size changes by at most this power of two at once.
const STEP: u32 = 3;
/// Changes of size, one direction, and the other.
const MAX_STAGES: usize = 5;

/// Whether blurring changes anything.
pub(crate) fn visible(sigma: f32) -> bool {
    sigma > 0.05
}

/// How often to halve the size, and the deviation that is left to do then.
fn halvings(sigma: f32) -> (u32, f32) {
    let sigma = sigma.min(MAX_SIGMA);
    let (mut n, mut small) = (0, sigma);
    while small >= SHARP {
        small *= 0.5;
        n += 1;
    }
    if n > 0 {
        // Adding up averages of squares of s pixels, and enlarging that with linear interpolation, have a variance of
        // s^2 / 4.
        small = (small * small - 0.25).sqrt();
    }
    (n, small)
}

/// How far away pixels have an influence.
pub(crate) fn reach(sigma: f32) -> i32 {
    if !visible(sigma) {
        return 0;
    }
    let (n, small) = halvings(sigma);
    let reach = (small * 3.0).ceil() as i32;
    if n == 0 { reach } else { (reach + 2) << n }
}

/// Pixels on a grid that is 2^n times coarser that cover some pixels.
fn coarser(area: &IRect, n: u32) -> IRect {
    let up = |v: i32| -(-v >> n);
    IRect {
        left: area.left >> n,
        top: area.top >> n,
        right: up(area.right),
        bottom: up(area.bottom),
    }
}

/// A step on the way to a blurred picture.
#[derive(Clone, Copy, Default)]
struct Stage {
    /// How often the size is halved up to here.
    level: u32,
    /// The pixels, on the grid of that size.
    area: IRect,
    place: Place,
}

/// Where the pixels come from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    /// The sheet with layers of even or odd depth, and the page.
    Layers(u32, u32),
    /// The sheet with copies.
    Behind(u32),
}

/// A picture to blur.
pub(crate) struct Job {
    pub from: From,
    /// The pixels it has, and where they are.
    source: Stage,
    /// Beyond which edges it is mirrored. Otherwise there is nothing around it.
    mirror: Option<IRect>,
    /// What is left to do after the size has changed.
    sigma: f32,
    stages: [Stage; MAX_STAGES],
    len: usize,
}

/// One draw call of a job.
pub(crate) struct Draw {
    pub uniforms: [[f32; 4]; 16],
    pub target: IRect,
    /// The sheet and page that are read. None is where the job's pixels come from.
    pub from: Option<(usize, u32)>,
}

/// Room for blurred pictures. Every stage is painted on one sheet and read by the next, which is on the other. The
/// results are on the first.
pub(crate) type Sheets = [Sheet; 2];

impl Job {
    /// Plans to blur the pixels in `has`, which are at `at`, and to compute those in `wants`.
    pub fn new(
        from: From,
        at: Place,
        has: IRect,
        wants: IRect,
        sigma: f32,
        mirror: bool,
        sheets: &mut Sheets,
    ) -> Self {
        let (n, sigma) = halvings(sigma);
        // Pixels are larger after that, and don't end where the picture does.
        let around = coarser(&has, n);
        let around = IRect {
            left: around.left << n,
            top: around.top << n,
            right: around.right << n,
            bottom: around.bottom << n,
        };
        let wants = if mirror { around } else { wants };
        let mut stages = [Stage::default(); MAX_STAGES];
        let mut len = 0;
        let mut level = 0;
        while level < n {
            level = (level + STEP).min(n);
            stages[len].level = level;
            len += 1;
        }
        for stage in &mut stages[len..len + 2] {
            stage.level = n;
        }
        len += 2;
        for (i, stage) in stages[..len].iter_mut().enumerate() {
            stage.area = coarser(&wants, stage.level);
            let sheet = &mut sheets[(len - 1 - i) % 2];
            stage.place = sheet.place(stage.area.width(), stage.area.height());
        }
        let source = Stage {
            level: 0,
            area: has,
            place: at,
        };
        Self {
            from,
            source,
            mirror: mirror.then_some(has),
            sigma,
            stages,
            len,
        }
    }

    /// Number of draw calls.
    pub fn len(&self) -> usize {
        self.len
    }

    /// The page of the sheet that the stage with `after` ones after it is painted on.
    pub fn page(&self, after: usize) -> Option<u32> {
        let i = (self.len - 1).checked_sub(after)?;
        Some(self.stages[i].place.page)
    }

    /// The numbers with which quads paint the result: slopes, offset and limits of positions in its texture.
    pub fn result(&self) -> (u32, [[f32; 4]; 3]) {
        let last = self.stages[self.len - 1];
        let k = 1.0 / (1 << last.level) as f32;
        let (x, y) = (
            (last.place.x - last.area.left) as f32,
            (last.place.y - last.area.top) as f32,
        );
        let r = last.place.area(last.area.width(), last.area.height());
        (
            last.place.page,
            [[k, 0.0, 0.0, k], [x, y, 0.0, 0.0], limits(&r)],
        )
    }

    /// The draw call with `after` ones after it.
    pub fn draw(&self, after: usize) -> Option<Draw> {
        let i = (self.len - 1).checked_sub(after)?;
        let to = self.stages[i];
        let from = if i == 0 {
            self.source
        } else {
            self.stages[i - 1]
        };
        let target = to.place.area(to.area.width(), to.area.height());
        let source = from.place.area(from.area.width(), from.area.height());
        let k = (1 << (to.level - from.level)) as f32;
        let offset = |to_area: i32, to: i32, from_area: i32, from: i32| {
            (to_area - to) as f32 * k - from_area as f32 + from as f32
        };
        let mut u = [[0.0; 4]; 16];
        u[0] = edges(&target);
        u[1] = [
            k,
            k,
            offset(to.area.left, to.place.x, from.area.left, from.place.x),
            offset(to.area.top, to.place.y, from.area.top, from.place.y),
        ];
        u[2] = edges(&source);
        if let Some(mirror) = self.mirror {
            let k = 1.0 / (1 << from.level) as f32;
            let around = edges(&mirror);
            let (x, y) = (from.place.x - from.area.left, from.place.y - from.area.top);
            u[2] = std::array::from_fn(|i| around[i] * k + [x, y][i % 2] as f32);
            u[3][0] = 1.0;
        }
        match self.len - 1 - i {
            after @ 0..2 => {
                let axis = 1 - after;
                u[3][2 + axis] = 1.0;
                // Mirrored at such edges, pixels are still next to each other.
                let is_even = |edge: f32| (edge * 2.0).fract() == 0.0;
                let in_pairs = is_even(u[2][axis]) && is_even(u[2][axis + 2]);
                weigh(self.sigma, in_pairs, &mut u[4..]);
            }
            _ => u[3][1] = k * 0.5,
        }
        Some(Draw {
            uniforms: u,
            target,
            from: (i > 0).then_some(((after + 1) % 2, from.place.page)),
        })
    }
}

/// The edges of a rectangle.
pub(crate) fn edges(r: &IRect) -> [f32; 4] {
    [r.left, r.top, r.right, r.bottom].map(|v| v as f32)
}

/// The centers of the outermost pixels.
pub(crate) fn limits(r: &IRect) -> [f32; 4] {
    let [left, top, right, bottom] = edges(r);
    [left + 0.5, top + 0.5, right - 0.5, bottom - 0.5]
}

/// The number of weights and the first weight, and then distances and weights. In pairs, all but the first stand for two
/// pixels next to each other, between which the texture is read.
fn weigh(sigma: f32, in_pairs: bool, out: &mut [[f32; 4]]) {
    let reach = (sigma * 3.0).ceil() as i32;
    let weight = |x: i32| {
        if x.abs() > reach {
            return 0.0;
        }
        let x = x as f32 / sigma;
        (-0.5 * x * x).exp()
    };
    let sum: f32 = (-reach..=reach).map(weight).sum();
    let mut n = 0;
    let mut x = 1;
    while x <= reach && 1 + n / 2 < out.len() {
        let (a, b) = (weight(x), if in_pairs { weight(x + 1) } else { 0.0 });
        let pair = &mut out[1 + n / 2][n % 2 * 2..][..2];
        pair.copy_from_slice(&[x as f32 + b / (a + b).max(1e-9), (a + b) / sum]);
        n += 1;
        x += if in_pairs { 2 } else { 1 };
    }
    out[0] = [n as f32, weight(0) / sum, 0.0, 0.0];
}

/// The textures of both sheets, by page.
pub(crate) fn texture(sheets: &Sheets, (sheet, page): (usize, u32)) -> Option<Texture> {
    sheets[sheet].texture(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_add_up() {
        let sigmas = [0.06, 0.2, 0.5, 1.0, 2.3, 4.9, SHARP];
        for (sigma, in_pairs) in sigmas.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let mut out = [[0.0; 4]; 12];
            weigh(sigma, in_pairs, &mut out);
            let n = out[0][0] as usize;
            let pairs = (0..n).map(|i| &out[1 + i / 2][i % 2 * 2..][..2]);
            let sum: f32 = out[0][1] + pairs.clone().map(|p| 2.0 * p[1]).sum::<f32>();
            assert!((sum - 1.0).abs() < 1e-5, "{sigma} {sum}");
            // Reading between two pixels adds their distance times both weights.
            let variance: f32 = pairs
                .map(|p| {
                    let (near, part) = (p[0].floor(), p[0].fract());
                    let far = near + 1.0;
                    2.0 * p[1] * ((1.0 - part) * near * near + part * far * far)
                })
                .sum();
            if sigma >= 1.0 {
                assert!((variance.sqrt() / sigma - 1.0).abs() < 0.02, "{sigma}");
            }
        }
    }

    #[test]
    fn grids() {
        let area = IRect::new(-5, 3, 10, 9);
        let expected = IRect {
            left: -2,
            top: 0,
            right: 2,
            bottom: 3,
        };
        assert_eq!(coarser(&area, 2), expected);
        assert_eq!(coarser(&area, 0), area);
        assert_eq!(halvings(5.9).0, 0);
        assert_eq!(halvings(6.0).0, 1);
        assert!(halvings(500.0).0 <= 2 * STEP + 1);
        assert!(reach(500.0) >= 1500);
    }
}
