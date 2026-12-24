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

use super::{Blend, Weights, scalar};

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
            for (i, v) in all.iter_mut().enumerate().take(n) {
                *v = p.add(i).read();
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
            for (i, &v) in all.iter().enumerate().take(n) {
                p.add(i).write(v);
            }
        }
    }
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

// Below the macros, so that it can use them.
mod float;
pub(super) use float::{add_scaled, bilinear, conic, linear, radial, ramp, to_bytes, turn};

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

#[inline(always)]
pub(super) fn weigh_lines<S: Simd>(
    s: S,
    line: &[u32],
    wide: &mut [u32],
    dst: &mut [u32],
    stride: usize,
    n: usize,
    weights: &Weights,
) {
    let reach = weights.reach();
    let count = n + 2 * reach;
    assert!(line.len() >= count * S::PX && wide.len() >= 2 * count * S::PX);
    assert!(n == 0 || dst.len() >= (n - 1) * stride + S::PX);
    let (p, q, r) = (dst.as_mut_ptr(), line.as_ptr(), wide.as_mut_ptr());
    // The channels with 16 bits, times 128: one half of each group of pixels, and then the other.
    for i in 0..count {
        // SAFETY: `i < count`, checked against the lengths of `line` and `wide` above.
        unsafe {
            let v = s.load(q.add(i * S::PX));
            s.store(r.add(2 * i * S::PX), s.shl32::<7>(s.low(v)));
            s.store(r.add((2 * i + 1) * S::PX), s.shl32::<7>(s.high(v)));
        }
    }
    let mut all = [s.splat(0); Weights::MAX_REACH + 1];
    for (to, w) in all.iter_mut().zip(weights.get()) {
        *to = s.splat(*w);
    }
    let add = s.splat(weights.add() * 0x0001_0001);
    for i in 0..n {
        let (mut low, mut high) = (add, add);
        for (d, &w) in all[..=reach].iter().enumerate() {
            // SAFETY: both positions are less than `count`, checked against the length of `wide` above.
            unsafe {
                let a = r.add(2 * (i + reach - d) * S::PX);
                let b = r.add(2 * (i + reach + d) * S::PX);
                let (c, e) = (a.add(S::PX), b.add(S::PX));
                low = s.add16(low, s.mul_high16(s.add16(s.load(a), s.load(b)), w));
                high = s.add16(high, s.mul_high16(s.add16(s.load(c), s.load(e)), w));
            }
        }
        // SAFETY: `i < n`, checked against the length of `dst` above.
        unsafe {
            s.store(
                p.add(i * stride),
                s.narrow(s.shr16::<7>(low), s.shr16::<7>(high)),
            )
        };
    }
}

/// Builds a [`super::Kernels`] table out of the functions of this module.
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
            weigh_lines: $crate::kernels::vector::wrap!($attr $token, weigh_lines(line: &[u32], wide: &mut [u32], dst: &mut [u32], stride: usize, n: usize, weights: &super::Weights)),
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
