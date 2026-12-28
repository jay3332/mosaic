// Numbers: checked integers, conversions, and rounding. Operators on `float` are C's, except `%`, which is `fmod`.
#ifndef MOSAIC_NUM_H
#define MOSAIC_NUM_H

#include "base.h"

#if defined(MOS_BUILTINS)
#define MOS_NAN __builtin_nan("")
#define MOS_INFINITY __builtin_inf()
#define mos_fmod __builtin_fmod
#define mos_floor __builtin_floor
#define mos_sqrt __builtin_sqrt
#define mos_fma __builtin_fma
#define mos_fmaf __builtin_fmaf
#else
#include <math.h>
#define MOS_NAN ((double)NAN)
#define MOS_INFINITY ((double)INFINITY)
#define mos_fmod fmod
#define mos_floor floor
#define mos_sqrt sqrt
#define mos_fma fma
#define mos_fmaf fmaf
#endif

// `to_bits()` and `from_bits` of floats. NaN has one pattern, whatever computed it.
MOS_INLINE uint64_t mos_f64_bits(double x) {
  union { double x; uint64_t bits; } both;
  both.x = x;
  return x == x ? both.bits : UINT64_C(0x7ff8000000000000);
}
MOS_INLINE double mos_f64_of_bits(uint64_t bits) {
  union { double x; uint64_t bits; } both;
  both.bits = bits;
  return both.x;
}
MOS_INLINE uint32_t mos_f32_bits(float x) {
  union { float x; uint32_t bits; } both;
  both.x = x;
  return x == x ? both.bits : UINT32_C(0x7fc00000);
}
MOS_INLINE float mos_f32_of_bits(uint32_t bits) {
  union { float x; uint32_t bits; } both;
  both.bits = bits;
  return both.x;
}

// `a + b`, `a - b`, `a * b` for one type: the result, or the program stops at `at`.
#if defined(MOS_BUILTINS)
#define MOS_CHECKED(S, T, Wide) \
  MOS_INLINE T mos_add_##S(T a, T b, mos_at at) { \
    T r; \
    if (MOS_UNLIKELY(__builtin_add_overflow(a, b, &r))) mos_stop_overflow(at); \
    return r; \
  } \
  MOS_INLINE T mos_sub_##S(T a, T b, mos_at at) { \
    T r; \
    if (MOS_UNLIKELY(__builtin_sub_overflow(a, b, &r))) mos_stop_overflow(at); \
    return r; \
  } \
  MOS_INLINE T mos_mul_##S(T a, T b, mos_at at) { \
    T r; \
    if (MOS_UNLIKELY(__builtin_mul_overflow(a, b, &r))) mos_stop_overflow(at); \
    return r; \
  }
MOS_CHECKED(i64, int64_t, )
MOS_CHECKED(u64, uint64_t, )
#else
#define MOS_CHECKED(S, T, Wide) \
  MOS_INLINE T mos_add_##S(T a, T b, mos_at at) { \
    Wide r = (Wide)a + (Wide)b; \
    if ((Wide)(T)r != r) mos_stop_overflow(at); \
    return (T)r; \
  } \
  MOS_INLINE T mos_sub_##S(T a, T b, mos_at at) { \
    Wide r = (Wide)a - (Wide)b; \
    if ((Wide)(T)r != r) mos_stop_overflow(at); \
    return (T)r; \
  } \
  MOS_INLINE T mos_mul_##S(T a, T b, mos_at at) { \
    Wide r = (Wide)a * (Wide)b; \
    if ((Wide)(T)r != r) mos_stop_overflow(at); \
    return (T)r; \
  }
MOS_INLINE int64_t mos_add_i64(int64_t a, int64_t b, mos_at at) {
  uint64_t r = (uint64_t)a + (uint64_t)b;
  if ((int64_t)(((uint64_t)a ^ r) & ((uint64_t)b ^ r)) < 0) mos_stop_overflow(at);
  return (int64_t)r;
}
MOS_INLINE int64_t mos_sub_i64(int64_t a, int64_t b, mos_at at) {
  uint64_t r = (uint64_t)a - (uint64_t)b;
  if ((int64_t)(((uint64_t)a ^ (uint64_t)b) & ((uint64_t)a ^ r)) < 0) mos_stop_overflow(at);
  return (int64_t)r;
}
MOS_INLINE uint64_t mos_add_u64(uint64_t a, uint64_t b, mos_at at) {
  if (a + b < a) mos_stop_overflow(at);
  return a + b;
}
MOS_INLINE uint64_t mos_sub_u64(uint64_t a, uint64_t b, mos_at at) {
  if (b > a) mos_stop_overflow(at);
  return a - b;
}
MOS_INLINE uint64_t mos_mul_u64(uint64_t a, uint64_t b, mos_at at) {
  if (b != 0 && a > UINT64_MAX / b) mos_stop_overflow(at);
  return a * b;
}
MOS_INLINE int64_t mos_mul_i64(int64_t a, int64_t b, mos_at at) {
  uint64_t x = a < 0 ? 0 - (uint64_t)a : (uint64_t)a, y = b < 0 ? 0 - (uint64_t)b : (uint64_t)b;
  uint64_t r = mos_mul_u64(x, y, at);
  bool negative = (a < 0) != (b < 0);
  if (r > (uint64_t)INT64_MAX + negative) mos_stop_overflow(at);
  return (int64_t)(negative ? 0 - r : r);
}
#endif
MOS_CHECKED(i8, int8_t, int32_t)
MOS_CHECKED(i16, int16_t, int32_t)
MOS_CHECKED(i32, int32_t, int64_t)
MOS_CHECKED(u8, uint8_t, int32_t)
MOS_CHECKED(u16, uint16_t, int64_t)
MOS_CHECKED(u32, uint32_t, uint64_t)

// All values that a number has in a loop, from `least` to `most`. `fits` is false when a part of it left the range of `int`, or could.
// When a loop never runs, `least` can be above `most`, and any answer about it is right.
typedef struct {
  int64_t least, most;
  bool fits;
} mos_span;

MOS_INLINE mos_span mos_span_made(int64_t least, int64_t most, bool fits) {
  mos_span r = {least, most, fits && least >= INT32_MIN && most <= INT32_MAX};
  // What is wrong stays small, so that nothing after it overflows.
  if (!r.fits) r.least = r.most = 0;
  return r;
}
MOS_INLINE mos_span mos_span_of(int32_t a) { return mos_span_made(a, a, true); }
MOS_INLINE mos_span mos_span_add(mos_span a, mos_span b) {
  return mos_span_made(a.least + b.least, a.most + b.most, a.fits && b.fits);
}
MOS_INLINE mos_span mos_span_sub(mos_span a, mos_span b) {
  return mos_span_made(a.least - b.most, a.most - b.least, a.fits && b.fits);
}
MOS_INLINE mos_span mos_span_mul(mos_span a, mos_span b) {
  int64_t p = a.least * b.least, q = a.least * b.most, r = a.most * b.least, s = a.most * b.most;
  int64_t least = p < q ? p : q, most = p < q ? q : p;
  if (r < least) least = r;
  if (r > most) most = r;
  if (s < least) least = s;
  if (s > most) most = s;
  return mos_span_made(least, most, a.fits && b.fits);
}
// The counter of `for (i = a; i <= b; i++)`, or of `i < b`.
MOS_INLINE mos_span mos_span_range(mos_span a, mos_span b, bool exclusive) {
  return mos_span_made(a.least, b.most - exclusive, a.fits && b.fits);
}
// Whether all of it are positions in a list with so many items.
MOS_INLINE bool mos_span_within(mos_span a, uint32_t count) { return a.fits && a.least >= 0 && a.most < (int64_t)count; }

// `a + b`, `a - b`, `a * b` in a loop that was checked before it began.
MOS_INLINE int32_t mos_sure_add_i32(int32_t a, int32_t b, mos_at at) { return (void)at, a + b; }
MOS_INLINE int32_t mos_sure_sub_i32(int32_t a, int32_t b, mos_at at) { return (void)at, a - b; }
MOS_INLINE int32_t mos_sure_mul_i32(int32_t a, int32_t b, mos_at at) { return (void)at, a * b; }

// `-a`, `/`, `%`, `<<`, `>>`. Division truncates; the least value `/ -1` stops, and `% -1` gives 0.
#define MOS_SIGNED(S, T, U, Least, Bits) \
  MOS_INLINE T mos_neg_##S(T a, mos_at at) { \
    if (MOS_UNLIKELY(a == Least)) mos_stop_overflow(at); \
    return (T)-a; \
  } \
  MOS_INLINE T mos_div_##S(T a, T b, mos_at at) { \
    if (MOS_UNLIKELY(b == 0)) mos_stop_zero(at); \
    if (MOS_UNLIKELY(b == -1 && a == Least)) mos_stop_overflow(at); \
    return (T)(a / b); \
  } \
  MOS_INLINE T mos_rem_##S(T a, T b, mos_at at) { \
    if (MOS_UNLIKELY(b == 0)) mos_stop_zero(at); \
    return b == -1 ? 0 : (T)(a % b); \
  } \
  MOS_SHIFTS(S, T, U, Bits)
#define MOS_UNSIGNED(S, T, Bits) \
  MOS_INLINE T mos_neg_##S(T a, mos_at at) { \
    if (MOS_UNLIKELY(a != 0)) mos_stop_overflow(at); \
    return 0; \
  } \
  MOS_INLINE T mos_div_##S(T a, T b, mos_at at) { \
    if (MOS_UNLIKELY(b == 0)) mos_stop_zero(at); \
    return (T)(a / b); \
  } \
  MOS_INLINE T mos_rem_##S(T a, T b, mos_at at) { \
    if (MOS_UNLIKELY(b == 0)) mos_stop_zero(at); \
    return (T)(a % b); \
  } \
  MOS_SHIFTS(S, T, T, Bits)
#define MOS_SHIFTS(S, T, U, Bits) \
  MOS_INLINE T mos_shl_##S(T a, int32_t by, mos_at at) { \
    if (MOS_UNLIKELY((uint32_t)by >= Bits)) mos_stop_shift(at); \
    return (T)(U)((U)a << by); \
  } \
  MOS_INLINE T mos_shr_##S(T a, int32_t by, mos_at at) { \
    if (MOS_UNLIKELY((uint32_t)by >= Bits)) mos_stop_shift(at); \
    return (T)(a >> by); \
  }
MOS_SIGNED(i8, int8_t, uint8_t, INT8_MIN, 8)
MOS_SIGNED(i16, int16_t, uint16_t, INT16_MIN, 16)
MOS_SIGNED(i32, int32_t, uint32_t, INT32_MIN, 32)
MOS_SIGNED(i64, int64_t, uint64_t, INT64_MIN, 64)
MOS_UNSIGNED(u8, uint8_t, 8)
MOS_UNSIGNED(u16, uint16_t, 16)
MOS_UNSIGNED(u32, uint32_t, 32)
MOS_UNSIGNED(u64, uint64_t, 64)

// The bits that fit, or the nearest number that does. `W` is unsigned and at least as large as `unsigned`, because C makes smaller numbers
// an `int` before it multiplies them, which could overflow.
#define MOS_FITTING(S, T, W, Least, Greatest) \
  MOS_INLINE T mos_wrapping_add_##S(T a, T b) { return (T)((W)a + (W)b); } \
  MOS_INLINE T mos_wrapping_sub_##S(T a, T b) { return (T)((W)a - (W)b); } \
  MOS_INLINE T mos_wrapping_mul_##S(T a, T b) { return (T)((W)a * (W)b); } \
  MOS_INLINE T mos_saturating_add_##S(T a, T b) { \
    if (b > 0) return a > Greatest - b ? Greatest : (T)(a + b); \
    return a < Least - b ? Least : (T)(a + b); \
  } \
  MOS_INLINE T mos_saturating_sub_##S(T a, T b) { \
    if (b > 0) return a < Least + b ? Least : (T)(a - b); \
    return a > Greatest + b ? Greatest : (T)(a - b); \
  }
MOS_FITTING(i8, int8_t, uint32_t, INT8_MIN, INT8_MAX)
MOS_FITTING(i16, int16_t, uint32_t, INT16_MIN, INT16_MAX)
MOS_FITTING(i32, int32_t, uint32_t, INT32_MIN, INT32_MAX)
MOS_FITTING(i64, int64_t, uint64_t, INT64_MIN, INT64_MAX)
MOS_FITTING(u8, uint8_t, uint32_t, 0, UINT8_MAX)
MOS_FITTING(u16, uint16_t, uint32_t, 0, UINT16_MAX)
MOS_FITTING(u32, uint32_t, uint32_t, 0, UINT32_MAX)
MOS_FITTING(u64, uint64_t, uint64_t, 0, UINT64_MAX)
MOS_INLINE uint8_t mos_clamped_u8(int32_t x) { return x < 0 ? 0 : x > 255 ? 255 : (uint8_t)x; }

// `float` to `int`: the result, or the program stops. Halves go away from zero.
MOS_INLINE int32_t mos_truncate(double x, mos_at at) {
  if (MOS_UNLIKELY(!(x > -2147483649.0 && x < 2147483648.0))) mos_stop_range(x, at);
  return (int32_t)x;
}
MOS_INLINE int32_t mos_round(double x, mos_at at) {
  if (MOS_UNLIKELY(!(x > -2147483648.5 && x < 2147483647.5))) mos_stop_range(x, at);
  // The number just below ½, because x + ½ can round up to the next whole number by itself.
  return (int32_t)(x < 0 ? x - 0.49999999999999994 : x + 0.49999999999999994);
}
MOS_INLINE int32_t mos_floor_i32(double x, mos_at at) {
  if (MOS_UNLIKELY(!(x >= -2147483648.0 && x < 2147483648.0))) mos_stop_range(x, at);
  int32_t i = (int32_t)x;
  return i - (x < i);
}
MOS_INLINE int32_t mos_ceil(double x, mos_at at) {
  if (MOS_UNLIKELY(!(x > -2147483649.0 && x <= 2147483647.0))) mos_stop_range(x, at);
  int32_t i = (int32_t)x;
  return i + (x > i);
}
// `int.from`
MOS_INLINE mos_opt_i32 mos_i32_from(double x) {
  mos_opt_i32 r = {0, false};
  if (x >= -2147483648.0 && x <= 2147483647.0) {
    r.value = (int32_t)x;
    r.has = r.value == x;
    if (!r.has) r.value = 0;
  }
  return r;
}
// `int64.from`
MOS_INLINE mos_opt_i64 mos_i64_from(double x) {
  mos_opt_i64 r = {0, false};
  if (x >= -9223372036854775808.0 && x < 9223372036854775808.0 && mos_floor(x) == x) {
    r.value = (int64_t)x;
    r.has = true;
  }
  return r;
}
// `to_int()` of an `int64`, and `int8.from`, … of an `int64`
#define MOS_NARROW(name, Opt, T, From, fits) \
  MOS_INLINE Opt name(From x) { \
    Opt r = {0, false}; \
    if (fits) r.value = (T)x, r.has = true; \
    return r; \
  }
MOS_NARROW(mos_i64_to_i32, mos_opt_i32, int32_t, int64_t, x >= INT32_MIN && x <= INT32_MAX)
MOS_NARROW(mos_i8_from, mos_opt_i8, int8_t, int64_t, x >= INT8_MIN && x <= INT8_MAX)
MOS_NARROW(mos_i16_from, mos_opt_i16, int16_t, int64_t, x >= INT16_MIN && x <= INT16_MAX)
MOS_NARROW(mos_u8_from, mos_opt_u8, uint8_t, int64_t, x >= 0 && x <= UINT8_MAX)
MOS_NARROW(mos_u16_from, mos_opt_u16, uint16_t, int64_t, x >= 0 && x <= UINT16_MAX)
MOS_NARROW(mos_u32_from, mos_opt_u32, uint32_t, int64_t, x >= 0 && x <= UINT32_MAX)
MOS_NARROW(mos_u64_from, mos_opt_u64, uint64_t, int64_t, x >= 0)
MOS_NARROW(mos_u64_to_i64, mos_opt_i64, int64_t, uint64_t, x <= INT64_MAX)

// `min` and `max` of other types are written out: `b < a ? b : a` and `a < b ? b : a`, each evaluated once.
MOS_INLINE int32_t mos_min_i32(int32_t a, int32_t b) { return b < a ? b : a; }
MOS_INLINE int32_t mos_max_i32(int32_t a, int32_t b) { return a < b ? b : a; }
// They go by `compare`, for which NaN is greater than everything else.
MOS_INLINE double mos_min_f64(double a, double b) { return b < a || a != a ? b : a; }
MOS_INLINE double mos_max_f64(double a, double b) { return a < b || b != b ? b : a; }

// `ByteSize` times or divided by a number: nearest whole byte, halves away from zero.
int64_t mos_bytes_scale(int64_t bytes, double by, bool divide, mos_at at);

// `compare` of `float`: -1, 0 or 1, with NaN after everything else.
MOS_INLINE int mos_compare_f64(double a, double b) {
  return a < b ? -1 : a > b ? 1 : a == b ? 0 : (a != a) - (b != b);
}

// Whether two keys of a map or set are the same: equal, or both NaN.
MOS_INLINE bool mos_same_key_f64(double a, double b) { return a == b || (a != a && b != b); }

// Whether a cell has the same value as before, which isn't `==`: NaN is the same as NaN, and 0.0 is not the same as -0.0.
MOS_INLINE bool mos_same_f64(double a, double b) {
  uint64_t x, y;
  memcpy(&x, &a, sizeof x), memcpy(&y, &b, sizeof y);
  return x == y || (a != a && b != b);
}

// The upper half of a product.
MOS_INLINE int32_t mos_mul_high(int32_t a, int32_t b) { return (int32_t)((int64_t)a * b >> 32); }

// The order of numbers in tuples and the like: -1, 0 or 1, and 2 when one is NaN, which is neither before nor after.
MOS_INLINE int mos_order_f64(double a, double b) { return a < b ? -1 : a > b ? 1 : a == b ? 0 : 2; }

// `Color` is 0xRRGGBBAA. Perceptual functions are in mosaic.h.
MOS_INLINE int32_t mos_color_red(uint32_t c) { return (int32_t)(c >> 24); }
MOS_INLINE int32_t mos_color_green(uint32_t c) { return (int32_t)(c >> 16 & 255); }
MOS_INLINE int32_t mos_color_blue(uint32_t c) { return (int32_t)(c >> 8 & 255); }
MOS_INLINE int32_t mos_color_alpha(uint32_t c) { return (int32_t)(c & 255); }
MOS_INLINE uint32_t mos_color_from_channels(int32_t r, int32_t g, int32_t b, int32_t a) {
  return (uint32_t)mos_clamped_u8(r) << 24 | (uint32_t)mos_clamped_u8(g) << 16 | (uint32_t)mos_clamped_u8(b) << 8 | mos_clamped_u8(a);
}

// Text of numbers: how many characters were written. `out` must have room for MOS_NUMBER_ROOM.
#define MOS_NUMBER_ROOM 32
uint32_t mos_write_i64(char *out, int64_t x);
uint32_t mos_write_u64(char *out, uint64_t x);
uint32_t mos_write_f64(char *out, double x);     // as JavaScript's `Number.prototype.toString`
uint32_t mos_write_f32(char *out, float x);      // the same with the fewest digits for a `float32`
uint32_t mos_write_percent(char *out, double x); // a `Ratio`: `7%` for 0.07

// Numbers in text.
bool mos_read_i64(const char *text, uint32_t bytes, int64_t least, int64_t greatest, int64_t *out);
bool mos_read_f64(const char *text, uint32_t bytes, double *out);

#endif
