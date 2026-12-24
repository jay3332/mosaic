//! The vector version of every kernel, written once over the small set of operations each instruction set provides.
//!
//! Integer kernels are exact, so any order of operations gives the reference's bytes. Floating-point kernels perform
//! the same additions, multiplications, divisions and square roots in the same order as the reference; all of those are
//! correctly rounded by IEEE 754, so the results are the same on every processor. No fused operations and no reciprocal
//! estimates.
//!
//! Everything here is `#[inline(always)]` and there are no closures around vectors: code that isn't inlined into the
//! function with the `#[target_feature]` attribute would be compiled without those instructions, and be many times
//! slower.

use super::scalar::{self, ATAN, ATAN_TINY};
use super::{Blend, BoxPlan, Ramp, Texture};

/// One instruction set. A value of the type is proof that the processor has it.
pub(super) trait Simd: Copy {
    /// Pixels, `f32`s or `u32`s per vector: 4 or 8.
    const PX: usize;
    /// An integer vector, seen as bytes, 16-bit or 32-bit lanes.
    type I: Copy;
    /// Vector of `f32`, also used for the results of comparisons.
    type F: Copy;

    /// Reads `PX` pixels, without alignment. `p` must be valid for that.
    unsafe fn load(self, p: *const u32) -> Self::I;
    /// Writes `PX` pixels, without alignment. `p` must be valid for that.
    unsafe fn store(self, p: *mut u32, v: Self::I);
    /// Reads `PX` bytes and repeats each of them in the four bytes of a pixel. `p` must be valid for that.
    unsafe fn load_mask(self, p: *const u8) -> Self::I;
    /// Reads the first `n` pixels of a vector, fewer than `PX`; the others are anything. `p` must be valid for that.
    #[inline(always)]
    unsafe fn load_part(self, p: *const u32, n: usize) -> Self::I {
        let mut all = [0; 8];
        // SAFETY: as required of the caller, and `n` is less than 8.
        unsafe {
            for i in 0..n.min(7) {
                all[i] = p.add(i).read();
            }
            self.load(all.as_ptr())
        }
    }
    /// Writes the first `n` pixels of a vector, fewer than `PX`. `p` must be valid for that.
    #[inline(always)]
    unsafe fn store_part(self, p: *mut u32, n: usize, v: Self::I) {
        let mut all = [0; 8];
        // SAFETY: as required of the caller, and `n` is less than 8.
        unsafe {
            self.store(all.as_mut_ptr(), v);
            for i in 0..n.min(7) {
                p.add(i).write(all[i]);
            }
        }
    }
    /// Reads `PX / 4` pixels and gives each channel 32 bits. `p` must be valid for that.
    unsafe fn load_channels(self, p: *const u32) -> Self::I;
    /// The reverse, for values up to 255. `p` must be valid for writing `PX / 4` pixels.
    unsafe fn store_channels(self, p: *mut u32, v: Self::I);
    /// Reads `PX` floats. `p` must be valid for that.
    unsafe fn load_f(self, p: *const f32) -> Self::F;
    /// Writes `PX` floats. `p` must be valid for that.
    unsafe fn store_f(self, p: *mut f32, v: Self::F);
    /// Writes 32-bit lanes with values up to 255 as `PX` bytes. `p` must be valid for that.
    unsafe fn store_bytes(self, p: *mut u8, v: Self::I);

    /// The same 32 bits in every lane.
    fn splat(self, v: u32) -> Self::I;
    /// Gives the bytes of one half of the pixels 16 bits each.
    fn low(self, v: Self::I) -> Self::I;
    /// The other half.
    fn high(self, v: Self::I) -> Self::I;
    /// Joins what `low` and `high` separated. Lanes above 255 (and below 32768) become 255.
    fn narrow(self, low: Self::I, high: Self::I) -> Self::I;
    /// Repeats the alpha of each pixel in its four 16-bit lanes.
    fn alpha16(self, v: Self::I) -> Self::I;
    /// Low half of the product of 16-bit lanes.
    fn mul16(self, a: Self::I, b: Self::I) -> Self::I;
    /// High half of the product of unsigned 16-bit lanes.
    fn mul_high16(self, a: Self::I, b: Self::I) -> Self::I;
    /// Wrapping sum of 16-bit lanes.
    fn add16(self, a: Self::I, b: Self::I) -> Self::I;
    /// Wrapping difference of 16-bit lanes.
    fn sub16(self, a: Self::I, b: Self::I) -> Self::I;
    /// Difference of unsigned 16-bit lanes, at least 0.
    fn drop16(self, a: Self::I, b: Self::I) -> Self::I;
    /// All ones where 16-bit lanes are equal.
    fn equal16(self, a: Self::I, b: Self::I) -> Self::I;
    /// Shifts 16-bit lanes to the right.
    fn shr16<const N: i32>(self, v: Self::I) -> Self::I;
    /// Sum of bytes, at most 255.
    fn add8(self, a: Self::I, b: Self::I) -> Self::I;
    /// Wrapping sum of 32-bit lanes.
    fn add32(self, a: Self::I, b: Self::I) -> Self::I;
    /// Wrapping difference of 32-bit lanes.
    fn sub32(self, a: Self::I, b: Self::I) -> Self::I;
    /// Shifts 32-bit lanes to the left.
    fn shl32<const N: i32>(self, v: Self::I) -> Self::I;
    /// Shifts 32-bit lanes to the right.
    fn shr32<const N: i32>(self, v: Self::I) -> Self::I;
    fn and(self, a: Self::I, b: Self::I) -> Self::I;
    fn or(self, a: Self::I, b: Self::I) -> Self::I;
    fn xor(self, a: Self::I, b: Self::I) -> Self::I;
    /// The pixels with even positions of `a` followed by `b`.
    fn evens(self, a: Self::I, b: Self::I) -> Self::I;
    /// The pixels with odd positions of `a` followed by `b`.
    fn odds(self, a: Self::I, b: Self::I) -> Self::I;

    fn splat_f(self, v: f32) -> Self::F;
    fn add_f(self, a: Self::F, b: Self::F) -> Self::F;
    fn sub_f(self, a: Self::F, b: Self::F) -> Self::F;
    fn mul_f(self, a: Self::F, b: Self::F) -> Self::F;
    fn div_f(self, a: Self::F, b: Self::F) -> Self::F;
    fn sqrt_f(self, v: Self::F) -> Self::F;
    fn abs_f(self, v: Self::F) -> Self::F;
    /// `if a < b { a } else { b }`
    fn min_f(self, a: Self::F, b: Self::F) -> Self::F;
    /// `if a > b { a } else { b }`
    fn max_f(self, a: Self::F, b: Self::F) -> Self::F;
    fn less(self, a: Self::F, b: Self::F) -> Self::F;
    /// `a` where the comparison `c` held, otherwise `b`.
    fn select(self, c: Self::F, a: Self::F, b: Self::F) -> Self::F;
    /// Whether the comparison held in every lane.
    fn all(self, c: Self::F) -> bool;
    /// Rounds toward zero.
    fn to_int(self, v: Self::F) -> Self::I;
    /// From signed 32-bit lanes.
    fn to_float(self, v: Self::I) -> Self::F;
}

/// `round(v / 255)` in 16-bit lanes.
#[inline(always)]
fn div255<S: Simd>(s: S, v: S::I) -> S::I {
    let v = s.add16(v, s.splat(0x0080_0080));
    s.shr16::<8>(s.add16(v, s.shr16::<8>(v)))
}

#[inline(always)]
fn mul_div255<S: Simd>(s: S, a: S::I, b: S::I) -> S::I {
    div255(s, s.mul16(a, b))
}

/// `255 - v` for 16-bit lanes up to 255.
#[inline(always)]
fn invert16<S: Simd>(s: S, v: S::I) -> S::I {
    s.xor(v, s.splat(0x00ff_00ff))
}

/// Multiplies bytes and divides by 255.
#[inline(always)]
fn mul8<S: Simd>(s: S, a: S::I, b: S::I) -> S::I {
    let low = mul_div255(s, s.low(a), s.low(b));
    let high = mul_div255(s, s.high(a), s.high(b));
    s.narrow(low, high)
}

/// `src` in front of `dst`.
#[inline(always)]
fn over_v<S: Simd>(s: S, dst: S::I, src: S::I) -> S::I {
    let low = behind16(s, s.low(dst), s.low(src));
    let high = behind16(s, s.high(dst), s.high(src));
    s.add8(src, s.narrow(low, high))
}

/// What is left of half a vector `d` behind `src`.
#[inline(always)]
fn behind16<S: Simd>(s: S, d: S::I, src: S::I) -> S::I {
    mul_div255(s, d, invert16(s, s.alpha16(src)))
}

/// The same color through a mask in front of `d`, for half a vector.
#[inline(always)]
fn cover16<S: Simd>(s: S, color: S::I, d: S::I, mask: S::I) -> S::I {
    let src = mul_div255(s, color, mask);
    s.add16(src, behind16(s, d, src))
}

/// Applies a function or macro to the four values of an array.
macro_rules! each {
    ($v:expr, |$x:ident| $e:expr) => {{
        let [a, b, c, d] = $v;
        [
            {
                let $x = a;
                $e
            },
            {
                let $x = b;
                $e
            },
            {
                let $x = c;
                $e
            },
            {
                let $x = d;
                $e
            },
        ]
    }};
}

/// Four vectors, each with the same number in every lane.
#[inline(always)]
fn splat4<S: Simd>(s: S, v: &[f32; 4]) -> [S::F; 4] {
    each!(*v, |v| s.splat_f(v))
}

/// Calls `$vector` with `i` at every multiple of `$step` that fits in `$n`, and `$rest` with the first position left.
macro_rules! steps {
    ($n:expr, $step:expr, |$i:ident| $vector:block, |$j:ident| $rest:expr) => {
        let n = $n;
        let mut $i = 0;
        while $i + $step <= n {
            // SAFETY: `$i + $step` elements exist in every slice, since `n` is the length of the shortest one.
            unsafe { $vector }
            $i += $step;
        }
        if $i < n {
            let $j = $i;
            $rest;
        }
    };
}

#[inline(always)]
pub(super) fn fill<S: Simd>(s: S, dst: &mut [u32], color: u32) {
    let c = s.splat(color);
    let p = dst.as_mut_ptr();
    steps!(dst.len(), S::PX, |i| { s.store(p.add(i), c) }, |i| dst[i..]
        .fill(color));
}

#[inline(always)]
pub(super) fn over_solid<S: Simd>(s: S, dst: &mut [u32], color: u32) {
    let c = s.splat(color);
    let rest = s.splat((255 - (color >> 24)) * 0x0001_0001);
    let p = dst.as_mut_ptr();
    steps!(
        dst.len(),
        S::PX,
        |i| {
            let d = s.load(p.add(i));
            let low = mul_div255(s, s.low(d), rest);
            let high = mul_div255(s, s.high(d), rest);
            s.store(p.add(i), s.add8(c, s.narrow(low, high)));
        },
        |i| {
            let n = dst.len() - i;
            // SAFETY: `n` pixels are left, fewer than a vector has.
            unsafe {
                let d = s.load_part(p.add(i), n);
                let low = mul_div255(s, s.low(d), rest);
                let high = mul_div255(s, s.high(d), rest);
                s.store_part(p.add(i), n, s.add8(c, s.narrow(low, high)));
            }
        }
    );
}

/// Whether `PX` mask bytes are all 0 or all 255.
///
/// # Safety
/// `p` must be valid for reading `PX` bytes.
#[inline(always)]
unsafe fn uniform<S: Simd>(p: *const u8) -> (bool, bool) {
    // SAFETY: as required of the caller; byte arrays have no alignment.
    unsafe {
        if S::PX == 8 {
            let m = u64::from_ne_bytes(*p.cast::<[u8; 8]>());
            (m == 0, m == u64::MAX)
        } else {
            let m = u32::from_ne_bytes(*p.cast::<[u8; 4]>());
            (m == 0, m == u32::MAX)
        }
    }
}

/// One to seven bytes, followed by zeros.
#[inline(always)]
fn first_bytes(v: &[u8]) -> u64 {
    // Reading some of them twice is faster than one after the other.
    let n = v.len();
    if let (Some(a), Some(b)) = (v.first_chunk(), v.last_chunk()) {
        u64::from(u32::from_le_bytes(*a)) | u64::from(u32::from_le_bytes(*b)) << (8 * (n - 4))
    } else {
        let byte = |i: usize| u64::from(v[i]) << (8 * i);
        byte(0) | byte(n / 2) | byte(n - 1)
    }
}

#[inline(always)]
pub(super) fn over_solid_mask<S: Simd>(s: S, dst: &mut [u32], mask: &[u8], color: u32) {
    let c = s.splat(color);
    // The low half is as good as the high one, since all pixels are the same.
    let c16 = s.low(c);
    let opaque = color >> 24 == 255;
    let (p, m) = (dst.as_mut_ptr(), mask.as_ptr());
    steps!(
        dst.len().min(mask.len()),
        S::PX,
        |i| {
            let (none, full) = uniform::<S>(m.add(i));
            if none {
            } else if full && opaque {
                s.store(p.add(i), c);
            } else {
                let mask = s.load_mask(m.add(i));
                let d = s.load(p.add(i));
                let low = cover16(s, c16, s.low(d), s.low(mask));
                let high = cover16(s, c16, s.high(d), s.high(mask));
                s.store(p.add(i), s.narrow(low, high));
            }
        },
        |i| {
            let n = dst.len().min(mask.len()) - i;
            let part = first_bytes(&mask[i..i + n]);
            if part != 0 {
                // SAFETY: `n` pixels are left, fewer than a vector has, and `part` is as long as the longest vector.
                unsafe {
                    let mask = s.load_mask(part.to_le_bytes().as_ptr());
                    let d = s.load_part(p.add(i), n);
                    let low = cover16(s, c16, s.low(d), s.low(mask));
                    let high = cover16(s, c16, s.high(d), s.high(mask));
                    s.store_part(p.add(i), n, s.narrow(low, high));
                }
            }
        }
    );
}

#[inline(always)]
pub(super) fn glyph<S: Simd>(
    s: S,
    dst: &mut [u32],
    dst_stride: usize,
    mask: &[u8],
    mask_stride: usize,
    color: u32,
) {
    for (d, m) in dst
        .chunks_mut(dst_stride)
        .zip(mask.chunks_exact(mask_stride))
    {
        over_solid_mask(s, d, m, color);
    }
}

#[inline(always)]
pub(super) fn over<S: Simd>(s: S, dst: &mut [u32], src: &[u32]) {
    let (p, q) = (dst.as_mut_ptr(), src.as_ptr());
    steps!(
        dst.len().min(src.len()),
        S::PX,
        |i| { s.store(p.add(i), over_v(s, s.load(p.add(i)), s.load(q.add(i)))) },
        |i| scalar::over(&mut dst[i..], &src[i..])
    );
}

#[inline(always)]
pub(super) fn over_mask<S: Simd>(s: S, dst: &mut [u32], src: &[u32], mask: &[u8]) {
    let (p, q, m) = (dst.as_mut_ptr(), src.as_ptr(), mask.as_ptr());
    steps!(
        dst.len().min(src.len()).min(mask.len()),
        S::PX,
        |i| {
            let src = mul8(s, s.load(q.add(i)), s.load_mask(m.add(i)));
            s.store(p.add(i), over_v(s, s.load(p.add(i)), src));
        },
        |i| scalar::over_mask(&mut dst[i..], &src[i..], &mask[i..])
    );
}

#[inline(always)]
pub(super) fn scale<S: Simd>(s: S, dst: &mut [u32], a: u8) {
    let m = s.splat(u32::from(a) * 0x0101_0101);
    let p = dst.as_mut_ptr();
    steps!(
        dst.len(),
        S::PX,
        |i| { s.store(p.add(i), mul8(s, s.load(p.add(i)), m)) },
        |i| scalar::scale(&mut dst[i..], a)
    );
}

#[inline(always)]
pub(super) fn scale_mask<S: Simd>(s: S, dst: &mut [u32], mask: &[u8]) {
    let (p, m) = (dst.as_mut_ptr(), mask.as_ptr());
    steps!(
        dst.len().min(mask.len()),
        S::PX,
        |i| {
            let v = mul8(s, s.load(p.add(i)), s.load_mask(m.add(i)));
            s.store(p.add(i), v);
        },
        |i| scalar::scale_mask(&mut dst[i..], &mask[i..])
    );
}

#[inline(always)]
fn min16<S: Simd>(s: S, a: S::I, b: S::I) -> S::I {
    s.sub16(a, s.drop16(a, b))
}

#[inline(always)]
fn max16<S: Simd>(s: S, a: S::I, b: S::I) -> S::I {
    s.add16(b, s.drop16(a, b))
}

/// Half a vector of the reference's `blend_channel`, with the right alpha.
#[inline(always)]
fn blend16<S: Simd>(s: S, mode: Blend, d: S::I, src: S::I) -> S::I {
    let (sa, da) = (s.alpha16(src), s.alpha16(d));
    let (sr, dr) = (invert16(s, sa), invert16(s, da));
    let sum = s.add16(src, d);
    macro_rules! mul {
        ($a:expr, $b:expr) => {
            mul_div255(s, $a, $b)
        };
    }
    macro_rules! double {
        ($v:expr) => {{
            let v = $v;
            s.add16(v, v)
        }};
    }
    let v = match mode {
        Blend::Normal => s.add16(src, mul!(d, sr)),
        Blend::Multiply => s.add16(s.add16(mul!(src, dr), mul!(d, sr)), mul!(src, d)),
        Blend::Screen => s.drop16(sum, mul!(src, d)),
        Blend::Overlay => {
            let dark = mul!(double!(d), src);
            let rest = mul!(double!(s.drop16(da, d)), s.drop16(sa, src));
            let light = s.drop16(mul!(sa, da), rest);
            let is_dark = s.equal16(s.drop16(double!(d), da), s.splat(0));
            let both = s.or(
                s.and(dark, is_dark),
                s.and(light, s.xor(is_dark, s.splat(u32::MAX))),
            );
            s.add16(s.add16(mul!(src, dr), mul!(d, sr)), both)
        }
        Blend::Darken => {
            let larger = max16(s, s.mul16(src, da), s.mul16(d, sa));
            s.drop16(sum, div255(s, larger))
        }
        Blend::Lighten => {
            let smaller = min16(s, s.mul16(src, da), s.mul16(d, sa));
            s.drop16(sum, div255(s, smaller))
        }
        Blend::Plus => sum,
        Blend::Difference => {
            let smaller = min16(s, s.mul16(src, da), s.mul16(d, sa));
            s.drop16(sum, double!(div255(s, smaller)))
        }
    };
    let alpha = match mode {
        Blend::Plus => min16(s, s.add16(sa, da), s.splat(0x00ff_00ff)),
        _ => s.add16(sa, mul!(da, sr)),
    };
    min16(s, v, alpha)
}

#[inline(always)]
pub(super) fn blend<S: Simd>(s: S, mode: Blend, dst: &mut [u32], src: &[u32]) {
    // The alpha lanes of `blend16` hold at most the alpha; `alpha_of` recomputes it for them.
    let color = s.splat(0x00ff_ffff);
    let (p, q) = (dst.as_mut_ptr(), src.as_ptr());
    steps!(
        dst.len().min(src.len()),
        S::PX,
        |i| {
            let (d, src) = (s.load(p.add(i)), s.load(q.add(i)));
            let low = blend16(s, mode, s.low(d), s.low(src));
            let high = blend16(s, mode, s.high(d), s.high(src));
            let alpha = match mode {
                Blend::Plus => s.add8(d, src),
                _ => over_v(s, d, src),
            };
            let v = s.or(
                s.and(s.narrow(low, high), color),
                s.and(alpha, s.xor(color, s.splat(u32::MAX))),
            );
            s.store(p.add(i), v);
        },
        |i| scalar::blend(mode, &mut dst[i..], &src[i..])
    );
}

#[inline(always)]
pub(super) fn mask_mul<S: Simd>(s: S, dst: &mut [u8], mask: &[u8]) {
    let (p, m) = (dst.as_mut_ptr(), mask.as_ptr());
    steps!(
        dst.len().min(mask.len()),
        S::PX * 4,
        |i| {
            let v = mul8(s, s.load(p.add(i).cast()), s.load(m.add(i).cast()));
            s.store(p.add(i).cast(), v);
        },
        |i| scalar::mask_mul(&mut dst[i..], &mask[i..])
    );
}

#[inline(always)]
pub(super) fn mask_scale<S: Simd>(s: S, dst: &mut [u8], a: u8) {
    let m = s.splat(u32::from(a) * 0x0101_0101);
    let p = dst.as_mut_ptr();
    steps!(
        dst.len(),
        S::PX * 4,
        |i| { s.store(p.add(i).cast(), mul8(s, s.load(p.add(i).cast()), m)) },
        |i| scalar::mask_scale(&mut dst[i..], a)
    );
}

#[inline(always)]
pub(super) fn swap_rb<S: Simd>(s: S, dst: &mut [u32], src: &[u32]) {
    let (green_alpha, low) = (s.splat(0xff00_ff00), s.splat(0xff));
    let (p, q) = (dst.as_mut_ptr(), src.as_ptr());
    steps!(
        dst.len().min(src.len()),
        S::PX,
        |i| {
            let v = s.load(q.add(i));
            let blue = s.and(s.shr32::<16>(v), low);
            let red = s.shl32::<16>(s.and(v, low));
            s.store(p.add(i), s.or(s.and(v, green_alpha), s.or(blue, red)));
        },
        |i| scalar::swap_rb(&mut dst[i..], &src[i..])
    );
}

/// The rounded average of four vectors with 16-bit lanes.
#[inline(always)]
fn average16<S: Simd>(s: S, v: [S::I; 4]) -> S::I {
    let sum = s.add16(s.add16(v[0], v[1]), s.add16(v[2], v[3]));
    s.shr16::<2>(s.add16(sum, s.splat(0x0002_0002)))
}

#[inline(always)]
pub(super) fn halve<S: Simd>(s: S, dst: &mut [u32], top: &[u32], bottom: &[u32]) {
    let (p, t, b) = (dst.as_mut_ptr(), top.as_ptr(), bottom.as_ptr());
    steps!(
        dst.len().min(top.len() / 2).min(bottom.len() / 2),
        S::PX,
        |i| {
            let (t0, t1) = (s.load(t.add(2 * i)), s.load(t.add(2 * i + S::PX)));
            let (b0, b1) = (s.load(b.add(2 * i)), s.load(b.add(2 * i + S::PX)));
            let four = [
                s.evens(t0, t1),
                s.odds(t0, t1),
                s.evens(b0, b1),
                s.odds(b0, b1),
            ];
            let low = average16(s, each!(four, |v| s.low(v)));
            let high = average16(s, each!(four, |v| s.high(v)));
            s.store(p.add(i), s.narrow(low, high));
        },
        |i| scalar::halve(&mut dst[i..], &top[2 * i..], &bottom[2 * i..])
    );
}

/// Counts the lanes: 0, 1, 2 and so on.
#[inline(always)]
fn count<S: Simd>(s: S) -> S::I {
    const COUNT: [u32; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
    // SAFETY: vectors have at most eight lanes.
    unsafe { s.load(COUNT.as_ptr()) }
}

/// The centers of the pixels from `x0 + i` on.
#[inline(always)]
fn centers<S: Simd>(s: S, x0: i32, i: usize) -> S::F {
    let x = s.add32(s.splat(x0.wrapping_add(i as i32) as u32), count(s));
    s.add_f(s.to_float(x), s.splat_f(0.5))
}

#[inline(always)]
pub(super) fn linear<S: Simd>(s: S, out: &mut [f32], x0: i32, step: f32, start: f32) {
    let (a, b) = (s.splat_f(step), s.splat_f(start));
    let p = out.as_mut_ptr();
    steps!(
        out.len(),
        S::PX,
        |i| { s.store_f(p.add(i), s.add_f(s.mul_f(centers(s, x0, i), a), b)) },
        |i| scalar::linear(&mut out[i..], x0.wrapping_add(i as i32), step, start)
    );
}

#[inline(always)]
pub(super) fn radial<S: Simd>(s: S, out: &mut [f32], x0: i32, m: &[f32; 4]) {
    let v = splat4(s, m);
    let p = out.as_mut_ptr();
    steps!(
        out.len(),
        S::PX,
        |i| {
            let x = centers(s, x0, i);
            let a = s.add_f(s.mul_f(x, v[0]), v[1]);
            let b = s.add_f(s.mul_f(x, v[2]), v[3]);
            let sum = s.add_f(s.mul_f(a, a), s.mul_f(b, b));
            s.store_f(p.add(i), s.sqrt_f(sum));
        },
        |i| scalar::radial(&mut out[i..], x0.wrapping_add(i as i32), m)
    );
}

#[inline(always)]
pub(super) fn conic<S: Simd>(s: S, out: &mut [f32], x0: i32, m: &[f32; 4]) {
    let v = splat4(s, m);
    let zero = s.splat_f(0.0);
    let p = out.as_mut_ptr();
    steps!(
        out.len(),
        S::PX,
        |i| {
            let x = centers(s, x0, i);
            let a = s.add_f(s.mul_f(x, v[0]), v[1]);
            let b = s.add_f(s.mul_f(x, v[2]), v[3]);
            let (ax, ay) = (s.abs_f(a), s.abs_f(b));
            let (low, high) = (s.min_f(ax, ay), s.max_f(ay, ax));
            // The larger one is not NaN, so this order gives the reference's result.
            let q = s.div_f(low, s.max_f(high, s.splat_f(ATAN_TINY)));
            let q2 = s.mul_f(q, q);
            let mut t = s.splat_f(ATAN[5]);
            for k in [4, 3, 2, 1, 0] {
                t = s.add_f(s.mul_f(t, q2), s.splat_f(ATAN[k]));
            }
            t = s.mul_f(t, q);
            t = s.select(s.less(ax, ay), s.sub_f(s.splat_f(0.25), t), t);
            t = s.select(s.less(a, zero), s.sub_f(s.splat_f(0.5), t), t);
            t = s.select(s.less(b, zero), s.sub_f(s.splat_f(1.0), t), t);
            s.store_f(p.add(i), t);
        },
        |i| scalar::conic(&mut out[i..], x0.wrapping_add(i as i32), m)
    );
}

#[inline(always)]
pub(super) fn turn<S: Simd>(s: S, out: &mut [f32], add: f32) {
    let (zero, one, a) = (s.splat_f(0.0), s.splat_f(1.0), s.splat_f(add));
    let p = out.as_mut_ptr();
    steps!(
        out.len(),
        S::PX,
        |i| {
            let v = s.add_f(s.load_f(p.add(i)), a);
            let v = s.select(s.less(v, zero), s.add_f(v, one), v);
            let v = s.select(s.less(v, one), v, s.sub_f(v, one));
            s.store_f(p.add(i), v);
        },
        |i| scalar::turn(&mut out[i..], add)
    );
}

#[inline(always)]
pub(super) fn ramp<S: Simd>(s: S, dst: &mut [u32], t: &[f32], ramp: &Ramp) {
    let segments = &ramp.segments;
    let n = dst.len().min(t.len());
    let Some(first) = segments.first().filter(|_| n > 0) else {
        return;
    };
    let zero = s.splat_f(0.0);
    let (limit, half) = (s.splat_f(255.0), s.splat_f(0.5));
    // The segment in use, and the positions it covers. An empty range makes the first round look for it.
    let mut start = s.splat_f(f32::INFINITY);
    let mut end = start;
    let mut origin = zero;
    let mut base = splat4(s, &first.base);
    let mut slope = base;
    let (p, q) = (dst.as_mut_ptr(), t.as_ptr());
    steps!(
        n,
        S::PX,
        |i| {
            let v = s.load_f(q.add(i));
            if leaves(s, v, start, end) {
                let mut k = segments.len() - 1;
                while k > 0 && t[i] < segments[k].start {
                    k -= 1;
                }
                let seg = &segments[k];
                start = s.splat_f(if k == 0 { f32::NEG_INFINITY } else { seg.start });
                end = s.splat_f(segments.get(k + 1).map_or(f32::INFINITY, |next| next.start));
                origin = s.splat_f(seg.origin);
                base = splat4(s, &seg.base);
                slope = splat4(s, &seg.slope);
            }
            if leaves(s, v, start, end) {
                scalar::ramp(&mut dst[i..i + S::PX], &t[i..], ramp);
            } else {
                let v = s.sub_f(v, origin);
                let [r, g, b, a] = each!([0, 1, 2, 3], |c| {
                    let v = s.add_f(s.mul_f(v, slope[c]), base[c]);
                    s.min_f(s.max_f(v, zero), limit)
                });
                let [r, g, b, a] = each!([r, g, b, a], |v| s.to_int(s.add_f(s.min_f(v, a), half)));
                let rg = s.or(r, s.shl32::<8>(g));
                let ba = s.or(s.shl32::<16>(b), s.shl32::<24>(a));
                s.store(p.add(i), s.or(rg, ba));
            }
        },
        |i| scalar::ramp(&mut dst[i..], &t[i..], ramp)
    );
}

/// Whether any lane is not in `start..end`.
#[inline(always)]
fn leaves<S: Simd>(s: S, v: S::F, start: S::F, end: S::F) -> bool {
    let after = s.select(s.less(v, start), s.splat_f(0.0), one_bits(s));
    !s.all(s.less(v, end)) || !s.all(after)
}

/// A comparison that holds everywhere.
#[inline(always)]
fn one_bits<S: Simd>(s: S) -> S::F {
    s.less(s.splat_f(0.0), s.splat_f(1.0))
}

/// Interpolates between four corners, for half a vector. `fx` and `fy` are in 256ths.
#[inline(always)]
fn mix16<S: Simd>(s: S, [tl, tr, bl, br]: [S::I; 4], fx: S::I, fy: S::I) -> S::I {
    let top = s.sub16(s.splat(0x0100_0100), fy);
    let left = s.add16(s.mul16(tl, top), s.mul16(bl, fy));
    let right = s.add16(s.mul16(tr, top), s.mul16(br, fy));
    // Times 256, so that the high half of the product is the product divided by 256.
    let fx = s.shl32::<8>(fx);
    let v = s.add16(
        s.sub16(left, s.mul_high16(left, fx)),
        s.mul_high16(right, fx),
    );
    s.shr16::<8>(s.add16(v, s.splat(0x0080_0080)))
}

#[inline(always)]
pub(super) fn bilinear<S: Simd>(
    s: S,
    dst: &mut [u32],
    tex: &Texture,
    at: [i64; 2],
    step: [i64; 2],
) {
    let [mut u, mut v] = at;
    let p = dst.as_mut_ptr();
    steps!(
        dst.len(),
        S::PX,
        |i| {
            let mut corner = [[0_u32; 8]; 4];
            let (mut fx, mut fy) = ([0_u32; 8], [0_u32; 8]);
            for k in 0..S::PX {
                let (index, x, y) = scalar::neighbors(tex, u, v);
                for (corner, i) in corner.iter_mut().zip(index) {
                    // `neighbors` limits positions to the texture, whose size matches its pixels.
                    corner[k] = *tex.pixels.get_unchecked(i);
                }
                fx[k] = x * 0x0101_0101;
                fy[k] = y * 0x0101_0101;
                u = u.wrapping_add(step[0]);
                v = v.wrapping_add(step[1]);
            }
            let corner = each!(corner, |c| s.load(c.as_ptr()));
            let (fx, fy) = (s.load(fx.as_ptr()), s.load(fy.as_ptr()));
            let low = mix16(s, each!(corner, |c| s.low(c)), s.low(fx), s.low(fy));
            let high = mix16(s, each!(corner, |c| s.high(c)), s.high(fx), s.high(fy));
            s.store(p.add(i), s.narrow(low, high));
        },
        |i| scalar::bilinear(&mut dst[i..], tex, [u, v], step)
    );
}

#[inline(always)]
pub(super) fn blur_lines<S: Simd>(
    s: S,
    line: &[u32],
    dst: &mut [u32],
    stride: usize,
    n: usize,
    plan: &BoxPlan,
) {
    let lines = S::PX / 4;
    let [d0, d1, d2] = plan.sizes;
    let zero = s.splat(0);
    let mut first = [zero; BoxPlan::MAX];
    let mut second = [zero; BoxPlan::MAX];
    let (mut a, mut b, mut c) = (zero, zero, zero);
    let (mut i1, mut i2) = (0, 0);
    let (scale, half) = (s.splat_f(plan.scale), s.splat_f(0.5));
    let delay = plan.delay();
    let count = n + delay;
    assert!(line.len() >= count * lines);
    assert!(n == 0 || dst.len() >= (n - 1) * stride + lines);
    let (p, q) = (dst.as_mut_ptr(), line.as_ptr());
    for i in 0..count {
        // SAFETY: `i < count`, checked against the length of `line` above.
        let enter = unsafe { s.load_channels(q.add(i * lines)) };
        a = s.add32(a, enter);
        if i >= d0 {
            // SAFETY: an earlier position than the one just read.
            a = s.sub32(a, unsafe { s.load_channels(q.add((i - d0) * lines)) });
        }
        b = s.sub32(s.add32(b, a), first[i1]);
        c = s.sub32(s.add32(c, b), second[i2]);
        first[i1] = a;
        second[i2] = b;
        i1 = if i1 + 1 == d1 { 0 } else { i1 + 1 };
        i2 = if i2 + 1 == d2 { 0 } else { i2 + 1 };
        if i >= delay {
            let v = s.to_int(s.add_f(s.mul_f(s.to_float(c), scale), half));
            // SAFETY: `i - delay < n`, checked against the length of `dst` above.
            unsafe { s.store_channels(p.add((i - delay) * stride), v) };
        }
    }
}

#[inline(always)]
pub(super) fn weigh_lines<S: Simd>(
    s: S,
    line: &[u32],
    dst: &mut [u32],
    stride: usize,
    n: usize,
    weights: &[f32],
) {
    let lines = S::PX / 4;
    assert!(line.len() >= (n + weights.len()).saturating_sub(1) * lines);
    assert!(n == 0 || dst.len() >= (n - 1) * stride + lines);
    let (p, q) = (dst.as_mut_ptr(), line.as_ptr());
    for i in 0..n {
        let mut sum = s.splat_f(0.0);
        for (k, &w) in weights.iter().enumerate() {
            // SAFETY: `i + k < n + weights.len() - 1`, checked against the length of `line` above.
            let v = unsafe { s.load_channels(q.add((i + k) * lines)) };
            sum = s.add_f(sum, s.mul_f(s.to_float(v), s.splat_f(w)));
        }
        let v = s.min_f(s.add_f(sum, s.splat_f(0.5)), s.splat_f(255.0));
        // SAFETY: `i < n`, checked against the length of `dst` above.
        unsafe { s.store_channels(p.add(i * stride), s.to_int(v)) };
    }
}

#[inline(always)]
pub(super) fn add_scaled<S: Simd>(s: S, dst: &mut [f32], src: &[f32], w: f32) {
    let weight = s.splat_f(w);
    let (p, q) = (dst.as_mut_ptr(), src.as_ptr());
    steps!(
        dst.len().min(src.len()),
        S::PX,
        |i| {
            let v = s.mul_f(s.load_f(q.add(i)), weight);
            s.store_f(p.add(i), s.add_f(s.load_f(p.add(i)), v));
        },
        |i| scalar::add_scaled(&mut dst[i..], &src[i..], w)
    );
}

#[inline(always)]
pub(super) fn to_bytes<S: Simd>(s: S, dst: &mut [u8], src: &[f32]) {
    let (zero, limit, half) = (s.splat_f(0.0), s.splat_f(255.0), s.splat_f(0.5));
    let (p, q) = (dst.as_mut_ptr(), src.as_ptr());
    steps!(
        dst.len().min(src.len()),
        S::PX,
        |i| {
            let v = s.mul_f(s.load_f(q.add(i)), limit);
            let v = s.min_f(s.max_f(v, zero), limit);
            s.store_bytes(p.add(i), s.to_int(s.add_f(v, half)));
        },
        |i| scalar::to_bytes(&mut dst[i..], &src[i..])
    );
}

/// Builds a [`super::Kernels`] table out of the functions above.
///
/// `$token` makes a value of the [`Simd`] type and may be unsafe; `[$attr]` goes on every function, so that the
/// operations are compiled into it with the right instructions.
macro_rules! table {
    ($name:ident, $label:literal, $token:expr, $lines:expr, $attr:tt) => {
        /// Kernels for one instruction set.
        pub(super) static $name: super::Kernels = super::Kernels {
            name: $label,
            lines: $lines,
            fill: $crate::kernels::vector::wrap!($attr $token, fill(dst: &mut [u32], color: u32)),
            over_solid: $crate::kernels::vector::wrap!($attr $token, over_solid(dst: &mut [u32], color: u32)),
            over_solid_mask: $crate::kernels::vector::wrap!($attr $token, over_solid_mask(dst: &mut [u32], mask: &[u8], color: u32)),
            glyph: $crate::kernels::vector::wrap!($attr $token, glyph(dst: &mut [u32], dst_stride: usize, mask: &[u8], mask_stride: usize, color: u32)),
            over: $crate::kernels::vector::wrap!($attr $token, over(dst: &mut [u32], src: &[u32])),
            over_mask: $crate::kernels::vector::wrap!($attr $token, over_mask(dst: &mut [u32], src: &[u32], mask: &[u8])),
            scale: $crate::kernels::vector::wrap!($attr $token, scale(dst: &mut [u32], a: u8)),
            scale_mask: $crate::kernels::vector::wrap!($attr $token, scale_mask(dst: &mut [u32], mask: &[u8])),
            blend: $crate::kernels::vector::wrap!($attr $token, blend(mode: super::Blend, dst: &mut [u32], src: &[u32])),
            mask_mul: $crate::kernels::vector::wrap!($attr $token, mask_mul(dst: &mut [u8], mask: &[u8])),
            mask_scale: $crate::kernels::vector::wrap!($attr $token, mask_scale(dst: &mut [u8], a: u8)),
            swap_rb: $crate::kernels::vector::wrap!($attr $token, swap_rb(dst: &mut [u32], src: &[u32])),
            halve: $crate::kernels::vector::wrap!($attr $token, halve(dst: &mut [u32], top: &[u32], bottom: &[u32])),
            linear: $crate::kernels::vector::wrap!($attr $token, linear(out: &mut [f32], x0: i32, step: f32, start: f32)),
            radial: $crate::kernels::vector::wrap!($attr $token, radial(out: &mut [f32], x0: i32, m: &[f32; 4])),
            conic: $crate::kernels::vector::wrap!($attr $token, conic(out: &mut [f32], x0: i32, m: &[f32; 4])),
            turn: $crate::kernels::vector::wrap!($attr $token, turn(out: &mut [f32], add: f32)),
            ramp: $crate::kernels::vector::wrap!($attr $token, ramp(dst: &mut [u32], t: &[f32], ramp: &super::Ramp)),
            bilinear: $crate::kernels::vector::wrap!($attr $token, bilinear(dst: &mut [u32], tex: &super::Texture, at: [i64; 2], step: [i64; 2])),
            blur_lines: $crate::kernels::vector::wrap!($attr $token, blur_lines(line: &[u32], dst: &mut [u32], stride: usize, n: usize, plan: &super::BoxPlan)),
            weigh_lines: $crate::kernels::vector::wrap!($attr $token, weigh_lines(line: &[u32], dst: &mut [u32], stride: usize, n: usize, weights: &[f32])),
            add_scaled: $crate::kernels::vector::wrap!($attr $token, add_scaled(dst: &mut [f32], src: &[f32], w: f32)),
            to_bytes: $crate::kernels::vector::wrap!($attr $token, to_bytes(dst: &mut [u8], src: &[f32])),
        };
    };
}

/// One function of a table: the generic kernel for one instruction set.
macro_rules! wrap {
    ([$($attr:meta)?] $token:expr, $name:ident($($arg:ident: $ty:ty),*)) => {{
        $(#[$attr])?
        unsafe fn $name($($arg: $ty),*) {
            // SAFETY: the caller has checked that the processor has the instructions.
            let token = unsafe { $token };
            $crate::kernels::vector::$name(token, $($arg),*);
        }
        $name
    }};
}

pub(super) use {table, wrap};
