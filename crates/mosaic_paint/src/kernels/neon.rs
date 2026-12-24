//! NEON, which every 64-bit ARM processor has.

use std::arch::aarch64::*;

use super::vector::{Simd, table};

/// Defines operations as single expressions of intrinsics.
macro_rules! ops {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $e:expr;)*) => {$(
        #[inline(always)]
        fn $name(self, $($arg: $ty),*) -> $ret {
            // SAFETY: NEON is part of 64-bit ARM.
            unsafe { $e }
        }
    )*};
}

/// Proof that the processor has NEON.
#[derive(Clone, Copy)]
pub(super) struct Neon(());

impl Neon {
    /// # Safety
    /// The processor must have NEON, which is always so on 64-bit ARM.
    #[inline(always)]
    unsafe fn assume() -> Self {
        Self(())
    }
}

/// The product of 16-bit lanes in two halves of 32-bit lanes.
///
/// # Safety
/// The processor must have NEON.
#[inline(always)]
unsafe fn wide_product(a: uint32x4_t, b: uint32x4_t) -> (uint16x8_t, uint16x8_t) {
    // SAFETY: as required of the caller.
    unsafe {
        let (a, b) = (vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b));
        (
            vreinterpretq_u16_u32(vmull_u16(vget_low_u16(a), vget_low_u16(b))),
            vreinterpretq_u16_u32(vmull_high_u16(a, b)),
        )
    }
}

impl Simd for Neon {
    const PX: usize = 4;
    type I = uint32x4_t;
    type F = float32x4_t;

    #[inline(always)]
    unsafe fn load(self, p: *const u32) -> uint32x4_t {
        // SAFETY: `p` is valid for 16 bytes; reading bytes needs no alignment.
        unsafe { vreinterpretq_u32_u8(vld1q_u8(p.cast())) }
    }
    #[inline(always)]
    unsafe fn store(self, p: *mut u32, v: uint32x4_t) {
        // SAFETY: `p` is valid for 16 bytes; writing bytes needs no alignment.
        unsafe { vst1q_u8(p.cast(), vreinterpretq_u8_u32(v)) }
    }
    #[inline(always)]
    unsafe fn load_mask(self, p: *const u8) -> uint32x4_t {
        // SAFETY: `p` is valid for 4 bytes.
        unsafe {
            let v = vreinterpretq_u8_u32(vdupq_n_u32(p.cast::<u32>().read_unaligned()));
            let v = vzip1q_u8(v, v);
            vreinterpretq_u32_u8(vzip1q_u8(v, v))
        }
    }
    #[inline(always)]
    unsafe fn load_channels(self, p: *const u32) -> uint32x4_t {
        // SAFETY: `p` is valid for one pixel.
        unsafe {
            let v = vreinterpret_u8_u32(vdup_n_u32(p.read_unaligned()));
            vmovl_u16(vget_low_u16(vmovl_u8(v)))
        }
    }
    #[inline(always)]
    unsafe fn store_channels(self, p: *mut u32, v: uint32x4_t) {
        // SAFETY: `p` is valid for one pixel.
        unsafe {
            let v = vmovn_u32(v);
            let v = vmovn_u16(vcombine_u16(v, v));
            p.write_unaligned(vget_lane_u32::<0>(vreinterpret_u32_u8(v)));
        }
    }
    #[inline(always)]
    unsafe fn load_f(self, p: *const f32) -> float32x4_t {
        // SAFETY: `p` is valid for 16 bytes.
        unsafe { vld1q_f32(p) }
    }
    #[inline(always)]
    unsafe fn store_f(self, p: *mut f32, v: float32x4_t) {
        // SAFETY: `p` is valid for 16 bytes.
        unsafe { vst1q_f32(p, v) }
    }
    #[inline(always)]
    unsafe fn store_bytes(self, p: *mut u8, v: uint32x4_t) {
        // SAFETY: `p` is valid for 4 bytes, and a pixel is written without alignment.
        unsafe { self.store_channels(p.cast(), v) }
    }

    ops! {
        splat(v: u32) -> uint32x4_t = vdupq_n_u32(v);
        low(v: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u16(vmovl_u8(vget_low_u8(vreinterpretq_u8_u32(v))));
        high(v: uint32x4_t) -> uint32x4_t = vreinterpretq_u32_u16(vmovl_high_u8(vreinterpretq_u8_u32(v)));
        narrow(low: uint32x4_t, high: uint32x4_t) -> uint32x4_t = vreinterpretq_u32_u8(vqmovn_high_u16(
            vqmovn_u16(vreinterpretq_u16_u32(low)),
            vreinterpretq_u16_u32(high),
        ));
        alpha16(v: uint32x4_t) -> uint32x4_t = {
            let v = vreinterpretq_u16_u32(v);
            let v = vtrn2q_u16(v, v);
            vtrn2q_u32(vreinterpretq_u32_u16(v), vreinterpretq_u32_u16(v))
        };
        mul16(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u16(vmulq_u16(vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b)));
        mul_high16(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = {
            let (low, high) = wide_product(a, b);
            vreinterpretq_u32_u16(vuzp2q_u16(low, high))
        };
        add16(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u16(vaddq_u16(vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b)));
        sub16(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u16(vsubq_u16(vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b)));
        drop16(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u16(vqsubq_u16(vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b)));
        equal16(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u16(vceqq_u16(vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b)));
        add8(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t =
            vreinterpretq_u32_u8(vqaddq_u8(vreinterpretq_u8_u32(a), vreinterpretq_u8_u32(b)));
        add32(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = vaddq_u32(a, b);
        sub32(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = vsubq_u32(a, b);
        and(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = vandq_u32(a, b);
        or(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = vorrq_u32(a, b);
        xor(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = veorq_u32(a, b);
        evens(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = vuzp1q_u32(a, b);
        odds(a: uint32x4_t, b: uint32x4_t) -> uint32x4_t = vuzp2q_u32(a, b);
        splat_f(v: f32) -> float32x4_t = vdupq_n_f32(v);
        add_f(a: float32x4_t, b: float32x4_t) -> float32x4_t = vaddq_f32(a, b);
        sub_f(a: float32x4_t, b: float32x4_t) -> float32x4_t = vsubq_f32(a, b);
        mul_f(a: float32x4_t, b: float32x4_t) -> float32x4_t = vmulq_f32(a, b);
        div_f(a: float32x4_t, b: float32x4_t) -> float32x4_t = vdivq_f32(a, b);
        sqrt_f(v: float32x4_t) -> float32x4_t = vsqrtq_f32(v);
        abs_f(v: float32x4_t) -> float32x4_t = vabsq_f32(v);
        min_f(a: float32x4_t, b: float32x4_t) -> float32x4_t = vbslq_f32(vcltq_f32(a, b), a, b);
        max_f(a: float32x4_t, b: float32x4_t) -> float32x4_t = vbslq_f32(vcgtq_f32(a, b), a, b);
        less(a: float32x4_t, b: float32x4_t) -> float32x4_t = vreinterpretq_f32_u32(vcltq_f32(a, b));
        select(c: float32x4_t, a: float32x4_t, b: float32x4_t) -> float32x4_t =
            vbslq_f32(vreinterpretq_u32_f32(c), a, b);
        all(c: float32x4_t) -> bool = vminvq_u32(vreinterpretq_u32_f32(c)) == u32::MAX;
        to_int(v: float32x4_t) -> uint32x4_t = vreinterpretq_u32_s32(vcvtq_s32_f32(v));
        to_float(v: uint32x4_t) -> float32x4_t = vcvtq_f32_s32(vreinterpretq_s32_u32(v));
    }

    #[inline(always)]
    fn shr16<const N: i32>(self, v: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is part of 64-bit ARM.
        unsafe { vreinterpretq_u32_u16(vshrq_n_u16::<N>(vreinterpretq_u16_u32(v))) }
    }
    #[inline(always)]
    fn shl32<const N: i32>(self, v: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is part of 64-bit ARM.
        unsafe { vshlq_n_u32::<N>(v) }
    }
    #[inline(always)]
    fn shr32<const N: i32>(self, v: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is part of 64-bit ARM.
        unsafe { vshrq_n_u32::<N>(v) }
    }
}

table!(NEON, "neon", Neon::assume(), 1, []);
