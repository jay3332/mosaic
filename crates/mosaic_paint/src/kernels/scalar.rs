//! The reference version of every kernel, in plain Rust.
//!
//! These functions define the results; the vector versions must produce the same bytes. They are also what runs on
//! processors without a vector version, and what the vector versions use for the last few pixels of a row.
//!
//! Pixels are premultiplied `0xAABBGGRR`, so that their bytes in memory are R, G, B, A.

use super::{Blend, BoxPlan, Ramp, Texture};

const LANES: u32 = 0x00ff_00ff;

/// `round(v / 255)`, exact for products of two bytes.
#[inline(always)]
pub const fn div255(v: u32) -> u32 {
    let v = v + 128;
    (v + (v >> 8)) >> 8
}

/// Multiplies every channel by `a / 255`, rounding to nearest.
#[inline(always)]
pub const fn scale_px(p: u32, a: u32) -> u32 {
    // Two channels per word; no channel can carry into the next because 255 * 255 + 128 + 254 < 65536.
    let rb = (p & LANES) * a + 0x0080_0080;
    let ga = ((p >> 8) & LANES) * a + 0x0080_0080;
    let rb = ((rb + ((rb >> 8) & LANES)) >> 8) & LANES;
    let ga = (ga + ((ga >> 8) & LANES)) & !LANES;
    rb | ga
}

/// Adds channel by channel, stopping at 255.
#[inline(always)]
pub const fn add_px(a: u32, b: u32) -> u32 {
    let rb = (a & LANES) + (b & LANES);
    let ga = ((a >> 8) & LANES) + ((b >> 8) & LANES);
    let rb_over = rb & 0x0100_0100;
    let ga_over = ga & 0x0100_0100;
    let rb = (rb | (rb_over - (rb_over >> 8))) & LANES;
    let ga = (ga | (ga_over - (ga_over >> 8))) & LANES;
    rb | (ga << 8)
}

/// `src` in front of `dst`.
#[inline(always)]
pub const fn over_px(dst: u32, src: u32) -> u32 {
    add_px(src, scale_px(dst, 255 - (src >> 24)))
}

pub(super) fn fill(dst: &mut [u32], color: u32) {
    dst.fill(color);
}

pub(super) fn over_solid(dst: &mut [u32], color: u32) {
    let rest = 255 - (color >> 24);
    for d in dst {
        *d = add_px(color, scale_px(*d, rest));
    }
}

pub(super) fn over_solid_mask(dst: &mut [u32], mask: &[u8], color: u32) {
    for (d, &m) in dst.iter_mut().zip(mask) {
        if m != 0 {
            *d = over_px(*d, scale_px(color, m.into()));
        }
    }
}

pub(super) fn glyph(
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
        over_solid_mask(d, m, color);
    }
}

pub(super) fn over(dst: &mut [u32], src: &[u32]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d = over_px(*d, s);
    }
}

pub(super) fn over_mask(dst: &mut [u32], src: &[u32], mask: &[u8]) {
    for ((d, &s), &m) in dst.iter_mut().zip(src).zip(mask) {
        *d = over_px(*d, scale_px(s, m.into()));
    }
}

pub(super) fn scale(dst: &mut [u32], a: u8) {
    for d in dst {
        *d = scale_px(*d, a.into());
    }
}

pub(super) fn scale_mask(dst: &mut [u32], mask: &[u8]) {
    for (d, &m) in dst.iter_mut().zip(mask) {
        *d = scale_px(*d, m.into());
    }
}

/// Blends one channel. `sa` and `da` are the alphas, and every value is premultiplied.
#[inline(always)]
fn blend_channel(mode: Blend, d: u32, s: u32, da: u32, sa: u32) -> u32 {
    let v = match mode {
        Blend::Normal => s + div255(d * (255 - sa)),
        Blend::Multiply => div255(s * (255 - da)) + div255(d * (255 - sa)) + div255(s * d),
        Blend::Screen => (s + d).saturating_sub(div255(s * d)),
        Blend::Overlay => {
            // Doubling the side that is at most half of its range first keeps the products within 16 bits.
            let both = if 2 * d <= da {
                div255(2 * d * s)
            } else {
                let rest = 2 * da.saturating_sub(d) * sa.saturating_sub(s);
                div255(sa * da).saturating_sub(div255(rest))
            };
            div255(s * (255 - da)) + div255(d * (255 - sa)) + both
        }
        Blend::Darken => (s + d).saturating_sub(div255((s * da).max(d * sa))),
        Blend::Lighten => (s + d).saturating_sub(div255((s * da).min(d * sa))),
        Blend::Plus => s + d,
        Blend::Difference => (s + d).saturating_sub(2 * div255((s * da).min(d * sa))),
    };
    v.min(255)
}

pub(super) fn blend(mode: Blend, dst: &mut [u32], src: &[u32]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        let (dp, sa, da) = (*d, s >> 24, *d >> 24);
        let alpha = match mode {
            Blend::Plus => (sa + da).min(255),
            _ => sa + div255(da * (255 - sa)),
        };
        let mut out = alpha << 24;
        for shift in [0, 8, 16] {
            let v = blend_channel(mode, (dp >> shift) & 255, (s >> shift) & 255, da, sa);
            // Rounding of the separate products may exceed alpha by one, which would not be a valid premultiplied color.
            out |= v.min(alpha) << shift;
        }
        *d = out;
    }
}

pub(super) fn mask_mul(dst: &mut [u8], mask: &[u8]) {
    for (d, &m) in dst.iter_mut().zip(mask) {
        *d = div255(u32::from(*d) * u32::from(m)) as u8;
    }
}

pub(super) fn mask_scale(dst: &mut [u8], a: u8) {
    for d in dst {
        *d = div255(u32::from(*d) * u32::from(a)) as u8;
    }
}

/// Exchanges red and blue.
#[inline(always)]
pub const fn swap_rb_px(p: u32) -> u32 {
    (p & 0xff00_ff00) | ((p >> 16) & 0xff) | ((p & 0xff) << 16)
}

pub(super) fn swap_rb(dst: &mut [u32], src: &[u32]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d = swap_rb_px(s);
    }
}

/// Average of four pixels, rounding to nearest.
#[inline(always)]
pub const fn average4(a: u32, b: u32, c: u32, d: u32) -> u32 {
    let rb = (a & LANES) + (b & LANES) + (c & LANES) + (d & LANES) + 0x0002_0002;
    let ga = ((a >> 8) & LANES)
        + ((b >> 8) & LANES)
        + ((c >> 8) & LANES)
        + ((d >> 8) & LANES)
        + 0x0002_0002;
    ((rb >> 2) & LANES) | (((ga >> 2) & LANES) << 8)
}

pub(super) fn halve(dst: &mut [u32], top: &[u32], bottom: &[u32]) {
    for ((d, t), b) in dst
        .iter_mut()
        .zip(top.as_chunks::<2>().0)
        .zip(bottom.as_chunks::<2>().0)
    {
        *d = average4(t[0], t[1], b[0], b[1]);
    }
}

/// Position along x of the center of pixel `x0 + i`.
#[inline(always)]
fn center(x0: i32, i: usize) -> f32 {
    (x0.wrapping_add(i as i32)) as f32 + 0.5
}

pub(super) fn linear(out: &mut [f32], x0: i32, step: f32, start: f32) {
    for (i, t) in out.iter_mut().enumerate() {
        *t = center(x0, i) * step + start;
    }
}

/// `m` maps the pixel center x to `(m[0] * x + m[1], m[2] * x + m[3])`; the result is the distance from the origin.
pub(super) fn radial(out: &mut [f32], x0: i32, m: &[f32; 4]) {
    for (i, t) in out.iter_mut().enumerate() {
        let x = center(x0, i);
        let (u, v) = (x * m[0] + m[1], x * m[2] + m[3]);
        *t = (u * u + v * v).sqrt();
    }
}

/// Coefficients of `atan(u) / 2pi` for `u` in `0..=1`, odd powers from the first. Off by less than 3e-7 turns.
pub(super) const ATAN: [f32; 6] = [
    0.159_151_32,
    -0.052_938_566,
    0.030_802_906,
    -0.018_529_845,
    0.008_379_08,
    -0.001_865_156,
];
/// Keeps the quotient below defined at the center itself.
pub(super) const ATAN_TINY: f32 = 1.0e-20;

/// Like [`radial`], but the result is the clockwise angle from the x axis in turns, in `0..1`.
pub(super) fn conic(out: &mut [f32], x0: i32, m: &[f32; 4]) {
    for (i, t) in out.iter_mut().enumerate() {
        let x = center(x0, i);
        let (u, v) = (x * m[0] + m[1], x * m[2] + m[3]);
        let (ax, ay) = (u.abs(), v.abs());
        let (low, high) = if ax < ay { (ax, ay) } else { (ay, ax) };
        let q = low / (if high < ATAN_TINY { ATAN_TINY } else { high });
        let s = q * q;
        let mut p = ATAN[5];
        for k in [4, 3, 2, 1, 0] {
            p = p * s + ATAN[k];
        }
        p *= q;
        if ax < ay {
            p = 0.25 - p;
        }
        if u < 0.0 {
            p = 0.5 - p;
        }
        if v < 0.0 {
            p = 1.0 - p;
        }
        *t = p;
    }
}

/// Adds `add` to every value and wraps the result into `0..1`. Values are within `-1..2`.
pub(super) fn turn(out: &mut [f32], add: f32) {
    for t in out {
        let v = *t + add;
        let v = if v < 0.0 { v + 1.0 } else { v };
        *t = if v >= 1.0 { v - 1.0 } else { v };
    }
}

/// The color of a ramp at one position.
#[inline(always)]
pub(super) fn ramp_at(ramp: &Ramp, t: f32) -> u32 {
    let segments = &ramp.segments;
    let mut k = segments.len() - 1;
    while k > 0 && t < segments[k].start {
        k -= 1;
    }
    let seg = &segments[k];
    let t = t - seg.origin;
    let channel = |c: usize| {
        let v = t * seg.slope[c] + seg.base[c];
        let v = if v > 0.0 { v } else { 0.0 };
        if v < 255.0 { v } else { 255.0 }
    };
    let alpha = channel(3);
    let mut out = ((alpha + 0.5) as u32) << 24;
    for c in 0..3 {
        let v = channel(c);
        let v = if v < alpha { v } else { alpha };
        out |= ((v + 0.5) as u32) << (8 * c);
    }
    out
}

pub(super) fn ramp(dst: &mut [u32], t: &[f32], ramp: &Ramp) {
    for (d, &t) in dst.iter_mut().zip(t) {
        *d = ramp_at(ramp, t);
    }
}

/// Mixes four neighbors; `fx` and `fy` are the fractions of the right and lower ones in 1/256.
#[inline(always)]
fn bilinear_px([tl, tr, bl, br]: [u32; 4], fx: u32, fy: u32) -> u32 {
    let mut out = 0;
    for shift in [0, 8, 16, 24] {
        let at = |p: u32| (p >> shift) & 255;
        let left = at(tl) * (256 - fy) + at(bl) * fy;
        let right = at(tr) * (256 - fy) + at(br) * fy;
        let v = left - ((left * fx) >> 8) + ((right * fx) >> 8);
        out |= ((v + 128) >> 8).min(255) << shift;
    }
    out
}

/// The four neighbors and fractions for a sample position in 32.32 fixed point. Positions outside use the nearest edge.
#[inline(always)]
pub(super) fn neighbors(tex: &Texture, u: i64, v: i64) -> ([usize; 4], u32, u32) {
    let clamp = |p: i64, n: usize| p.clamp(0, n as i64 - 1) as usize;
    let (x, y) = (u >> 32, v >> 32);
    let (x0, x1) = (clamp(x, tex.width), clamp(x + 1, tex.width));
    let y0 = clamp(y, tex.height) * tex.width;
    let y1 = clamp(y + 1, tex.height) * tex.width;
    let index = [y0 + x0, y0 + x1, y1 + x0, y1 + x1];
    (index, ((u >> 24) & 255) as u32, ((v >> 24) & 255) as u32)
}

pub(super) fn bilinear(dst: &mut [u32], tex: &Texture, at: [i64; 2], step: [i64; 2]) {
    let [mut u, mut v] = at;
    for d in dst {
        let (index, fx, fy) = neighbors(tex, u, v);
        *d = bilinear_px(index.map(|i| tex.pixels[i]), fx, fy);
        u = u.wrapping_add(step[0]);
        v = v.wrapping_add(step[1]);
    }
}

/// Three box averages along one line, written with a stride. `line` has `plan.reach()` extra pixels at each end.
pub(super) fn blur_line(line: &[u32], dst: &mut [u32], stride: usize, n: usize, plan: &BoxPlan) {
    let [d0, d1, d2] = plan.sizes;
    let mut first = [[0_u32; 4]; BoxPlan::MAX];
    let mut second = [[0_u32; 4]; BoxPlan::MAX];
    let (mut a, mut b, mut c) = ([0_u32; 4], [0_u32; 4], [0_u32; 4]);
    let (mut i1, mut i2) = (0, 0);
    let delay = plan.delay();
    for i in 0..n + 2 * plan.reach() {
        let enter = line[i];
        let leave = if i >= d0 { line[i - d0] } else { 0 };
        let mut px = 0;
        for k in 0..4 {
            a[k] += (enter >> (8 * k)) & 255;
            a[k] -= (leave >> (8 * k)) & 255;
            b[k] = b[k] + a[k] - first[i1][k];
            c[k] = c[k] + b[k] - second[i2][k];
            px |= ((c[k] as i32 as f32 * plan.scale + 0.5) as u32) << (8 * k);
        }
        first[i1] = a;
        second[i2] = b;
        i1 = if i1 + 1 == d1 { 0 } else { i1 + 1 };
        i2 = if i2 + 1 == d2 { 0 } else { i2 + 1 };
        if i >= delay && i - delay < n {
            dst[(i - delay) * stride] = px;
        }
    }
}

/// Weighted average along one line, written with a stride. `line` has `weights.len() / 2` extra pixels at each end.
pub(super) fn weigh_line(line: &[u32], dst: &mut [u32], stride: usize, n: usize, weights: &[f32]) {
    for i in 0..n {
        let mut sum = [0.0_f32; 4];
        for (&p, &w) in line[i..].iter().zip(weights) {
            for (k, s) in sum.iter_mut().enumerate() {
                *s += ((p >> (8 * k)) & 255) as f32 * w;
            }
        }
        let mut px = 0;
        for (k, s) in sum.iter().enumerate() {
            px |= ((s + 0.5) as u32).min(255) << (8 * k);
        }
        dst[i * stride] = px;
    }
}

pub(super) fn add_scaled(dst: &mut [f32], src: &[f32], w: f32) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d += s * w;
    }
}

/// Converts `0.0..=1.0` to `0..=255`, rounding to nearest. Values outside are limited.
pub(super) fn to_bytes(dst: &mut [u8], src: &[f32]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        let v = s * 255.0;
        let v = if v > 0.0 { v } else { 0.0 };
        let v = if v < 255.0 { v } else { 255.0 };
        *d = (v + 0.5) as u8;
    }
}
