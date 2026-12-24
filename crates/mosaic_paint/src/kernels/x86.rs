//! SSE2, which every x86-64 processor has, and AVX2.

use std::arch::x86_64::*;

use super::vector::{Simd, table};

/// Defines operations as single expressions of intrinsics.
macro_rules! ops {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $e:expr;)*) => {$(
        #[inline(always)]
        fn $name(self, $($arg: $ty),*) -> $ret {
            // SAFETY: a value of this type proves that the processor has the instructions.
            unsafe { $e }
        }
    )*};
}

/// Proof that the processor has SSE2.
#[derive(Clone, Copy)]
pub(super) struct Sse2(());

impl Sse2 {
    /// # Safety
    /// The processor must have SSE2, which is always so on x86-64.
    #[inline(always)]
    unsafe fn assume() -> Self {
        Self(())
    }
}

impl Simd for Sse2 {
    const PX: usize = 4;
    type I = __m128i;
    type F = __m128;

    #[inline(always)]
    unsafe fn load(self, p: *const u32) -> __m128i {
        // SAFETY: `p` is valid for 16 bytes; SSE2 is part of x86-64.
        unsafe { _mm_loadu_si128(p.cast()) }
    }
    #[inline(always)]
    unsafe fn store(self, p: *mut u32, v: __m128i) {
        // SAFETY: `p` is valid for 16 bytes; SSE2 is part of x86-64.
        unsafe { _mm_storeu_si128(p.cast(), v) }
    }
    #[inline(always)]
    unsafe fn load_mask(self, p: *const u8) -> __m128i {
        // SAFETY: `p` is valid for 4 bytes; SSE2 is part of x86-64.
        unsafe {
            let v = _mm_cvtsi32_si128(p.cast::<i32>().read_unaligned());
            let v = _mm_unpacklo_epi8(v, v);
            _mm_unpacklo_epi16(v, v)
        }
    }
    #[inline(always)]
    unsafe fn load_channels(self, p: *const u32) -> __m128i {
        // SAFETY: `p` is valid for one pixel; SSE2 is part of x86-64.
        unsafe {
            let v = _mm_cvtsi32_si128(p.cast::<i32>().read_unaligned());
            let zero = _mm_setzero_si128();
            _mm_unpacklo_epi16(_mm_unpacklo_epi8(v, zero), zero)
        }
    }
    #[inline(always)]
    unsafe fn store_channels(self, p: *mut u32, v: __m128i) {
        // SAFETY: `p` is valid for one pixel; SSE2 is part of x86-64.
        unsafe {
            let v = _mm_packs_epi32(v, v);
            p.write_unaligned(_mm_cvtsi128_si32(_mm_packus_epi16(v, v)) as u32);
        }
    }
    #[inline(always)]
    unsafe fn load_f(self, p: *const f32) -> __m128 {
        // SAFETY: `p` is valid for 16 bytes; SSE2 is part of x86-64.
        unsafe { _mm_loadu_ps(p) }
    }
    #[inline(always)]
    unsafe fn store_f(self, p: *mut f32, v: __m128) {
        // SAFETY: `p` is valid for 16 bytes; SSE2 is part of x86-64.
        unsafe { _mm_storeu_ps(p, v) }
    }
    #[inline(always)]
    unsafe fn store_bytes(self, p: *mut u8, v: __m128i) {
        // SAFETY: `p` is valid for 4 bytes; SSE2 is part of x86-64.
        unsafe {
            let v = _mm_packs_epi32(v, v);
            p.cast::<i32>()
                .write_unaligned(_mm_cvtsi128_si32(_mm_packus_epi16(v, v)));
        }
    }

    ops! {
        splat(v: u32) -> __m128i = _mm_set1_epi32(v as i32);
        low(v: __m128i) -> __m128i = _mm_unpacklo_epi8(v, _mm_setzero_si128());
        high(v: __m128i) -> __m128i = _mm_unpackhi_epi8(v, _mm_setzero_si128());
        narrow(low: __m128i, high: __m128i) -> __m128i = _mm_packus_epi16(low, high);
        alpha16(v: __m128i) -> __m128i = _mm_shufflehi_epi16::<0xff>(_mm_shufflelo_epi16::<0xff>(v));
        mul16(a: __m128i, b: __m128i) -> __m128i = _mm_mullo_epi16(a, b);
        mul_high16(a: __m128i, b: __m128i) -> __m128i = _mm_mulhi_epu16(a, b);
        add16(a: __m128i, b: __m128i) -> __m128i = _mm_add_epi16(a, b);
        sub16(a: __m128i, b: __m128i) -> __m128i = _mm_sub_epi16(a, b);
        drop16(a: __m128i, b: __m128i) -> __m128i = _mm_subs_epu16(a, b);
        equal16(a: __m128i, b: __m128i) -> __m128i = _mm_cmpeq_epi16(a, b);
        add8(a: __m128i, b: __m128i) -> __m128i = _mm_adds_epu8(a, b);
        add32(a: __m128i, b: __m128i) -> __m128i = _mm_add_epi32(a, b);
        sub32(a: __m128i, b: __m128i) -> __m128i = _mm_sub_epi32(a, b);
        and(a: __m128i, b: __m128i) -> __m128i = _mm_and_si128(a, b);
        or(a: __m128i, b: __m128i) -> __m128i = _mm_or_si128(a, b);
        xor(a: __m128i, b: __m128i) -> __m128i = _mm_xor_si128(a, b);
        evens(a: __m128i, b: __m128i) -> __m128i =
            _mm_castps_si128(_mm_shuffle_ps::<0x88>(_mm_castsi128_ps(a), _mm_castsi128_ps(b)));
        odds(a: __m128i, b: __m128i) -> __m128i =
            _mm_castps_si128(_mm_shuffle_ps::<0xdd>(_mm_castsi128_ps(a), _mm_castsi128_ps(b)));
        splat_f(v: f32) -> __m128 = _mm_set1_ps(v);
        add_f(a: __m128, b: __m128) -> __m128 = _mm_add_ps(a, b);
        sub_f(a: __m128, b: __m128) -> __m128 = _mm_sub_ps(a, b);
        mul_f(a: __m128, b: __m128) -> __m128 = _mm_mul_ps(a, b);
        div_f(a: __m128, b: __m128) -> __m128 = _mm_div_ps(a, b);
        sqrt_f(v: __m128) -> __m128 = _mm_sqrt_ps(v);
        abs_f(v: __m128) -> __m128 = _mm_andnot_ps(_mm_set1_ps(-0.0), v);
        min_f(a: __m128, b: __m128) -> __m128 = _mm_min_ps(a, b);
        max_f(a: __m128, b: __m128) -> __m128 = _mm_max_ps(a, b);
        less(a: __m128, b: __m128) -> __m128 = _mm_cmplt_ps(a, b);
        select(c: __m128, a: __m128, b: __m128) -> __m128 = _mm_or_ps(_mm_and_ps(c, a), _mm_andnot_ps(c, b));
        all(c: __m128) -> bool = _mm_movemask_ps(c) == 0xf;
        to_int(v: __m128) -> __m128i = _mm_cvttps_epi32(v);
        to_float(v: __m128i) -> __m128 = _mm_cvtepi32_ps(v);
    }

    #[inline(always)]
    fn shr16<const N: i32>(self, v: __m128i) -> __m128i {
        // SAFETY: SSE2 is part of x86-64.
        unsafe { _mm_srli_epi16::<N>(v) }
    }
    #[inline(always)]
    fn shl32<const N: i32>(self, v: __m128i) -> __m128i {
        // SAFETY: SSE2 is part of x86-64.
        unsafe { _mm_slli_epi32::<N>(v) }
    }
    #[inline(always)]
    fn shr32<const N: i32>(self, v: __m128i) -> __m128i {
        // SAFETY: SSE2 is part of x86-64.
        unsafe { _mm_srli_epi32::<N>(v) }
    }
}

table!(SSE2, "sse2", Sse2::assume(), 1, []);

/// Proof that the processor has AVX2.
#[derive(Clone, Copy)]
pub(super) struct Avx2(());

impl Avx2 {
    /// # Safety
    /// The processor must have AVX2.
    #[inline(always)]
    unsafe fn assume() -> Self {
        Self(())
    }
}

// `low`, `high`, `narrow` and `alpha16` work within each 128-bit half, which is fine because `narrow` undoes exactly
// what `low` and `high` do.
/// All ones in the first `n` lanes, at most 8.
///
/// # Safety
/// The processor must have AVX2.
#[inline(always)]
unsafe fn first_lanes(n: usize) -> __m256i {
    const LANES: [i32; 16] = [-1, -1, -1, -1, -1, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0];
    // SAFETY: eight of the sixteen numbers, starting at one of the first nine.
    unsafe { _mm256_loadu_si256(LANES.as_ptr().add(8 - n.min(8)).cast()) }
}

impl Simd for Avx2 {
    const PX: usize = 8;
    type I = __m256i;
    type F = __m256;

    #[inline(always)]
    unsafe fn load(self, p: *const u32) -> __m256i {
        // SAFETY: `p` is valid for 32 bytes, and `self` proves AVX2.
        unsafe { _mm256_loadu_si256(p.cast()) }
    }
    #[inline(always)]
    unsafe fn store(self, p: *mut u32, v: __m256i) {
        // SAFETY: `p` is valid for 32 bytes, and `self` proves AVX2.
        unsafe { _mm256_storeu_si256(p.cast(), v) }
    }
    #[inline(always)]
    unsafe fn load_mask(self, p: *const u8) -> __m256i {
        // SAFETY: `p` is valid for 8 bytes, and `self` proves AVX2.
        unsafe {
            let v = _mm256_cvtepu8_epi32(_mm_loadl_epi64(p.cast()));
            _mm256_mullo_epi16(
                _mm256_or_si256(v, _mm256_slli_epi32::<16>(v)),
                _mm256_set1_epi16(0x0101),
            )
        }
    }
    #[inline(always)]
    unsafe fn load_part(self, p: *const u32, n: usize) -> __m256i {
        // SAFETY: only the first `n` lanes are read; a value of this type proves that the processor has AVX2.
        unsafe { _mm256_maskload_epi32(p.cast(), first_lanes(n)) }
    }
    #[inline(always)]
    unsafe fn store_part(self, p: *mut u32, n: usize, v: __m256i) {
        // SAFETY: only the first `n` lanes are written; a value of this type proves that the processor has AVX2.
        unsafe { _mm256_maskstore_epi32(p.cast(), first_lanes(n), v) }
    }
    #[inline(always)]
    unsafe fn load_channels(self, p: *const u32) -> __m256i {
        // SAFETY: `p` is valid for two pixels, and `self` proves AVX2.
        unsafe { _mm256_cvtepu8_epi32(_mm_loadl_epi64(p.cast())) }
    }
    #[inline(always)]
    unsafe fn store_channels(self, p: *mut u32, v: __m256i) {
        // SAFETY: `p` is valid for two pixels, and `self` proves AVX2.
        unsafe {
            let v = _mm_packs_epi32(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
            _mm_storel_epi64(p.cast(), _mm_packus_epi16(v, v));
        }
    }
    #[inline(always)]
    unsafe fn load_f(self, p: *const f32) -> __m256 {
        // SAFETY: `p` is valid for 32 bytes, and `self` proves AVX2.
        unsafe { _mm256_loadu_ps(p) }
    }
    #[inline(always)]
    unsafe fn store_f(self, p: *mut f32, v: __m256) {
        // SAFETY: `p` is valid for 32 bytes, and `self` proves AVX2.
        unsafe { _mm256_storeu_ps(p, v) }
    }
    #[inline(always)]
    unsafe fn store_bytes(self, p: *mut u8, v: __m256i) {
        // SAFETY: `p` is valid for 8 bytes, and `self` proves AVX2.
        unsafe {
            let v = _mm_packs_epi32(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
            _mm_storel_epi64(p.cast(), _mm_packus_epi16(v, v));
        }
    }

    ops! {
        splat(v: u32) -> __m256i = _mm256_set1_epi32(v as i32);
        low(v: __m256i) -> __m256i = _mm256_unpacklo_epi8(v, _mm256_setzero_si256());
        high(v: __m256i) -> __m256i = _mm256_unpackhi_epi8(v, _mm256_setzero_si256());
        narrow(low: __m256i, high: __m256i) -> __m256i = _mm256_packus_epi16(low, high);
        alpha16(v: __m256i) -> __m256i = _mm256_shufflehi_epi16::<0xff>(_mm256_shufflelo_epi16::<0xff>(v));
        mul16(a: __m256i, b: __m256i) -> __m256i = _mm256_mullo_epi16(a, b);
        mul_high16(a: __m256i, b: __m256i) -> __m256i = _mm256_mulhi_epu16(a, b);
        add16(a: __m256i, b: __m256i) -> __m256i = _mm256_add_epi16(a, b);
        sub16(a: __m256i, b: __m256i) -> __m256i = _mm256_sub_epi16(a, b);
        drop16(a: __m256i, b: __m256i) -> __m256i = _mm256_subs_epu16(a, b);
        equal16(a: __m256i, b: __m256i) -> __m256i = _mm256_cmpeq_epi16(a, b);
        add8(a: __m256i, b: __m256i) -> __m256i = _mm256_adds_epu8(a, b);
        add32(a: __m256i, b: __m256i) -> __m256i = _mm256_add_epi32(a, b);
        sub32(a: __m256i, b: __m256i) -> __m256i = _mm256_sub_epi32(a, b);
        and(a: __m256i, b: __m256i) -> __m256i = _mm256_and_si256(a, b);
        or(a: __m256i, b: __m256i) -> __m256i = _mm256_or_si256(a, b);
        xor(a: __m256i, b: __m256i) -> __m256i = _mm256_xor_si256(a, b);
        evens(a: __m256i, b: __m256i) -> __m256i = _mm256_permute4x64_epi64::<0xd8>(_mm256_castps_si256(
            _mm256_shuffle_ps::<0x88>(_mm256_castsi256_ps(a), _mm256_castsi256_ps(b)),
        ));
        odds(a: __m256i, b: __m256i) -> __m256i = _mm256_permute4x64_epi64::<0xd8>(_mm256_castps_si256(
            _mm256_shuffle_ps::<0xdd>(_mm256_castsi256_ps(a), _mm256_castsi256_ps(b)),
        ));
        splat_f(v: f32) -> __m256 = _mm256_set1_ps(v);
        add_f(a: __m256, b: __m256) -> __m256 = _mm256_add_ps(a, b);
        sub_f(a: __m256, b: __m256) -> __m256 = _mm256_sub_ps(a, b);
        mul_f(a: __m256, b: __m256) -> __m256 = _mm256_mul_ps(a, b);
        div_f(a: __m256, b: __m256) -> __m256 = _mm256_div_ps(a, b);
        sqrt_f(v: __m256) -> __m256 = _mm256_sqrt_ps(v);
        abs_f(v: __m256) -> __m256 = _mm256_andnot_ps(_mm256_set1_ps(-0.0), v);
        min_f(a: __m256, b: __m256) -> __m256 = _mm256_min_ps(a, b);
        max_f(a: __m256, b: __m256) -> __m256 = _mm256_max_ps(a, b);
        less(a: __m256, b: __m256) -> __m256 = _mm256_cmp_ps::<_CMP_LT_OQ>(a, b);
        select(c: __m256, a: __m256, b: __m256) -> __m256 = _mm256_blendv_ps(b, a, c);
        all(c: __m256) -> bool = _mm256_movemask_ps(c) == 0xff;
        to_int(v: __m256) -> __m256i = _mm256_cvttps_epi32(v);
        to_float(v: __m256i) -> __m256 = _mm256_cvtepi32_ps(v);
    }

    #[inline(always)]
    fn shr16<const N: i32>(self, v: __m256i) -> __m256i {
        // SAFETY: `self` proves AVX2.
        unsafe { _mm256_srli_epi16::<N>(v) }
    }
    #[inline(always)]
    fn shl32<const N: i32>(self, v: __m256i) -> __m256i {
        // SAFETY: `self` proves AVX2.
        unsafe { _mm256_slli_epi32::<N>(v) }
    }
    #[inline(always)]
    fn shr32<const N: i32>(self, v: __m256i) -> __m256i {
        // SAFETY: `self` proves AVX2.
        unsafe { _mm256_srli_epi32::<N>(v) }
    }
}

table!(
    AVX2,
    "avx2",
    Avx2::assume(),
    2,
    [target_feature(enable = "avx2")]
);
