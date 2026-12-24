// The operations of lanes.h for MOS_N lanes, with names from MOS_L.

enum { MOS_L(count) = MOS_N };

#if defined(MOS_VECTORS)

typedef uint8_t MOS_L(u8) __attribute__((vector_size(MOS_N)));
typedef int8_t MOS_L(b8) __attribute__((vector_size(MOS_N))); // all bits for `true`
typedef int16_t MOS_L(i16) __attribute__((vector_size(2 * MOS_N), aligned(MOS_N)));
typedef int32_t MOS_L(i32) __attribute__((vector_size(4 * MOS_N), aligned(MOS_N)));
typedef float MOS_L(f32) __attribute__((vector_size(4 * MOS_N), aligned(MOS_N)));
typedef uint16_t MOS_L(bits16) __attribute__((vector_size(2 * MOS_N), aligned(MOS_N)));
typedef uint32_t MOS_L(bits32) __attribute__((vector_size(4 * MOS_N), aligned(MOS_N)));
#define MOS_TO(T, x) __builtin_convertvector(x, MOS_L(T))

// Values in memory.
#define MOS_LOADS(T, item) \
  MOS_EACH_LANE MOS_L(T) MOS_L(load_##T)(const item *from) { \
    MOS_L(T) x; \
    memcpy(&x, from, sizeof x); \
    return x; \
  } \
  MOS_EACH_LANE void MOS_L(store_##T)(item *to, MOS_L(T) x) { memcpy(to, &x, sizeof x); } \
  MOS_EACH_LANE MOS_L(T) MOS_L(all_##T)(item x) { return x - (MOS_L(T)){0}; }
MOS_LOADS(u8, uint8_t)
MOS_LOADS(i16, int16_t)
MOS_LOADS(i32, int32_t)
MOS_LOADS(f32, float)
#undef MOS_LOADS
MOS_EACH_LANE MOS_L(b8) MOS_L(load_b8)(const bool *from) {
  MOS_L(b8) x;
  memcpy(&x, from, sizeof x);
  return -x;
}
MOS_EACH_LANE void MOS_L(store_b8)(bool *to, MOS_L(b8) x) {
  x = -x;
  memcpy(to, &x, sizeof x);
}
MOS_EACH_LANE MOS_L(b8) MOS_L(all_b8)(bool x) { return (int8_t)-x - (MOS_L(b8)){0}; }

// Masks: the type of the numbers that a comparison of T gives, and of the bits of a T.
#define MOS_CHOICES(T, Mask) \
  MOS_EACH_LANE MOS_L(T) MOS_L(choose_##T)(Mask yes, MOS_L(T) a, MOS_L(T) b) { return (MOS_L(T))(((Mask)a & yes) | ((Mask)b & ~yes)); } \
  MOS_EACH_LANE MOS_L(b8) MOS_L(equals_##T)(MOS_L(T) x, MOS_L(T) y) { return MOS_TO(b8, x == y); } \
  MOS_EACH_LANE MOS_L(b8) MOS_L(is_less_##T)(MOS_L(T) x, MOS_L(T) y) { return MOS_TO(b8, x < y); } \
  MOS_EACH_LANE MOS_L(T) MOS_L(select_##T)(MOS_L(b8) c, MOS_L(T) a, MOS_L(T) b) { return MOS_L(choose_##T)(__builtin_convertvector(c, Mask), a, b); }
#define MOS_ORDERED(T, Mask) \
  MOS_EACH_LANE MOS_L(T) MOS_L(min_##T)(MOS_L(T) x, MOS_L(T) y) { return MOS_L(choose_##T)(y < x, y, x); } \
  MOS_EACH_LANE MOS_L(T) MOS_L(max_##T)(MOS_L(T) x, MOS_L(T) y) { return MOS_L(choose_##T)(x < y, y, x); }
MOS_CHOICES(u8, MOS_L(b8))
MOS_CHOICES(i16, MOS_L(i16))
MOS_CHOICES(i32, MOS_L(i32))
MOS_CHOICES(f32, MOS_L(i32))
MOS_ORDERED(u8, MOS_L(b8))
MOS_ORDERED(i16, MOS_L(i16))
MOS_ORDERED(i32, MOS_L(i32))
MOS_ORDERED(f32, MOS_L(i32))
#undef MOS_CHOICES
#undef MOS_ORDERED
MOS_EACH_LANE MOS_L(b8) MOS_L(and_b8)(MOS_L(b8) x, MOS_L(b8) y) { return x & y; }
MOS_EACH_LANE MOS_L(b8) MOS_L(or_b8)(MOS_L(b8) x, MOS_L(b8) y) { return x | y; }
MOS_EACH_LANE MOS_L(b8) MOS_L(not_b8)(MOS_L(b8) x) { return ~x; }
MOS_EACH_LANE MOS_L(b8) MOS_L(equals_b8)(MOS_L(b8) x, MOS_L(b8) y) { return ~(x ^ y); }
MOS_EACH_LANE MOS_L(b8) MOS_L(is_less_b8)(MOS_L(b8) x, MOS_L(b8) y) { return ~x & y; }
MOS_EACH_LANE MOS_L(b8) MOS_L(min_b8)(MOS_L(b8) x, MOS_L(b8) y) { return x & y; }
MOS_EACH_LANE MOS_L(b8) MOS_L(max_b8)(MOS_L(b8) x, MOS_L(b8) y) { return x | y; }
MOS_EACH_LANE MOS_L(b8) MOS_L(select_b8)(MOS_L(b8) c, MOS_L(b8) a, MOS_L(b8) b) { return (a & c) | (b & ~c); }

// Whole numbers.
MOS_EACH_LANE MOS_L(u8) MOS_L(wrapping_add_u8)(MOS_L(u8) x, MOS_L(u8) y) { return x + y; }
MOS_EACH_LANE MOS_L(u8) MOS_L(wrapping_sub_u8)(MOS_L(u8) x, MOS_L(u8) y) { return x - y; }
MOS_EACH_LANE MOS_L(u8) MOS_L(saturating_add_u8)(MOS_L(u8) x, MOS_L(u8) y) {
  MOS_L(u8) sum = x + y;
  return sum | (MOS_L(u8))(sum < x);
}
MOS_EACH_LANE MOS_L(u8) MOS_L(saturating_sub_u8)(MOS_L(u8) x, MOS_L(u8) y) { return (x - y) & (MOS_L(u8))(x > y); }
MOS_EACH_LANE MOS_L(u8) MOS_L(average_u8)(MOS_L(u8) x, MOS_L(u8) y) {
  // No bits are lost: the odd ones of both count half, and round up.
  return (x | y) - ((x ^ y) >> 1);
}
MOS_EACH_LANE MOS_L(i16) MOS_L(to_i16_u8)(MOS_L(u8) x) { return MOS_TO(i16, x); }
MOS_EACH_LANE MOS_L(i32) MOS_L(to_i32_u8)(MOS_L(u8) x) { return MOS_TO(i32, x); }
MOS_EACH_LANE MOS_L(i32) MOS_L(to_i32_i16)(MOS_L(i16) x) { return MOS_TO(i32, x); }

#define MOS_WRAPPING(T, Bits) \
  MOS_EACH_LANE MOS_L(T) MOS_L(wrapping_add_##T)(MOS_L(T) x, MOS_L(T) y) { return (MOS_L(T))((Bits)x + (Bits)y); } \
  MOS_EACH_LANE MOS_L(T) MOS_L(wrapping_sub_##T)(MOS_L(T) x, MOS_L(T) y) { return (MOS_L(T))((Bits)x - (Bits)y); } \
  MOS_EACH_LANE MOS_L(T) MOS_L(wrapping_mul_##T)(MOS_L(T) x, MOS_L(T) y) { return (MOS_L(T))((Bits)x * (Bits)y); }
MOS_WRAPPING(i16, MOS_L(bits16))
MOS_WRAPPING(i32, MOS_L(bits32))
#undef MOS_WRAPPING
MOS_EACH_LANE MOS_L(i16) MOS_L(shift_left_i16)(MOS_L(i16) x, int32_t by) { return (MOS_L(i16))((MOS_L(bits16))x << ((uint16_t)by - (MOS_L(bits16)){0})); }
MOS_EACH_LANE MOS_L(i16) MOS_L(shift_right_i16)(MOS_L(i16) x, int32_t by) { return x >> ((int16_t)by - (MOS_L(i16)){0}); }
MOS_EACH_LANE MOS_L(i32) MOS_L(shift_left_i32)(MOS_L(i32) x, int32_t by) { return (MOS_L(i32))((MOS_L(bits32))x << ((uint32_t)by - (MOS_L(bits32)){0})); }
MOS_EACH_LANE MOS_L(i32) MOS_L(shift_right_i32)(MOS_L(i32) x, int32_t by) { return x >> (by - (MOS_L(i32)){0}); }

#define MOS_BITS(T) \
  MOS_EACH_LANE MOS_L(T) MOS_L(bit_and_##T)(MOS_L(T) x, MOS_L(T) y) { return x & y; } \
  MOS_EACH_LANE MOS_L(T) MOS_L(bit_or_##T)(MOS_L(T) x, MOS_L(T) y) { return x | y; } \
  MOS_EACH_LANE MOS_L(T) MOS_L(bit_xor_##T)(MOS_L(T) x, MOS_L(T) y) { return x ^ y; }
MOS_BITS(u8)
MOS_BITS(i32)
#undef MOS_BITS

MOS_EACH_LANE MOS_L(i16) MOS_L(to_i16_i32)(MOS_L(i32) x) {
  MOS_L(i32) low = MOS_L(all_i32)(INT16_MIN), high = MOS_L(all_i32)(INT16_MAX);
  return MOS_TO(i16, MOS_L(min_i32)(MOS_L(max_i32)(x, low), high));
}
MOS_EACH_LANE MOS_L(u8) MOS_L(to_u8_i32)(MOS_L(i32) x) {
  return MOS_TO(u8, MOS_L(min_i32)(MOS_L(max_i32)(x, MOS_L(all_i32)(0)), MOS_L(all_i32)(UINT8_MAX)));
}
MOS_EACH_LANE MOS_L(u8) MOS_L(to_u8_i16)(MOS_L(i16) x) {
  return MOS_TO(u8, MOS_L(min_i16)(MOS_L(max_i16)(x, MOS_L(all_i16)(0)), MOS_L(all_i16)(UINT8_MAX)));
}
MOS_EACH_LANE MOS_L(i16) MOS_L(saturating_add_i16)(MOS_L(i16) x, MOS_L(i16) y) { return MOS_L(to_i16_i32)(MOS_TO(i32, x) + MOS_TO(i32, y)); }
MOS_EACH_LANE MOS_L(i16) MOS_L(saturating_sub_i16)(MOS_L(i16) x, MOS_L(i16) y) { return MOS_L(to_i16_i32)(MOS_TO(i32, x) - MOS_TO(i32, y)); }
MOS_EACH_LANE MOS_L(i16) MOS_L(multiply_high_i16)(MOS_L(i16) x, MOS_L(i16) y) { return MOS_TO(i16, (MOS_TO(i32, x) * MOS_TO(i32, y)) >> 16); }

// `float32`.
MOS_EACH_LANE MOS_L(f32) MOS_L(to_f32_i32)(MOS_L(i32) x) { return MOS_TO(f32, x); }
MOS_EACH_LANE MOS_L(f32) MOS_L(add_f32)(MOS_L(f32) x, MOS_L(f32) y) { return x + y; }
MOS_EACH_LANE MOS_L(f32) MOS_L(sub_f32)(MOS_L(f32) x, MOS_L(f32) y) { return x - y; }
MOS_EACH_LANE MOS_L(f32) MOS_L(mul_f32)(MOS_L(f32) x, MOS_L(f32) y) { return x * y; }
MOS_EACH_LANE MOS_L(f32) MOS_L(div_f32)(MOS_L(f32) x, MOS_L(f32) y) { return x / y; }
MOS_EACH_LANE MOS_L(f32) MOS_L(sqrt_f32)(MOS_L(f32) x) {
  for (int i = 0; i < MOS_N; i++) x[i] = __builtin_sqrtf(x[i]);
  return x;
}
MOS_EACH_LANE MOS_L(f32) MOS_L(abs_f32)(MOS_L(f32) x) { return (MOS_L(f32))((MOS_L(i32))x & INT32_MAX); }
MOS_EACH_LANE MOS_L(i32) MOS_L(to_i32_f32)(MOS_L(f32) x) {
  // Adding 2^23 leaves no room for bits after the point, and rounds to the nearest even number.
  MOS_L(f32) size = MOS_L(abs_f32)(x), big = MOS_L(all_f32)(8388608.0f), limit = MOS_L(all_f32)(2147483648.0f);
  MOS_L(f32) whole = MOS_L(choose_f32)(size < big, (size + big) - big, size);
  MOS_L(i32) sign = (MOS_L(i32))x >> 31;
  MOS_L(i32) made = MOS_TO(i32, MOS_L(choose_f32)(whole < limit, whole, MOS_L(all_f32)(0)));
  made = (made ^ sign) - sign;
  MOS_L(i32) end = sign ^ INT32_MAX;
  return MOS_L(choose_i32)(whole >= limit, end, made);
}
#undef MOS_TO

#else

// For compilers without vectors: arrays, in the hope that loops become vectors.
typedef struct { uint8_t at[MOS_N]; } MOS_L(u8);
typedef struct { bool at[MOS_N]; } MOS_L(b8);
typedef struct { int16_t at[MOS_N]; } MOS_L(i16);
typedef struct { int32_t at[MOS_N]; } MOS_L(i32);
typedef struct { float at[MOS_N]; } MOS_L(f32);

#define MOS_LANE1(R, name, T, value) \
  MOS_EACH_LANE MOS_L(R) MOS_L(name)(MOS_L(T) x) { \
    MOS_L(R) r; \
    for (int i = 0; i < MOS_N; i++) r.at[i] = value; \
    return r; \
  }
#define MOS_LANE2(R, name, T, value) \
  MOS_EACH_LANE MOS_L(R) MOS_L(name)(MOS_L(T) x, MOS_L(T) y) { \
    MOS_L(R) r; \
    for (int i = 0; i < MOS_N; i++) r.at[i] = value; \
    return r; \
  }
#define X x.at[i]
#define Y y.at[i]
#define MOS_ANY(T, item) \
  MOS_EACH_LANE MOS_L(T) MOS_L(load_##T)(const item *from) { \
    MOS_L(T) x; \
    memcpy(x.at, from, sizeof x.at); \
    return x; \
  } \
  MOS_EACH_LANE void MOS_L(store_##T)(item *to, MOS_L(T) x) { memcpy(to, x.at, sizeof x.at); } \
  MOS_EACH_LANE MOS_L(T) MOS_L(all_##T)(item value) { \
    MOS_L(T) x; \
    for (int i = 0; i < MOS_N; i++) X = value; \
    return x; \
  } \
  MOS_EACH_LANE MOS_L(T) MOS_L(select_##T)(MOS_L(b8) c, MOS_L(T) x, MOS_L(T) y) { \
    for (int i = 0; i < MOS_N; i++) X = c.at[i] ? X : Y; \
    return x; \
  } \
  MOS_LANE2(b8, equals_##T, T, X == Y) \
  MOS_LANE2(b8, is_less_##T, T, X < Y) \
  MOS_LANE2(T, min_##T, T, Y < X ? Y : X) \
  MOS_LANE2(T, max_##T, T, X < Y ? Y : X)
MOS_ANY(u8, uint8_t)
MOS_ANY(b8, bool)
MOS_ANY(i16, int16_t)
MOS_ANY(i32, int32_t)
MOS_ANY(f32, float)
MOS_LANE2(b8, and_b8, b8, X && Y)
MOS_LANE2(b8, or_b8, b8, X || Y)
MOS_LANE1(b8, not_b8, b8, !X)

#define MOS_WITHIN(v, low, high) ((v) < (low) ? (low) : (v) > (high) ? (high) : (v))
MOS_LANE2(u8, wrapping_add_u8, u8, (uint8_t)(X + Y))
MOS_LANE2(u8, wrapping_sub_u8, u8, (uint8_t)(X - Y))
MOS_LANE2(u8, saturating_add_u8, u8, (uint8_t)MOS_WITHIN(X + Y, 0, 255))
MOS_LANE2(u8, saturating_sub_u8, u8, (uint8_t)MOS_WITHIN(X - Y, 0, 255))
MOS_LANE2(u8, average_u8, u8, (uint8_t)((X + Y + 1) >> 1))
MOS_LANE1(i16, to_i16_u8, u8, X)
MOS_LANE1(i32, to_i32_u8, u8, X)
MOS_LANE1(i32, to_i32_i16, i16, X)
MOS_LANE2(i16, wrapping_add_i16, i16, (int16_t)(X + Y))
MOS_LANE2(i16, wrapping_sub_i16, i16, (int16_t)(X - Y))
MOS_LANE2(i16, wrapping_mul_i16, i16, (int16_t)(X * Y))
MOS_LANE2(i16, saturating_add_i16, i16, (int16_t)MOS_WITHIN(X + Y, INT16_MIN, INT16_MAX))
MOS_LANE2(i16, saturating_sub_i16, i16, (int16_t)MOS_WITHIN(X - Y, INT16_MIN, INT16_MAX))
MOS_LANE2(i16, multiply_high_i16, i16, (int16_t)((X * Y) >> 16))
MOS_LANE2(i32, wrapping_add_i32, i32, (int32_t)((uint32_t)X + (uint32_t)Y))
MOS_LANE2(i32, wrapping_sub_i32, i32, (int32_t)((uint32_t)X - (uint32_t)Y))
MOS_LANE2(i32, wrapping_mul_i32, i32, (int32_t)((uint32_t)X * (uint32_t)Y))
MOS_LANE2(u8, bit_and_u8, u8, X & Y)
MOS_LANE2(u8, bit_or_u8, u8, X | Y)
MOS_LANE2(u8, bit_xor_u8, u8, X ^ Y)
MOS_LANE2(i32, bit_and_i32, i32, X & Y)
MOS_LANE2(i32, bit_or_i32, i32, X | Y)
MOS_LANE2(i32, bit_xor_i32, i32, X ^ Y)
MOS_LANE1(i16, to_i16_i32, i32, (int16_t)MOS_WITHIN(X, INT16_MIN, INT16_MAX))
MOS_LANE1(u8, to_u8_i32, i32, (uint8_t)MOS_WITHIN(X, 0, 255))
MOS_LANE1(u8, to_u8_i16, i16, (uint8_t)MOS_WITHIN(X, 0, 255))
MOS_LANE1(f32, to_f32_i32, i32, (float)X)
MOS_LANE2(f32, add_f32, f32, X + Y)
MOS_LANE2(f32, sub_f32, f32, X - Y)
MOS_LANE2(f32, mul_f32, f32, X * Y)
MOS_LANE2(f32, div_f32, f32, X / Y)
MOS_LANE1(f32, sqrt_f32, f32, (float)mos_sqrt(X))
MOS_LANE1(f32, abs_f32, f32, X < 0 ? -X : X == 0 ? 0.0f : X)
#define MOS_LANES_SHIFTS(T, Bits) \
  MOS_EACH_LANE MOS_L(T) MOS_L(shift_left_##T)(MOS_L(T) x, int32_t by) { \
    for (int i = 0; i < MOS_N; i++) X = (Bits)((uint32_t)X << by); \
    return x; \
  } \
  MOS_EACH_LANE MOS_L(T) MOS_L(shift_right_##T)(MOS_L(T) x, int32_t by) { \
    for (int i = 0; i < MOS_N; i++) X = (Bits)(X >> by); \
    return x; \
  }
MOS_LANES_SHIFTS(i16, int16_t)
MOS_LANES_SHIFTS(i32, int32_t)
MOS_EACH_LANE int32_t MOS_L(whole)(float x) {
  double size = x < 0 ? -(double)x : (double)x;
  if (x != x) return 0;
  if (size >= 2147483648.0) return x < 0 ? INT32_MIN : INT32_MAX;
  // Adding 2^52 leaves no room for bits after the point, and rounds to the nearest even number.
  volatile double sum = size + 4503599627370496.0;
  int32_t whole = (int32_t)(sum - 4503599627370496.0);
  return x < 0 ? -whole : whole;
}
MOS_LANE1(i32, to_i32_f32, f32, MOS_L(whole)(X))
#undef X
#undef Y
#undef MOS_LANE1
#undef MOS_LANE2
#undef MOS_ANY
#undef MOS_WITHIN
#undef MOS_LANES_SHIFTS

#endif
