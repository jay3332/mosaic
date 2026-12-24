//! The hot loops, each with a plain reference version and vector versions that produce the same bytes.
//!
//! [`Kernels::best`] picks the fastest set for the running processor once. Everything the renderer does goes through
//! one of these tables, so a whole picture can be painted with each of them and compared.
//!
//! Pixels are premultiplied `0xAABBGGRR`: the bytes in memory are R, G, B, A on the little-endian processors Mosaic runs on.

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
    pub(crate) segments: Vec<Segment>,
}

/// Part of a [`Ramp`] on which the color changes at a constant rate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Segment {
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

/// Three box averages that together come close to a gaussian blur.
#[derive(Clone, Copy, Debug)]
pub struct BoxPlan {
    sizes: [usize; 3],
    scale: f32,
}

impl BoxPlan {
    /// Largest size of a box. Keeps every sum exact in `f32`.
    pub(crate) const MAX: usize = 32;

    /// Boxes for a standard deviation of at least 2.5 and at most 16 pixels.
    ///
    /// A factor of 2 would give the variance of the gaussian, and 1.88, which the SVG specification suggests, its peak.
    /// The one used here gives the smallest error of a blurred edge: 0.7% on average. The three sizes may differ by one,
    /// and are chosen so that their sum is odd, which puts the result in the middle of a pixel.
    pub(crate) fn new(sigma: f32) -> Self {
        let sum = ((3.0 * 1.95 * sigma - 1.0) * 0.5 + 0.5) as usize * 2 + 1;
        let sum = sum.clamp(3, 3 * Self::MAX - 1);
        let sizes = [sum / 3, (sum + 1) / 3, sum.div_ceil(3)];
        Self {
            sizes,
            scale: 1.0 / (sizes[0] * sizes[1] * sizes[2]) as f32,
        }
    }

    /// How many pixels on each side influence a pixel.
    pub(crate) fn reach(&self) -> usize {
        self.sizes.iter().sum::<usize>().saturating_sub(3) / 2
    }

    /// Steps between a pixel entering the sums and it being in the middle of them.
    fn delay(&self) -> usize {
        2 * self.reach()
    }
}

type Line = unsafe fn(&[u32], &mut [u32], usize, usize, &BoxPlan);
type Weigh = unsafe fn(&[u32], &mut [u32], usize, usize, &[f32]);

/// A set of kernels for one kind of processor.
///
/// Slices that belong together are processed up to the shorter length.
pub struct Kernels {
    name: &'static str,
    /// Lines handled at once by `blur_lines` and `weigh_lines`.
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
    swap_rb: unsafe fn(&mut [u32], &[u32]),
    halve: unsafe fn(&mut [u32], &[u32], &[u32]),
    linear: unsafe fn(&mut [f32], i32, f32, f32),
    radial: unsafe fn(&mut [f32], i32, &[f32; 4]),
    conic: unsafe fn(&mut [f32], i32, &[f32; 4]),
    turn: unsafe fn(&mut [f32], f32),
    ramp: unsafe fn(&mut [u32], &[f32], &Ramp),
    bilinear: unsafe fn(&mut [u32], &Texture, [i64; 2], [i64; 2]),
    blur_lines: Line,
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
    blur_lines: scalar::blur_line,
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

    /// Copies a row, exchanging red and blue. Windows usually want B, G, R, A.
    pub fn swap_rb(&self, dst: &mut [u32], src: &[u32]) {
        call!(self.swap_rb(dst, src));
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

    /// How many lines [`Kernels::blur_lines`] and [`Kernels::weigh_lines`] take at once.
    pub(crate) fn lines(&self) -> usize {
        self.lines
    }

    /// Blurs lines of `n` pixels.
    ///
    /// `line` holds them pixel by pixel (all lines' first pixels, then all second pixels), with `plan.reach()` extra
    /// pixels at each end. Pixel `i` of line `l` goes to `dst[i * stride + l]`: rows become columns.
    pub(crate) fn blur_lines(
        &self,
        line: &[u32],
        dst: &mut [u32],
        stride: usize,
        n: usize,
        plan: &BoxPlan,
    ) {
        assert!(line.len() >= (n + 2 * plan.reach()) * self.lines);
        assert!(n == 0 || dst.len() >= (n - 1) * stride + self.lines);
        call!(self.blur_lines(line, dst, stride, n, plan));
    }

    /// Like [`Kernels::blur_lines`], with explicit weights.
    pub(crate) fn weigh_lines(
        &self,
        line: &[u32],
        dst: &mut [u32],
        stride: usize,
        n: usize,
        weights: &[f32],
    ) {
        assert!(line.len() >= (n + weights.len()).saturating_sub(1) * self.lines);
        assert!(n == 0 || dst.len() >= (n - 1) * stride + self.lines);
        call!(self.weigh_lines(line, dst, stride, n, weights));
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
