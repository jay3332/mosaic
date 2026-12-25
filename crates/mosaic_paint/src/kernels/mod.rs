//! The hot loops, each with a plain reference version and vector versions that produce the same bytes.
//!
//! [`Kernels::best`] picks the fastest set for the running processor once. Everything the renderer does goes through
//! one of these tables, so a whole picture can be painted with each of them and compared.
//!
//! Pixels are premultiplied `0xAABBGGRR`: the bytes in memory are R, G, B, A on the little-endian processors Mosaic runs on.
//! Red and blue are treated alike everywhere, so pixels may as well be `0xAARRGGBB` if all of those in a call are.

mod scalar;
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little"),
    all(target_arch = "wasm32", target_feature = "simd128"),
))]
mod vector;

#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod neon;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm;
#[cfg(target_arch = "x86_64")]
mod x86;

#[cfg(test)]
mod tests;

pub use scalar::{add_px, average4, div255, over_px, scale_px, swap_rb_px};

/// How colors combine with what is behind them. The formulas are those of CSS `mix-blend-mode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Blend {
    /// Covers it.
    #[default]
    Normal,
    /// Multiplies.
    Multiply,
    /// Inverse multiplies.
    Screen,
    /// Multiply or screen, by the color behind.
    Overlay,
    /// Darker of both.
    Darken,
    /// Lighter of both.
    Lighten,
    /// Adds.
    Plus,
    /// Absolute difference.
    Difference,
}

impl Blend {
    /// Every mode, in the order of `mosaic_abi::Blend`.
    pub const ALL: [Self; 8] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::Plus,
        Self::Difference,
    ];
}

/// Colors along a line, prepared for [`Kernels::ramp`].
#[derive(Clone, Debug, Default)]
pub struct Ramp {
    /// Never empty when used. The first one also covers everything before it, and the last one everything after it.
    pub segments: Vec<Segment>,
}

impl Ramp {
    /// Exchanges red and blue.
    pub(crate) fn swap_rb(&mut self) {
        for segment in &mut self.segments {
            segment.base.swap(0, 2);
            segment.slope.swap(0, 2);
        }
    }
}

/// Part of a [`Ramp`] on which the color changes at a constant rate.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    /// First position it covers.
    pub start: f32,
    /// Position at which the color is `base`.
    pub origin: f32,
    /// Premultiplied color, `0.0..=255.0` per channel.
    pub base: [f32; 4],
    /// Change of the color per unit.
    pub slope: [f32; 4],
}

/// Pixels to sample from.
#[derive(Clone, Copy)]
pub struct Texture<'a> {
    pixels: &'a [u32],
    width: usize,
    height: usize,
}

impl<'a> Texture<'a> {
    /// Wraps tightly packed rows. Returns nothing if the size is zero or doesn't match the number of pixels.
    pub fn new(pixels: &'a [u32], width: usize, height: usize) -> Option<Self> {
        let fits = width > 0 && height > 0 && width.checked_mul(height) == Some(pixels.len());
        fits.then_some(Self {
            pixels,
            width,
            height,
        })
    }
}

/// Weights of the pixels around one, for [`Kernels::weigh_lines`].
///
/// Pixels at the same distance on both sides have the same weight and are added up first. Everything is computed in 16
/// bits: sums of two are multiplied by 128, and by weights in 1/65536. Each product loses less than 1/128 of a level.
pub(crate) struct Weights {
    /// For each distance, starting with 0. Together they are half of 65536, as each stands for two pixels; that in the
    /// middle is added to itself. Each number is there twice, in both halves.
    by_distance: [u32; Self::MAX_REACH + 1],
    reach: usize,
}

impl Weights {
    /// The farthest that a pixel may have an influence.
    pub(crate) const MAX_REACH: usize = 24;

    /// Weights in any unit, for distances from 0 to `reach`.
    pub(crate) fn new(reach: usize, weight: impl Fn(usize) -> f64) -> Self {
        let reach = reach.min(Self::MAX_REACH);
        let sum = weight(0) + 2.0 * (1..=reach).map(&weight).sum::<f64>();
        let mut by_distance = [0; Self::MAX_REACH + 1];
        let mut others = 0;
        for (i, to) in by_distance.iter_mut().enumerate().take(reach + 1).skip(1) {
            let w = (weight(i) / sum * 65536.0 + 0.5) as u32;
            others += w;
            *to = w * 0x0001_0001;
        }
        // What is left, so that an even color stays as it is.
        by_distance[0] = 32768_u32.saturating_sub(others) * 0x0001_0001;
        Self { by_distance, reach }
    }

    /// How many pixels on each side influence a pixel.
    pub(crate) fn reach(&self) -> usize {
        self.reach
    }

    /// The weights that aren't zero.
    fn get(&self) -> &[u32] {
        &self.by_distance[..=self.reach]
    }

    /// What is added to every sum: half a level, for rounding, and what the products lose on average.
    fn add(&self) -> u32 {
        64 + self.reach as u32 / 2
    }
}

type Weigh = unsafe fn(&[u32], &mut [u32], &mut [u32], usize, usize, &Weights);

/// A set of kernels for one kind of processor.
///
/// Slices that belong together are processed up to the shorter length.
pub struct Kernels {
    name: &'static str,
    /// Lines handled at once by `weigh_lines`.
    lines: usize,
    fill: unsafe fn(&mut [u32], u32),
    over_solid: unsafe fn(&mut [u32], u32),
    over_solid_mask: unsafe fn(&mut [u32], &[u8], u32),
    glyph: unsafe fn(&mut [u32], usize, &[u8], usize, u32),
    over: unsafe fn(&mut [u32], &[u32]),
    over_mask: unsafe fn(&mut [u32], &[u32], &[u8]),
    scale: unsafe fn(&mut [u32], u8),
    scale_mask: unsafe fn(&mut [u32], &[u8]),
    blend: unsafe fn(Blend, &mut [u32], &[u32]),
    mask_mul: unsafe fn(&mut [u8], &[u8]),
    mask_scale: unsafe fn(&mut [u8], u8),
    swap_rb: unsafe fn(&mut [u32]),
    halve: unsafe fn(&mut [u32], &[u32], &[u32]),
    linear: unsafe fn(&mut [f32], i32, f32, f32),
    radial: unsafe fn(&mut [f32], i32, &[f32; 4]),
    conic: unsafe fn(&mut [f32], i32, &[f32; 4]),
    turn: unsafe fn(&mut [f32], f32),
    ramp: unsafe fn(&mut [u32], &[f32], &Ramp),
    bilinear: unsafe fn(&mut [u32], &Texture, [i64; 2], [i64; 2]),
    weigh_lines: Weigh,
    add_scaled: unsafe fn(&mut [f32], &[f32], f32),
    to_bytes: unsafe fn(&mut [u8], &[f32]),
}

/// The plain reference.
static SCALAR: Kernels = Kernels {
    name: "scalar",
    lines: 1,
    fill: scalar::fill,
    over_solid: scalar::over_solid,
    over_solid_mask: scalar::over_solid_mask,
    glyph: scalar::glyph,
    over: scalar::over,
    over_mask: scalar::over_mask,
    scale: scalar::scale,
    scale_mask: scalar::scale_mask,
    blend: scalar::blend,
    mask_mul: scalar::mask_mul,
    mask_scale: scalar::mask_scale,
    swap_rb: scalar::swap_rb,
    halve: scalar::halve,
    linear: scalar::linear,
    radial: scalar::radial,
    conic: scalar::conic,
    turn: scalar::turn,
    ramp: scalar::ramp,
    bilinear: scalar::bilinear,
    weigh_lines: scalar::weigh_line,
    add_scaled: scalar::add_scaled,
    to_bytes: scalar::to_bytes,
};

macro_rules! call {
    ($self:ident.$f:ident($($arg:expr),*)) => {
        // SAFETY: a table with vector kernels is only handed out by `best` and `available`, after checking that the
        // processor has the instructions; the kernels have no other requirement.
        unsafe { ($self.$f)($($arg),*) }
    };
}

impl Kernels {
    /// The fastest set for this processor.
    pub fn best() -> &'static Self {
        #[cfg(target_arch = "x86_64")]
        {
            // The detection is cached by the standard library, so this is a load and a test.
            if std::arch::is_x86_feature_detected!("avx2") {
                &x86::AVX2
            } else {
                &x86::SSE2
            }
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        {
            &neon::NEON
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            &wasm::SIMD128
        }
        #[cfg(not(any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little"),
            all(target_arch = "wasm32", target_feature = "simd128"),
        )))]
        {
            &SCALAR
        }
    }

    /// The plain set, which the others are compared with.
    pub fn reference() -> &'static Self {
        &SCALAR
    }

    /// Every set this processor can run, the plain reference first.
    pub fn available() -> impl Iterator<Item = &'static Self> {
        #[cfg(target_arch = "x86_64")]
        let more = [Some(&x86::SSE2), Some(Self::best())];
        #[cfg(not(target_arch = "x86_64"))]
        let more = [Some(Self::best()), None];
        let mut last = SCALAR.name;
        let more = more.into_iter().flatten().filter(move |k| {
            let new = k.name != last;
            last = k.name;
            new
        });
        std::iter::once(&SCALAR).chain(more)
    }

    /// `scalar`, `sse2`, `avx2`, `neon` or `simd128`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Sets every pixel.
    pub fn fill(&self, dst: &mut [u32], color: u32) {
        call!(self.fill(dst, color));
    }

    /// Paints one color over every pixel.
    pub fn over_solid(&self, dst: &mut [u32], color: u32) {
        call!(self.over_solid(dst, color));
    }

    /// Paints one color where the mask says.
    pub fn over_solid_mask(&self, dst: &mut [u32], mask: &[u8], color: u32) {
        call!(self.over_solid_mask(dst, mask, color));
    }

    /// Paints one color through a small mask with several rows, the first of which goes to the start of `dst`.
    ///
    /// `mask_stride` is a multiple of 8 and at most `dst_stride`.
    pub fn glyph(
        &self,
        dst: &mut [u32],
        dst_stride: usize,
        mask: &[u8],
        mask_stride: usize,
        color: u32,
    ) {
        if mask_stride == 0 || !mask_stride.is_multiple_of(8) || mask_stride > dst_stride {
            return;
        }
        call!(self.glyph(dst, dst_stride, mask, mask_stride, color));
    }

    /// Paints a row over another.
    pub fn over(&self, dst: &mut [u32], src: &[u32]) {
        call!(self.over(dst, src));
    }

    /// Paints a row over another where the mask says.
    pub fn over_mask(&self, dst: &mut [u32], src: &[u32], mask: &[u8]) {
        call!(self.over_mask(dst, src, mask));
    }

    /// Multiplies every channel by `a / 255`.
    pub fn scale(&self, dst: &mut [u32], a: u8) {
        call!(self.scale(dst, a));
    }

    /// Multiplies every channel by the mask.
    pub fn scale_mask(&self, dst: &mut [u32], mask: &[u8]) {
        call!(self.scale_mask(dst, mask));
    }

    /// Combines `src` with `dst`.
    pub fn blend(&self, mode: Blend, dst: &mut [u32], src: &[u32]) {
        call!(self.blend(mode, dst, src));
    }

    /// Multiplies two masks.
    pub fn mask_mul(&self, dst: &mut [u8], mask: &[u8]) {
        call!(self.mask_mul(dst, mask));
    }

    /// Multiplies a mask by `a / 255`.
    pub fn mask_scale(&self, dst: &mut [u8], a: u8) {
        call!(self.mask_scale(dst, a));
    }

    /// Exchanges red and blue. Windows usually want B, G, R, A.
    pub fn swap_rb(&self, dst: &mut [u32]) {
        call!(self.swap_rb(dst));
    }

    /// Averages squares of four pixels from two rows of twice the length.
    pub fn halve(&self, dst: &mut [u32], top: &[u32], bottom: &[u32]) {
        call!(self.halve(dst, top, bottom));
    }

    /// `out[i] = (x0 + i + 0.5) * step + start`
    pub fn linear(&self, out: &mut [f32], x0: i32, step: f32, start: f32) {
        call!(self.linear(out, x0, step, start));
    }

    /// Distances from the origin of `(x * m[0] + m[1], x * m[2] + m[3])`, for `x = x0 + i + 0.5`.
    pub fn radial(&self, out: &mut [f32], x0: i32, m: &[f32; 4]) {
        call!(self.radial(out, x0, m));
    }

    /// Clockwise angles of the same points from the x axis, in turns.
    pub fn conic(&self, out: &mut [f32], x0: i32, m: &[f32; 4]) {
        call!(self.conic(out, x0, m));
    }

    /// Adds `add`, within `-1.0..=1.0`, and wraps into `0.0..1.0`.
    pub fn turn(&self, out: &mut [f32], add: f32) {
        call!(self.turn(out, add));
    }

    /// Looks up colors along a ramp.
    pub fn ramp(&self, dst: &mut [u32], t: &[f32], ramp: &Ramp) {
        if !ramp.segments.is_empty() {
            call!(self.ramp(dst, t, ramp));
        }
    }

    /// Samples a texture along a line. Positions and steps are in 32.32 fixed point, and a whole number is the center
    /// of a pixel. Outside the texture its edge continues.
    pub fn bilinear(&self, dst: &mut [u32], tex: &Texture, at: [i64; 2], step: [i64; 2]) {
        call!(self.bilinear(dst, tex, at, step));
    }

    /// How many lines [`Kernels::weigh_lines`] takes at once.
    pub(crate) fn lines(&self) -> usize {
        self.lines
    }

    /// Weighs the pixels around each one of some lines with `n` pixels.
    ///
    /// `line` holds them pixel by pixel (all lines' first pixels, then all second pixels), with `weights.reach()` extra
    /// pixels at each end. Pixel `i` of line `l` goes to `dst[i * stride + l]`: rows become columns. `wide` is memory,
    /// twice as long as `line`.
    pub(crate) fn weigh_lines(
        &self,
        line: &[u32],
        wide: &mut [u32],
        dst: &mut [u32],
        stride: usize,
        n: usize,
        weights: &Weights,
    ) {
        assert!(line.len() >= (n + 2 * weights.reach()) * self.lines);
        assert!(wide.len() >= 2 * line.len());
        assert!(n == 0 || dst.len() >= (n - 1) * stride + self.lines);
        call!(self.weigh_lines(line, wide, dst, stride, n, weights));
    }

    /// `dst[i] += src[i] * w`
    pub fn add_scaled(&self, dst: &mut [f32], src: &[f32], w: f32) {
        call!(self.add_scaled(dst, src, w));
    }

    /// Converts `0.0..=1.0` to `0..=255`.
    pub fn to_bytes(&self, dst: &mut [u8], src: &[f32]) {
        call!(self.to_bytes(dst, src));
    }
}
