//! The kernels that calculate with floating-point numbers or positions: gradients, images and blurs.

use super::{Simd, splat4};
use crate::kernels::scalar::{self, ATAN, ATAN_TINY};
use crate::kernels::{BoxPlan, Ramp, Texture};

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
pub(in crate::kernels) fn linear<S: Simd>(s: S, out: &mut [f32], x0: i32, step: f32, start: f32) {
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
pub(in crate::kernels) fn radial<S: Simd>(s: S, out: &mut [f32], x0: i32, m: &[f32; 4]) {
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
pub(in crate::kernels) fn conic<S: Simd>(s: S, out: &mut [f32], x0: i32, m: &[f32; 4]) {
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
pub(in crate::kernels) fn turn<S: Simd>(s: S, out: &mut [f32], add: f32) {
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
pub(in crate::kernels) fn ramp<S: Simd>(s: S, dst: &mut [u32], t: &[f32], ramp: &Ramp) {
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
pub(in crate::kernels) fn bilinear<S: Simd>(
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
pub(in crate::kernels) fn blur_lines<S: Simd>(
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
pub(in crate::kernels) fn weigh_lines<S: Simd>(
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
pub(in crate::kernels) fn add_scaled<S: Simd>(s: S, dst: &mut [f32], src: &[f32], w: f32) {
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
pub(in crate::kernels) fn to_bytes<S: Simd>(s: S, dst: &mut [u8], src: &[f32]) {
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
