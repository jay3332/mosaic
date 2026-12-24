//! WebAssembly SIMD, chosen when the module is built with `-C target-feature=+simd128`.

use std::arch::wasm32::*;

use super::vector::{Simd, table};

/// Defines operations as single expressions of intrinsics.
macro_rules! ops {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $e:expr;)*) => {$(
        #[inline(always)]
        fn $name(self, $($arg: $ty),*) -> $ret {
            $e
        }
    )*};
}

/// The module only exists in builds that have the instructions.
#[derive(Clone, Copy)]
pub(super) struct Simd128;

impl Simd128 {
    /// # Safety
    /// None: a module with these instructions doesn't load where they are missing.
    #[inline(always)]
    unsafe fn assume() -> Self {
        Self
    }
}

impl Simd for Simd128 {
    const PX: usize = 4;
    type I = v128;
    type F = v128;

    #[inline(always)]
    unsafe fn load(self, p: *const u32) -> v128 {
        // SAFETY: `p` is valid for 16 bytes; alignment is only a hint in WebAssembly.
        unsafe { v128_load(p.cast()) }
    }
    #[inline(always)]
    unsafe fn store(self, p: *mut u32, v: v128) {
        // SAFETY: `p` is valid for 16 bytes; alignment is only a hint in WebAssembly.
        unsafe { v128_store(p.cast(), v) }
    }
    #[inline(always)]
    unsafe fn load_mask(self, p: *const u8) -> v128 {
        // SAFETY: `p` is valid for 4 bytes.
        let v = u32x4_splat(unsafe { p.cast::<u32>().read_unaligned() });
        u8x16_shuffle::<0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3>(v, v)
    }
    #[inline(always)]
    unsafe fn load_channels(self, p: *const u32) -> v128 {
        // SAFETY: `p` is valid for one pixel.
        let v = u32x4_splat(unsafe { p.read_unaligned() });
        u32x4_extend_low_u16x8(u16x8_extend_low_u8x16(v))
    }
    #[inline(always)]
    unsafe fn store_channels(self, p: *mut u32, v: v128) {
        let v = u16x8_narrow_i32x4(v, v);
        let v = u8x16_narrow_i16x8(v, v);
        // SAFETY: `p` is valid for one pixel.
        unsafe { p.write_unaligned(u32x4_extract_lane::<0>(v)) }
    }
    #[inline(always)]
    unsafe fn load_f(self, p: *const f32) -> v128 {
        // SAFETY: `p` is valid for 16 bytes; alignment is only a hint in WebAssembly.
        unsafe { v128_load(p.cast()) }
    }
    #[inline(always)]
    unsafe fn store_f(self, p: *mut f32, v: v128) {
        // SAFETY: `p` is valid for 16 bytes; alignment is only a hint in WebAssembly.
        unsafe { v128_store(p.cast(), v) }
    }
    #[inline(always)]
    unsafe fn store_bytes(self, p: *mut u8, v: v128) {
        // SAFETY: `p` is valid for 4 bytes, and a pixel is written without alignment.
        unsafe { self.store_channels(p.cast(), v) }
    }

    ops! {
        splat(v: u32) -> v128 = u32x4_splat(v);
        low(v: v128) -> v128 = u16x8_extend_low_u8x16(v);
        high(v: v128) -> v128 = u16x8_extend_high_u8x16(v);
        narrow(low: v128, high: v128) -> v128 = u8x16_narrow_i16x8(low, high);
        alpha16(v: v128) -> v128 = u16x8_shuffle::<3, 3, 3, 3, 7, 7, 7, 7>(v, v);
        mul16(a: v128, b: v128) -> v128 = u16x8_mul(a, b);
        mul_high16(a: v128, b: v128) -> v128 = u16x8_shuffle::<1, 3, 5, 7, 9, 11, 13, 15>(
            u32x4_extmul_low_u16x8(a, b),
            u32x4_extmul_high_u16x8(a, b),
        );
        add16(a: v128, b: v128) -> v128 = u16x8_add(a, b);
        sub16(a: v128, b: v128) -> v128 = u16x8_sub(a, b);
        drop16(a: v128, b: v128) -> v128 = u16x8_sub_sat(a, b);
        equal16(a: v128, b: v128) -> v128 = u16x8_eq(a, b);
        add8(a: v128, b: v128) -> v128 = u8x16_add_sat(a, b);
        add32(a: v128, b: v128) -> v128 = u32x4_add(a, b);
        sub32(a: v128, b: v128) -> v128 = u32x4_sub(a, b);
        and(a: v128, b: v128) -> v128 = v128_and(a, b);
        or(a: v128, b: v128) -> v128 = v128_or(a, b);
        xor(a: v128, b: v128) -> v128 = v128_xor(a, b);
        evens(a: v128, b: v128) -> v128 = u32x4_shuffle::<0, 2, 4, 6>(a, b);
        odds(a: v128, b: v128) -> v128 = u32x4_shuffle::<1, 3, 5, 7>(a, b);
        splat_f(v: f32) -> v128 = f32x4_splat(v);
        add_f(a: v128, b: v128) -> v128 = f32x4_add(a, b);
        sub_f(a: v128, b: v128) -> v128 = f32x4_sub(a, b);
        mul_f(a: v128, b: v128) -> v128 = f32x4_mul(a, b);
        div_f(a: v128, b: v128) -> v128 = f32x4_div(a, b);
        sqrt_f(v: v128) -> v128 = f32x4_sqrt(v);
        abs_f(v: v128) -> v128 = f32x4_abs(v);
        // The pseudo-minimum of (b, a) is `if a < b { a } else { b }`.
        min_f(a: v128, b: v128) -> v128 = f32x4_pmin(b, a);
        max_f(a: v128, b: v128) -> v128 = f32x4_pmax(b, a);
        less(a: v128, b: v128) -> v128 = f32x4_lt(a, b);
        select(c: v128, a: v128, b: v128) -> v128 = v128_bitselect(a, b, c);
        all(c: v128) -> bool = u32x4_all_true(c);
        to_int(v: v128) -> v128 = i32x4_trunc_sat_f32x4(v);
        to_float(v: v128) -> v128 = f32x4_convert_i32x4(v);
    }

    #[inline(always)]
    fn shr16<const N: i32>(self, v: v128) -> v128 {
        u16x8_shr(v, N as u32)
    }
    #[inline(always)]
    fn shl32<const N: i32>(self, v: v128) -> v128 {
        u32x4_shl(v, N as u32)
    }
    #[inline(always)]
    fn shr32<const N: i32>(self, v: v128) -> v128 {
        u32x4_shr(v, N as u32)
    }
}

table!(SIMD128, "simd128", Simd128::assume(), 1, []);
