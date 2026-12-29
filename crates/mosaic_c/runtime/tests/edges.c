// Values at their limits: numbers next to the ends of their ranges, NaN as a key, collections that are put into themselves, text with zeros and with
// characters of four bytes, and values that are very deep. What must come out is worked out here in another way, or stands in the specification.
#include <math.h>
#if !defined(__wasm__)
#include <setjmp.h>
#endif

#include "test.h"

// Runs `statement`, which must stop the program with `code`.
#if defined(__wasm__)
#define STOPS(code, statement) ((void)0)
#else
static jmp_buf stopped;
static const char *stop_code;
static void on_stop(const char *code) {
  stop_code = code;
  longjmp(stopped, 1);
}
#define STOPS(code, statement) \
  do { \
    fake_stopping = on_stop, stop_code = NULL; \
    if (!setjmp(stopped)) { statement; } \
    fake_stopping = NULL; \
    CHECK(stop_code && strcmp(stop_code, code) == 0, "%s: %s and not %s", #statement, stop_code ? stop_code : "goes on", code); \
    start(); \
  } while (0)
#endif
static void start(void) {
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
}

// Whole numbers -------------------------------------------------------------------------------------------------------

// The limits written with the numbers' own type. This is for the types whose products don't fit `exact` everywhere.
#define WIDE(S, T, Least, Greatest, Bits, IS_NEGATIVE) \
  static void wide_##S(T a, T b) { \
    if (IS_NEGATIVE(b) ? a < (T)((Least) - b) : a > (T)((Greatest) - b)) STOPS("int.overflow", mos_add_##S(a, b, 0)); \
    else CHECK(mos_add_##S(a, b, 0) == (T)(a + b), "%lld + %lld", (long long)a, (long long)b); \
    if (IS_NEGATIVE(b) ? a > (T)((Greatest) + b) : a < (T)((Least) + b)) STOPS("int.overflow", mos_sub_##S(a, b, 0)); \
    else CHECK(mos_sub_##S(a, b, 0) == (T)(a - b), "%lld - %lld", (long long)a, (long long)b); \
    bool over = false; \
    if (a != 0 && b != 0) { \
      if (IS_NEGATIVE(a)) over = IS_NEGATIVE(b) ? b < (Greatest) / a : a < (Least) / b; \
      else over = IS_NEGATIVE(b) ? b < (Least) / a : a > (Greatest) / b; \
    } \
    if (over) STOPS("int.overflow", mos_mul_##S(a, b, 0)); \
    else CHECK(mos_mul_##S(a, b, 0) == (T)(a * b), "%lld * %lld", (long long)a, (long long)b); \
    if (b == 0) { \
      STOPS("int.divide_by_zero", mos_div_##S(a, b, 0)); \
      STOPS("int.divide_by_zero", mos_rem_##S(a, b, 0)); \
    } else if (IS_NEGATIVE(b) && (T)(b + 1) == 0) { \
      if (a == (Least)) STOPS("int.overflow", mos_div_##S(a, b, 0)); \
      else CHECK(mos_div_##S(a, b, 0) == (T)(0 - a), "%lld / -1", (long long)a); \
      CHECK(mos_rem_##S(a, b, 0) == 0, "%lld %% -1", (long long)a); \
    } else { \
      T part = mos_div_##S(a, b, 0), rest = mos_rem_##S(a, b, 0); \
      CHECK((T)(part * b) + rest == a && (rest == 0 || (IS_NEGATIVE(rest) == IS_NEGATIVE(a) && (uint64_t)(IS_NEGATIVE(rest) ? 0 - (uint64_t)rest : (uint64_t)rest) < (IS_NEGATIVE(b) ? 0 - (uint64_t)b : (uint64_t)b))), \
            "%lld / %lld", (long long)a, (long long)b); \
    } \
    volatile int32_t by = (int32_t)((uint64_t)b & 127); \
    if (by >= Bits) { \
      STOPS("int.shift", mos_shl_##S(a, by, 0)); \
      STOPS("int.shift", mos_shr_##S(a, by, 0)); \
    } else { \
      T up = a, down = a; \
      for (int i = 0; i < by; i++) { \
        up = (T)((uint64_t)up * 2); \
        down = (T)(down / 2 - (IS_NEGATIVE(down) && down % 2 != 0)); \
      } \
      CHECK(mos_shl_##S(a, by, 0) == up && mos_shr_##S(a, by, 0) == down, "%lld << or >> %d", (long long)a, by); \
    } \
  } \
  static void wide_numbers_##S(void) { \
    T some[400]; \
    int count = 0; \
    for (int i = 0; i < Bits; i++) \
      for (int d = -1; d <= 1; d++) some[count++] = (T)(((uint64_t)1 << i) + (uint64_t)(int64_t)d), some[count++] = (T)(0 - ((uint64_t)1 << i) + (uint64_t)(int64_t)d); \
    for (int a = 0; a < count; a++) \
      for (int b = 0; b < count; b++) wide_##S(some[a], some[b]); \
    for (int i = 0; i < 20000; i++) wide_##S((T)(random_u64() >> below(64)), (T)(random_u64() >> below(64))); \
  }
#define BELOW_0(x) ((x) < 0)
#define NEVER(x) ((void)(x), false)
WIDE(i64, int64_t, INT64_MIN, INT64_MAX, 64, BELOW_0)
WIDE(u32, uint32_t, 0u, UINT32_MAX, 32, NEVER)
WIDE(u64, uint64_t, UINT64_C(0), UINT64_MAX, 64, NEVER)

#if defined(__SIZEOF_INT128__)
typedef __int128 exact;
typedef unsigned __int128 bits_of_exact;
#define LARGEST_EXACT (((exact)1 << 126) - 1 + ((exact)1 << 126))
#else
typedef int64_t exact;
typedef uint64_t bits_of_exact;
#define LARGEST_EXACT INT64_MAX
#endif
// Without a check of its own: clang needs a function for one that many Linux systems for ARM don't have.
static exact product(exact a, exact b) { return (exact)((bits_of_exact)a * (bits_of_exact)b); }
#define WHOLE(S, T, Least, Greatest, Bits) \
  static void whole_##S(T a, T b) { \
    volatile exact x = a, y = b; /* GCC 12 believes that setjmp could lose them */ \
    exact r; \
    r = x + y; \
    if (r < (exact)(Least) || r > (exact)(Greatest)) STOPS("int.overflow", mos_add_##S(a, b, 0)); \
    else CHECK(mos_add_##S(a, b, 0) == r, "%lld + %lld", (long long)a, (long long)b); \
    r = x - y; \
    if (r < (exact)(Least) || r > (exact)(Greatest)) STOPS("int.overflow", mos_sub_##S(a, b, 0)); \
    else CHECK(mos_sub_##S(a, b, 0) == r, "%lld - %lld", (long long)a, (long long)b); \
    bool fits = x <= 0 || y <= 0 || x <= LARGEST_EXACT / y; /* only two numbers above 0 can have a product that is too large */ \
    r = product(x, y); \
    if (!fits || r < (exact)(Least) || r > (exact)(Greatest)) STOPS("int.overflow", mos_mul_##S(a, b, 0)); \
    else CHECK(mos_mul_##S(a, b, 0) == r, "%lld * %lld", (long long)a, (long long)b); \
    if (-x < (exact)(Least) || -x > (exact)(Greatest)) STOPS("int.overflow", mos_neg_##S(a, 0)); \
    else CHECK(mos_neg_##S(a, 0) == -x, "-%lld", (long long)a); \
    if (y == 0) { \
      STOPS("int.divide_by_zero", mos_div_##S(a, b, 0)); \
      STOPS("int.divide_by_zero", mos_rem_##S(a, b, 0)); \
    } else { \
      if (x / y > (exact)(Greatest)) STOPS("int.overflow", mos_div_##S(a, b, 0)); \
      else CHECK(mos_div_##S(a, b, 0) == x / y, "%lld / %lld", (long long)a, (long long)b); \
      CHECK(mos_rem_##S(a, b, 0) == x % y, "%lld %% %lld", (long long)a, (long long)b); \
    } \
    volatile int32_t by = y < INT32_MIN ? INT32_MIN : y > INT32_MAX ? INT32_MAX : (int32_t)y; \
    if (by < 0 || by >= Bits) { \
      STOPS("int.shift", mos_shl_##S(a, by, 0)); \
      STOPS("int.shift", mos_shr_##S(a, by, 0)); \
    } else { \
      exact size = (exact)1 << by, down = x / size - (x % size < 0), up = product(x, size), range = (exact)1 << Bits; \
      up = ((up % range) + range) % range; \
      if (up > (exact)(Greatest)) up -= range; \
      CHECK(mos_shr_##S(a, by, 0) == down, "%lld >> %d", (long long)a, by); \
      CHECK(mos_shl_##S(a, by, 0) == up, "%lld << %d", (long long)a, by); \
    } \
  } \
  static void whole_numbers_##S(void) { \
    if (Bits == 8) { \
      for (int a = 0; a < 256; a++) \
        for (int b = 0; b < 256; b++) whole_##S((T)a, (T)b); \
      return; \
    } \
    T some[400]; \
    int count = 0; \
    for (int i = 0; i < Bits; i++) \
      for (int d = -1; d <= 1; d++) some[count++] = (T)(((uint64_t)1 << i) + (uint64_t)(int64_t)d), some[count++] = (T)(0 - ((uint64_t)1 << i) + (uint64_t)(int64_t)d); \
    for (int a = 0; a < count; a++) \
      for (int b = 0; b < count; b++) whole_##S(some[a], some[b]); \
    for (int i = 0; i < 20000; i++) whole_##S((T)(random_u64() >> below(64)), (T)(random_u64() >> below(64))); \
  }
WHOLE(i8, int8_t, INT8_MIN, INT8_MAX, 8)
WHOLE(i16, int16_t, INT16_MIN, INT16_MAX, 16)
WHOLE(i32, int32_t, INT32_MIN, INT32_MAX, 32)
WHOLE(u8, uint8_t, 0, UINT8_MAX, 8)
WHOLE(u16, uint16_t, 0, UINT16_MAX, 16)
#if defined(__SIZEOF_INT128__)
WHOLE(i64, int64_t, INT64_MIN, INT64_MAX, 64)
WHOLE(u32, uint32_t, 0, UINT32_MAX, 32)
WHOLE(u64, uint64_t, 0, UINT64_MAX, 64)
#endif
static void whole_numbers(void) {
  whole_numbers_i8(), whole_numbers_i16(), whole_numbers_i32(), whole_numbers_u8(), whole_numbers_u16();
#if defined(__SIZEOF_INT128__)
  whole_numbers_i64(), whole_numbers_u32(), whole_numbers_u64();
#endif
  wide_numbers_i64(), wide_numbers_u32(), wide_numbers_u64();
}

// To the nearest `float`, halves to the even one: worked out with whole numbers.
static double nearest(uint64_t x) {
  int by = 0;
  while (by < 11 && x >> by >> 53) by++;
  uint64_t kept = x >> by, rest = x - (kept << by), half = by ? UINT64_C(1) << (by - 1) : 1;
  if (by && (rest > half || (rest == half && kept & 1))) kept++;
  double r = (double)kept;
  while (by--) r *= 2;
  return r;
}
static void conversions(void) {
  for (int bit = 0; bit < 64; bit++)
    for (int d = -3; d <= 3; d++)
      for (int low = 0; low < 12; low++) {
        uint64_t x = (UINT64_C(1) << bit) + (UINT64_C(1) << low) + (uint64_t)(int64_t)d, y = 0 - x;
        volatile uint64_t a = x, b = y;
        volatile int64_t c = (int64_t)x;
        CHECK((double)a == nearest(x) && (double)b == nearest(y), "%llu to float", (unsigned long long)x);
        CHECK((double)c == (c < 0 ? -nearest(0 - x) : nearest(x)), "%lld to float", (long long)c);
      }
  CHECK(!mos_i64_from(9223372036854775808.0).has && mos_i64_from(-9223372036854775808.0).value == INT64_MIN && mos_i64_from(9223372036854774784.0).value == 9223372036854774784, "int64.from");
  CHECK(!mos_i64_from(0.5).has && !mos_i64_from(NAN).has && !mos_i64_from(-INFINITY).has && mos_i64_from(-0.0).has, "int64.from");
  CHECK(!mos_u64_from(-1).has && mos_u64_from(INT64_MAX).value == INT64_MAX && !mos_u64_to_i64(UINT64_C(1) << 63).has && mos_u64_to_i64(INT64_MAX).has, "uint64");
  CHECK(mos_wrapping_mul_i32(INT32_MIN, -1) == INT32_MIN && mos_wrapping_add_i32(INT32_MAX, 1) == INT32_MIN && mos_wrapping_sub_i32(INT32_MIN, 1) == INT32_MAX, "wrapping");
  CHECK(mos_saturating_add_i32(INT32_MIN, INT32_MIN) == INT32_MIN && mos_saturating_sub_i32(0, INT32_MIN) == INT32_MAX && mos_clamped_u8(INT32_MIN) == 0, "saturating");
  CHECK(mos_wrapping_mul_u16(65535, 65535) == 1 && mos_wrapping_mul_i8(-128, -1) == -128 && mos_wrapping_mul_i64(INT64_MIN, -1) == INT64_MIN && mos_wrapping_sub_u64(0, 1) == UINT64_MAX && mos_wrapping_add_i16(32767, 1) == -32768 && mos_wrapping_sub_u8(0, 1) == 255, "wrapping of other sizes");
  CHECK(mos_saturating_add_u64(UINT64_MAX, 1) == UINT64_MAX && mos_saturating_sub_u64(0, UINT64_MAX) == 0 && mos_saturating_add_i64(INT64_MIN, -1) == INT64_MIN && mos_saturating_sub_i64(0, INT64_MIN) == INT64_MAX && mos_saturating_sub_i8(-1, -128) == 127 && mos_saturating_add_u8(200, 100) == 255 && mos_saturating_sub_u32(1, 2) == 0 && mos_saturating_sub_i64(-1, INT64_MIN) == INT64_MAX, "saturating of other sizes");
}

// `min = if b < a { b } else { a }` and `max = if a < b { b } else { a }`, where NaN is above every number.
static void not_numbers(void) {
  static const double some[] = {NAN, -INFINITY, -1, -0.0, 0.0, 1, INFINITY};
  for (int i = 0; i < 7; i++)
    for (int j = 0; j < 7; j++) {
      double a = some[i], b = some[j];
      bool a_first = b != b ? a == a : a < b, b_first = a != a ? b == b : b < a;
      CHECK(mos_same_f64(mos_min_f64(a, b), b_first ? b : a), "min(%g, %g) is %g", a, b, mos_min_f64(a, b));
      CHECK(mos_same_f64(mos_max_f64(a, b), a_first ? b : a), "max(%g, %g) is %g", a, b, mos_max_f64(a, b));
      CHECK(mos_compare_f64(a, b) == b_first - a_first, "compare(%g, %g)", a, b);
      CHECK(!mos_same_key_f64(a, b) || mos_hash_f64(a) == mos_hash_f64(b), "the same key with two hashes: %g, %g", a, b);
    }
}

// Keys ----------------------------------------------------------------------------------------------------------------

MOS_MAP(Floats, double, int32_t, MOS_F64_HASH, MOS_F64_SAME, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING)
MOS_MAP_EQ(Floats, MOS_SAME)
MOS_MAP_SAME(Floats, MOS_SAME_F64, MOS_SAME)
#define INTS_DROP(p) Ints_drop(*(p))
#define INTS_SAME(a, b) Ints_eq(*(a), *(b))
#define INTS_HASH(p) Ints_hash(*(p))
MOS_LIST(Ints, int32_t, mos_plain4)
MOS_LIST_EQ(Ints, MOS_SAME)
MOS_LIST_HASH(Ints, MOS_HASH_INT)
MOS_SET(IntSet, int32_t, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING)
MOS_SET_EQ(IntSet)
MOS_SET_HASH(IntSet)
#define SET_DROP(p) IntSet_drop(*(p))
#define SET_SAME(a, b) IntSet_eq(*(a), *(b))
#define SET_HASH(p) IntSet_hash(*(p))
MOS_MAP(BySet, IntSet, Ints, SET_HASH, SET_SAME, MOS_KEEP, SET_DROP, MOS_KEEP, INTS_DROP) // Map<Set<int>, List<int>>
MOS_MAP_EQ(BySet, INTS_SAME)
MOS_MAP_HASH(BySet, INTS_HASH)
MOS_MAP(ByList, Ints, int32_t, INTS_HASH, INTS_SAME, MOS_KEEP, INTS_DROP, MOS_NOTHING, MOS_NOTHING) // Map<List<int>, int>

MOS_LIST(Doubles, double, mos_plain8)
MOS_LIST_EQ_FLOAT(Doubles, MOS_SAME)
MOS_LIST_COMPARE(Doubles_same, Doubles, MOS_SAME_F64)
MOS_MAP(Prices, int32_t, double, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING)
MOS_MAP_EQ_FLOAT(Prices, MOS_SAME)
MOS_MAP_SAME(Prices, MOS_SAME, MOS_SAME_F64)

static void keys(void) {
  // A collection with NaN isn't equal to itself, but hasn't changed either.
  Doubles some = Doubles_new(0);
  Prices prices = Prices_new(0);
  Doubles_push(&some, 1), Prices_put(&prices, 1, 1);
  CHECK(Doubles_eq(some, some) && Prices_eq(prices, prices), "equal to itself");
  Doubles_push(&some, NAN), Prices_put(&prices, 2, NAN);
  CHECK(!Doubles_eq(some, some) && !Prices_eq(prices, prices), "not equal to itself with NaN");
  CHECK(Doubles_same(some, some) && Prices_same(prices, prices), "but the same");
  Doubles_drop(some), Prices_drop(prices);
  random_state = 3; // the numbers before took more on some targets

  Floats m = Floats_new(0);
  uint64_t other_nan = UINT64_C(0xFFF8000000001234);
  double nan2;
  memcpy(&nan2, &other_nan, 8);
  Floats_put(&m, NAN, 1), Floats_put(&m, 0.0, 2), Floats_put(&m, -0.0, 3), Floats_put(&m, nan2, 4);
  CHECK(m->head.count == 2 && *Floats_get(m, NAN) == 4 && *Floats_get(m, -nan2) == 4 && *Floats_get(m, 0.0) == 3 && signbit(m->at[1].key) == 0, "NaN or 0 as keys");
  Floats n = Floats_new(0);
  Floats_put(&n, -0.0, 3), Floats_put(&n, nan2, 4);
  CHECK(Floats_eq(m, n), "maps are equal in any order, also with NaN as a key");
  CHECK(!Floats_same(m, n), "but not the same");
  for (int i = 0; i < 100; i++) Floats_put(&m, i / 8.0, i); // with a table
  int32_t old;
  CHECK(Floats_remove(&m, nan2, &old) && old == 4 && !Floats_get(m, NAN) && !Floats_remove(&m, NAN, &old), "NaN is taken out");
  Floats_drop(m), Floats_drop(n);

  // Equal values with other histories have the same hash.
  for (int round = 0; round < 500; round++) {
    IntSet a = IntSet_new(0), b = IntSet_new(0);
    uint32_t count = below(20);
    for (uint32_t i = 0; i < count; i++) IntSet_insert(&a, (int32_t)i * 77), IntSet_insert(&b, (int32_t)(count - 1 - i) * 77);
    for (uint32_t i = 0; i < 30; i++) IntSet_insert(&b, -(int32_t)i - 1);
    CHECK(!IntSet_eq(a, b), "sets that differ");
    for (uint32_t i = 0; i < 30; i++) IntSet_remove(&b, -(int32_t)i - 1);
    CHECK(IntSet_eq(a, b) && IntSet_hash(a) == IntSet_hash(b), "equal sets with two hashes");
    see_number(IntSet_hash(a));
    BySet x = BySet_new(0), y = BySet_new(0);
    Ints value = Ints_new(0);
    Ints_push(&value, (int32_t)round);
    BySet_put(&x, a, Ints_keep(value)), BySet_put(&y, b, value);
    CHECK(BySet_eq(x, y) && BySet_hash(x) == BySet_hash(y) && BySet_get(x, b), "maps with sets as keys");
    // The key was shared with the variable, which changes alone.
    IntSet_insert(&a, 1000000);
    CHECK(BySet_eq(x, y) && !BySet_get(x, a), "a key changed in a map");
    BySet_drop(x), BySet_drop(y), IntSet_drop(a), IntSet_drop(b);
  }
  ByList l = ByList_new(0);
  Ints xs = Ints_new(0);
  for (int i = 0; i < 50; i++) Ints_push(&xs, i), ByList_put(&l, xs, i);
  CHECK(l->head.count == 50 && *ByList_get(l, xs) == 49, "lists as keys");
  Ints_change(&xs, 0, 0)[0] = 5;
  CHECK(!ByList_get(l, xs), "a list that changed after it became a key");
  Ints_drop(xs), ByList_drop(l);
  report("keys");
}

// Collections and themselves ------------------------------------------------------------------------------------------

typedef struct Lists_data *Lists;
static void Lists_keep_all(const void *p, uint32_t count);
static void Lists_drop_all(void *p, uint32_t count);
static const mos_type nested = {sizeof(void *), Lists_keep_all, Lists_drop_all};
MOS_LIST(Nest, Lists, nested) // struct Nest { in: List<Nest> }, which is a pointer
static void Lists_keep_all(const void *p, uint32_t count) { for (const Nest *x = p; count; count--, x++) Nest_keep(*x); }
static void Lists_drop_all(void *p, uint32_t count) { for (Nest *x = p; count; count--, x++) Nest_drop(*x); }
static Nest *nest_in(Nest *slot, int32_t index) { return (Nest *)(void *)Nest_change(slot, index, 0); }
static uint32_t size_of(Nest n) {
  uint32_t sum = 1;
  for (uint32_t i = 0; i < n->head.count; i++) sum += size_of((Nest)n->at[i]);
  return sum;
}
typedef struct Tangle_data *Tangle;
static void Tangle_drop(Tangle *x);
MOS_MAP(TangleMap, int32_t, Tangle, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_KEEP, Tangle_drop) // struct Tangle { in: Map<int, Tangle> }
static void Tangle_drop(Tangle *x) { TangleMap_drop((TangleMap)*x); }
MOS_LIST_EQ(mos_strs, MOS_STR_SAME)

static void themselves(void) {
  // `xs.append(xs)`, `xs = xs + xs` with one owner and with two, at every size.
  for (int32_t count = 0; count < 70; count++)
    for (int shared = 0; shared < 2; shared++) {
      Ints xs = Ints_new(0);
      for (int32_t i = 0; i < count; i++) Ints_push(&xs, i);
      Ints other = shared ? Ints_keep(xs) : NULL;
      xs = Ints_concat(xs, xs);
      CHECK(xs->head.count == 2 * (uint32_t)count, "a list and itself");
      for (int32_t i = 0; i < 2 * count; i++) CHECK(xs->at[i] == i % count, "item %d of a list and itself", i);
      if (shared) {
        CHECK(other->head.count == (uint32_t)count, "a shared list changed");
        Ints_drop(other);
      }
      Ints_drop(xs);
      // The same with items that have owners.
      mos_strs words = mos_strs_new(0);
      for (int32_t i = 0; i < count; i++) mos_strs_push(&words, mos_str_of_i64(i));
      mos_strs before = shared ? mos_strs_keep(words) : NULL;
      if (count) mos_strs_push(&words, mos_str_keep(*mos_strs_at(words, 0, 0))); // `words.push(words[0])`: the item is read before the list moves
      words = mos_strs_concat(words, words);
      CHECK(words->head.count == (count ? 2 * (uint32_t)count + 2 : 0), "words");
      for (uint32_t i = 0; i < words->head.count; i++) see_text(words->at[i]);
      if (before) mos_strs_drop(before);
      mos_strs_drop(words);
    }
  // `a[0] = a`, `a.push(a)`, `a[0].push(a)`: what goes in is the value from before.
  Nest a = Nest_new(0);
  Nest_push(&a, (Lists)Nest_new(0));
  CHECK(size_of(a) == 2, "nested lists");
  for (int i = 0; i < 6; i++) {
    uint32_t size = size_of(a), first = size_of((Nest)a->at[0]);
    Nest t1 = Nest_keep(a);
    Nest_set(nest_in(&a, 0), t1);
    CHECK(size_of(a) == size - first + size, "a[0] = a");
    size = size_of(a);
    Nest_push(&a, (Lists)Nest_keep(a));
    CHECK(size_of(a) == 2 * size, "a.push(a)");
    size = size_of(a), t1 = Nest_keep(a);
    Nest_push(nest_in(&a, 0), (Lists)t1);
    CHECK(size_of(a) == 2 * size, "a[0].push(a)");
    Nest closure = Nest_keep((Nest)a->at[0]); // another variable has a level in the middle
    first = size_of(closure), size = size_of(a);
    Nest_push(nest_in(nest_in(&a, 0), 0), (Lists)Nest_new(0));
    CHECK(size_of(a) == size + 1 && size_of(closure) == first, "a[0][0].push([]) while someone else has a[0]");
    Nest_set(nest_in(&a, 0), Nest_new(0)), Nest_set(nest_in(&a, 1), Nest_new(0)); // small again
    Nest_drop(closure);
  }
  Nest_drop(a);
  // `m[k] = m`
  TangleMap m = TangleMap_new(0);
  for (int32_t i = 0; i < 20; i++) {
    TangleMap t1 = TangleMap_keep(m);
    TangleMap_put(&m, i, (Tangle)t1);
    TangleMap last = (TangleMap)*TangleMap_get(m, i);
    CHECK(m->head.count == (uint32_t)i + 1 && last->head.count == (uint32_t)i && !TangleMap_get(last, i), "m[k] = m");
    t1 = TangleMap_keep(m);
    TangleMap_put(&m, i, (Tangle)t1); // for a key that is there
    last = (TangleMap)*TangleMap_get(m, i);
    CHECK(m->head.count == (uint32_t)i + 1 && last->head.count == (uint32_t)i + 1, "m[k] = m again");
  }
  TangleMap_drop(m);
  // Items that aren't there.
  int32_t five = 5;
  mos_str word = mos_str_ascii("w", 1);
  Ints none = (Ints)mos_list_repeat(&five, -1, &mos_plain4), least = (Ints)mos_list_repeat(&five, INT32_MIN, &mos_plain4);
  mos_strs no_words = (mos_strs)mos_list_repeat(&word, 0, &mos_strings);
  CHECK(none->head.count == 0 && least->head.count == 0 && no_words->head.count == 0, "List.filled of less than one");
  Ints_push(&none, 1);
  CHECK(none->at[0] == 1 && least->head.count == 0, "the empty list was changed");
  Ints_drop(none), Ints_drop(least), mos_strs_drop(no_words), mos_str_drop(word);
  STOPS("list.too_long", mos_list_new(UINT32_MAX, 1));
  STOPS("list.too_long", mos_list_new((uint32_t)INT32_MAX + 1, 4));
  report("themselves");
}

// `for x in xs { … }` goes over the value that `xs` had, whatever happens to the variable.
static void while_going_through(void) {
  Ints xs = Ints_new(0);
  for (int32_t i = 0; i < 10; i++) Ints_push(&xs, i);
  int32_t sum = 0;
  Ints t1 = Ints_keep(xs);
  MOS_EACH(int32_t, x, t1) {
    if (*x % 2) Ints_push(&xs, *x * 10);
    else Ints_set(&xs, Ints_new(0));
    sum += *x;
  }
  CHECK(sum == 45 && xs->head.count == 1 && xs->at[0] == 90, "a list that is assigned while it is gone through");
  Ints_drop(t1), Ints_drop(xs);

  Floats m = Floats_new(0), t2;
  for (int i = 0; i < 40; i++) Floats_put(&m, i, i);
  t2 = Floats_keep(m), sum = 0;
  MOS_ENTRIES(Floats, e, t2) {
    int32_t old;
    CHECK(Floats_remove(&m, e->key, &old) && old == e->value, "an entry");
    Floats_put(&m, e->key + 1000, 1);
    sum += e->value;
  }
  CHECK(sum == 780 && m->head.count == 40 && t2->head.count == 40, "a map that is changed while it is gone through");
  Floats_drop(t2), Floats_drop(m);
}

// Text ----------------------------------------------------------------------------------------------------------------

static bool is(mos_str given, const char *want, uint32_t bytes, uint32_t chars) {
  bool same = given->bytes == bytes && given->chars == chars && memcmp(given->text, want, bytes) == 0;
  if (!same) printf("%u bytes, %u characters: \"%.*s\"\n", given->bytes, given->chars, FAKE_TEXT(given));
  mos_str_drop(given);
  return same;
}
static void text(void) {
  // `s = s + s` until it is long, with a zero, and a character of each size.
  static const char start_text[] = "a\0\xC3\xA9\xE2\x82\xAC\xF0\x9F\x98\x80";
  mos_str s = mos_str_utf8(start_text, 11), other = mos_str_keep(s);
  for (int i = 0; i < 12; i++) mos_str_append(&s, s);
  CHECK(s->bytes == 11 * 4096 && s->chars == 5 * 4096, "%u bytes, %u characters", s->bytes, s->chars);
  for (uint32_t i = 0; i < s->bytes; i++) CHECK(s->text[i] == start_text[i % 11], "byte %u", i);
  CHECK(is(mos_str_slice(s, 5 * 4095 + 3, INT32_MAX), "\xE2\x82\xAC\xF0\x9F\x98\x80", 7, 2), "slice");
  mos_str_drop(s);
  s = mos_str_keep(other);
  MOS_EXTEND(&s, MOS_S(s), MOS_C(0), MOS_S(s), MOS_C(0x10FFFF)); // `s += "$s\0$s…"` with two owners, all from before
  CHECK(s->bytes == 11 * 3 + 5 && s->chars == 17 && memcmp(s->text + 22, "\0a\0", 3) == 0, "extending a shared text");
  mos_str zero = mos_str_utf8("", 1), smile = mos_str_of_char(0x1F600);
  CHECK(zero->chars == 1 && !mos_str_is_empty(zero) && !mos_str_eq(zero, MOS_EMPTY) && mos_str_compare(MOS_EMPTY, zero) < 0, "a text of one zero");
  CHECK(mos_str_index_of(other, zero, 0).value == 1 && mos_str_index_of(other, smile, 0).value == 4 && !mos_str_index_of(other, smile, 5).has, "index_of");
  CHECK(is(mos_str_replace(other, zero, smile), "a\xF0\x9F\x98\x80\xC3\xA9\xE2\x82\xAC\xF0\x9F\x98\x80", 14, 5), "replace");
  CHECK(is(mos_str_replace(other, MOS_EMPTY, zero), start_text, 11, 5), "replace of nothing");
  mos_strs parts = mos_str_split(other, zero);
  CHECK(parts->head.count == 2 && parts->at[0]->bytes == 1 && parts->at[1]->chars == 3, "split at a zero");
  CHECK(is(mos_strs_join(parts, zero), start_text, 11, 5), "join");
  mos_strs_drop(parts);
  mos_str shorter = mos_str_utf8(start_text, 1), same = mos_str_utf8(start_text, 11);
  CHECK(!mos_str_eq(shorter, other) && mos_str_eq(same, other) && mos_str_hash(same) == mos_str_hash(other) && mos_str_starts_with(other, shorter), "== with a zero");
  mos_str_drop(shorter), mos_str_drop(same);
  // By code points, which isn't the order of UTF-16.
  mos_str high = mos_str_of_char(0xFFFD);
  CHECK(mos_str_compare(high, smile) < 0 && mos_str_compare(smile, high) > 0, "order of characters");
  mos_str_drop(high), mos_str_drop(zero), mos_str_drop(smile), mos_str_drop(s), mos_str_drop(other);
  CHECK(is(mos_str_slice(MOS_EMPTY, INT32_MIN, INT32_MAX), "", 0, 0) && is(mos_str_slice(MOS_EMPTY, INT32_MAX, INT32_MIN), "", 0, 0), "slice of nothing");
}

// Numbers with more digits than an exponent of 32 bits is used to.
static void long_numbers(void) {
  enum { ZEROS = 1200000 };
  char *t = malloc(ZEROS + 40);
  double x = 0;
  memset(t, '0', ZEROS + 2), t[1] = '.';
  strcpy(t + ZEROS + 2, "15e1200002");
  CHECK(mos_read_f64(t, (uint32_t)strlen(t), &x) && x == 15, "0.000…15e1200002 is %g", x);
  strcpy(t + ZEROS + 2, "15e999999999999999999999999999999");
  CHECK(mos_read_f64(t, (uint32_t)strlen(t), &x) && x == INFINITY, "0.000…15e999999999999999999999999999999 is %g", x);
  t[0] = '7', t[1] = '0';
  strcpy(t + ZEROS + 2, "e-1200001");
  CHECK(mos_read_f64(t, (uint32_t)strlen(t), &x) && x == 7, "7000…e-1200001 is %g", x);
  t[1] = '.', strcpy(t + ZEROS + 2, "1");
  CHECK(mos_read_f64(t, (uint32_t)strlen(t), &x) && x == 7, "7.000…1 is %g", x);
  free(t);
}

// Deep values ---------------------------------------------------------------------------------------------------------
// Each is a chain in which every link is the only owner of the next. Dropping must not need a piece of the stack for each.

enum { LINKS = 300000 };
MOS_FN0(Undo, int32_t)
typedef struct { struct Undo_data fn; Undo before; } undo_closure;
static int32_t undo_call(const struct Undo_data *fn) { return ((const undo_closure *)fn)->before != NULL; }
static void undo_drop(void *fn) { if (((undo_closure *)fn)->before) Undo_drop(((undo_closure *)fn)->before); }

typedef struct Chain { int32_t number; struct Chain_box_data *next; } Chain; // enum with an indirect case
static void Chain_keep(const Chain *x);
static void Chain_drop(Chain *x);
MOS_BOX(Chain_box, Chain)
static void Chain_keep(const Chain *x) { if (x->next) mos_keep(x->next); }
static void Chain_drop(Chain *x) { if (x->next) Chain_box_drop(x->next); }

typedef struct Holder { mos_frame frame; Undo fn; mos_view view; } Holder; // a frame with a function that has a frame …
typedef struct { struct Undo_data fn; Holder *of; } holder_closure;
static void Holder_drop(mos_frame *f) {
  if (((Holder *)f)->fn) Undo_drop(((Holder *)f)->fn);
  if (((Holder *)f)->view.kind) mos_view_drop(((Holder *)f)->view);
}
static void holder_closure_drop(void *fn) { mos_frame_drop(&((holder_closure *)fn)->of->frame); }
static mos_frame *no_show(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) { return MOS_UNUSED(of), MOS_UNUSED(up), MOS_UNUSED(pos), MOS_UNUSED(parent), MOS_UNUSED(before), NULL; }

static void deep(void) {
  Nest list = Nest_new(0);
  TangleMap map = TangleMap_new(0);
  Chain chain = {0};
  Undo undo = NULL;
  static const mos_fn_kind undo_kind = {sizeof(undo_closure), undo_drop, NULL MOS_FN_MARK(NULL)}, holder_fn = {sizeof(holder_closure), holder_closure_drop, NULL MOS_FN_MARK(NULL)};
  static const mos_kind holder_kind = {.name = "Holder", .size = sizeof(Holder), .drop = Holder_drop};
  static const mos_view_kind holder_view = {mos_view_free, no_show, mos_view_same, NULL};
  Holder *frame = mos_frame_new(&holder_kind, 0, NULL, 0, 0), *shown = mos_frame_new(&holder_kind, 0, NULL, 0, 0);
  for (int32_t i = 0; i < LINKS; i++) {
    Nest outer = Nest_new(1);
    Nest_push(&outer, (Lists)list), list = outer;
    TangleMap around = TangleMap_new(1);
    TangleMap_put(&around, i, (Tangle)map), map = around;
    chain = (Chain){i, Chain_box_new(&chain)};
    undo_closure u = {{MOS_FN_OWNED(&undo_kind), undo_call}, undo};
    undo = mos_fn_new(&u.fn.head);
    holder_closure h = {{MOS_FN_OWNED(&holder_fn), undo_call}, frame};
    frame = mos_frame_new(&holder_kind, 0, NULL, 0, 0), frame->fn = mos_fn_new(&h.fn.head);
    mos_view view = {&holder_view, shown};
    shown = mos_frame_new(&holder_kind, 0, NULL, 0, 0), shown->view = view;
  }
  Nest_drop(list), TangleMap_drop(map), Chain_drop(&chain), Undo_drop(undo), mos_frame_drop(&frame->frame), mos_frame_drop(&shown->frame);
  NO_BLOCKS_LEFT();
}

// Calls that wait for each other: each level goes one deeper after a wait, so that the stack is never used for more than one. `defer` counts the levels.
typedef struct Level { mos_task task; int32_t result, depth, below; } Level;
static int32_t deepest, levels_ended, levels_cancelled;
static bool Level_run(mos_task *task);
static void Level_cancel(mos_task *task) {
  CHECK(((Level *)task)->depth == deepest - 1 - levels_cancelled, "level %d is cancelled after %d others", (int)((Level *)task)->depth, (int)levels_cancelled);
  levels_cancelled++;
}
static const mos_task_kind Level_kind = {sizeof(Level), offsetof(Level, result), sizeof(int32_t), Level_run, Level_cancel, NULL};
static mos_task *Level_new(int32_t depth, int32_t *out) {
  Level f = {.task = {.kind = &Level_kind}, .depth = depth};
  if (depth >= deepest) deepest = depth + 1;
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}
static bool Level_run(mos_task *task) {
  Level *f = (Level *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(0));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      if (f->depth < LINKS) {
        mos_wait_start(task, 2);
        mos_wait_for(task, 0, offsetof(Level, below), Level_new(f->depth + 1, &f->below));
        if (task->waiting) return false;
      }
      MOS_FALLTHROUGH;
    case 2: f->result = f->below + 1, levels_ended++;
  }
  return true;
}
static void deep_calls(void) {
  static const mos_kind kind = {.size = sizeof(mos_inst)};
  for (int cancel = 0; cancel < 2; cancel++) {
    mos_inst *owner = mos_frame_new(&kind, MOS_FRAME_INST, NULL, 0, 0);
    int32_t ignored;
    deepest = levels_ended = levels_cancelled = 0;
    mos_task_own(owner, Level_new(0, &ignored));
    for (int32_t i = 0; i < LINKS + !cancel; i++) mos_wake(0);
    CHECK(deepest == LINKS + 1 && levels_ended == (cancel ? 0 : LINKS + 1), "%d levels, and %d ended", (int)deepest, (int)levels_ended);
    mos_frame_remove(&owner->frame, false);
    mos_end_removed();
    CHECK(levels_cancelled == (cancel ? LINKS + 1 : 0), "%d levels were cancelled", (int)levels_cancelled);
  }
  mos_end();
  NO_BLOCKS_LEFT();
}

int main(void) {
  start();
  whole_numbers();
  conversions();
  not_numbers();
  keys();
  themselves();
  while_going_through();
  text();
  long_numbers();
  deep();
  deep_calls();
  NO_BLOCKS_LEFT();
  return 0;
}
