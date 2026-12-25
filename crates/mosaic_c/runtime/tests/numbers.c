// Numbers and their text. Where the C library is known to be exact, results are compared with it.
#include <math.h>

#include "test.h"

#if defined(__GLIBC__)
#define EXACT_LIBRARY 1
#endif

static double from_bits(uint64_t bits) {
  double x;
  memcpy(&x, &bits, 8);
  return x;
}
static uint64_t to_bits(double x) {
  uint64_t bits;
  memcpy(&bits, &x, 8);
  return bits;
}

static void shows(double x, const char *expected) {
  char text[MOS_NUMBER_ROOM + 1];
  text[mos_write_f64(text, x)] = 0;
  CHECK(strcmp(text, expected) == 0, "%s instead of %s", text, expected);
}
static void shows32(float x, const char *expected) {
  char text[MOS_NUMBER_ROOM + 1];
  text[mos_write_f32(text, x)] = 0;
  CHECK(strcmp(text, expected) == 0, "%s instead of %s", text, expected);
}
static void reads(const char *text, double expected) {
  double x = 0;
  CHECK(mos_read_f64(text, (uint32_t)strlen(text), &x), "%s isn't read", text);
  CHECK(to_bits(x) == to_bits(expected), "%s is read as %.17g instead of %.17g", text, x, expected);
}
static void refuses(const char *text) {
  double x;
  CHECK(!mos_read_f64(text, (uint32_t)strlen(text), &x), "\"%s\" is read", text);
}
static void fixed(double x, int decimals, const char *expected) {
  mos_str s = mos_str_fixed(x, decimals, 0);
  CHECK(s->bytes == strlen(expected) && memcmp(s->text, expected, s->bytes) == 0, "%.*s instead of %s", (int)s->bytes, s->text, expected);
  mos_str_drop(s);
}

// The text must read back, be as short as possible, and be the nearest of that length.
static void round_trip(double x) {
  char text[MOS_NUMBER_ROOM + 1];
  uint32_t n = mos_write_f64(text, x);
  text[n] = 0;
  see(text, n);
  double back = 0;
  CHECK(mos_read_f64(text, n, &back), "%s isn't read", text);
  CHECK(to_bits(back) == to_bits(x) || x == 0, "%s reads back as %.17g instead of %.17g", text, back, x);
#if EXACT_LIBRARY
  CHECK(strtod(text, NULL) == x, "%s is not %.17g", text, x);
  int digits = 0;
  bool leading = true;
  for (const char *p = text; *p && *p != 'e'; p++) {
    if (*p >= '1' && *p <= '9') leading = false;
    if (*p >= '0' && *p <= '9' && !leading) digits++;
  }
  // Zeros at the end of a whole number are places, not digits.
  if (!strchr(text, '.') && !strchr(text, 'e'))
    for (const char *p = text + n - 1; p > text && *p == '0'; p--) digits--;
  char library[64];
  if (digits > 1) {
    snprintf(library, sizeof library, "%.*e", digits - 2, x);
    CHECK(strtod(library, NULL) != x, "%s is longer than %s", text, library);
  }
  snprintf(library, sizeof library, "%.*e", digits ? digits - 1 : 0, x);
  if (strtod(library, NULL) == x) {
    char ours[64];
    snprintf(ours, sizeof ours, "%.*e", digits ? digits - 1 : 0, strtod(text, NULL));
    CHECK(strcmp(ours, library) == 0, "%s is not the nearest: %s", text, library);
  }
#endif
}

static void read_like_library(const char *text) {
  double x = 0;
  CHECK(mos_read_f64(text, (uint32_t)strlen(text), &x), "%s isn't read", text);
  see_number(to_bits(x));
#if EXACT_LIBRARY
  double y = strtod(text, NULL);
  CHECK(to_bits(x) == to_bits(y), "%s is read as %.17g instead of %.17g", text, x, y);
#endif
}

static void fixed_like_library(double x, int decimals) {
  mos_str s = mos_str_fixed(x, decimals, 0);
  see_text(s);
#if EXACT_LIBRARY
  char text[512], more[1600];
  snprintf(text, sizeof text, "%.*f", decimals, x);
  // The library rounds halves to even: those are the values that end exactly after a 5.
  int n = snprintf(more, sizeof more, "%.1080f", x);
  char *rest = strchr(more, '.') + 1 + decimals;
  bool half = *rest == '5';
  for (const char *p = rest + 1; p < more + n; p++) half &= *p == '0';
  bool zero = true;
  for (const char *p = text; *p; p++) zero &= *p == '0' || *p == '.' || *p == '-';
  const char *expected = zero && *text == '-' ? text + 1 : text;
  if (!half) CHECK(s->bytes == strlen(expected) && memcmp(s->text, expected, s->bytes) == 0, "%.*s instead of %s", (int)s->bytes, s->text, expected);
#endif
  mos_str_drop(s);
}

static int64_t random_i64(void) {
  uint64_t x = random_u64();
  x >>= below(64);
  return (int64_t)(below(2) ? x : 0 - x);
}

static void checked(void) {
  // Every operation on 8 bits against 64-bit arithmetic, except where it stops.
  for (int a = -128; a < 128; a++)
    for (int b = -128; b < 128; b++) {
      if (a + b >= -128 && a + b < 128) CHECK(mos_add_i8((int8_t)a, (int8_t)b, 0) == a + b, "%d + %d", a, b);
      if (a - b >= -128 && a - b < 128) CHECK(mos_sub_i8((int8_t)a, (int8_t)b, 0) == a - b, "%d - %d", a, b);
      if (a * b >= -128 && a * b < 128) CHECK(mos_mul_i8((int8_t)a, (int8_t)b, 0) == a * b, "%d * %d", a, b);
      if (b && a / b < 128) CHECK(mos_div_i8((int8_t)a, (int8_t)b, 0) == a / b, "%d / %d", a, b);
      if (b) CHECK(mos_rem_i8((int8_t)a, (int8_t)b, 0) == a % b, "%d %% %d", a, b);
      if (b >= 0 && b < 8) {
        CHECK(mos_shl_i8((int8_t)a, b, 0) == (int8_t)(uint8_t)((unsigned)a << b), "%d << %d", a, b);
        CHECK(mos_shr_i8((int8_t)a, b, 0) == (a >= 0 ? a >> b : -((-a - 1) >> b) - 1), "%d >> %d", a, b);
      }
    }
  for (int i = 0; i < 200000; i++) {
    int64_t a = random_i64(), b = random_i64();
    int32_t x = (int32_t)a, y = (int32_t)b;
    if ((int64_t)x + y == (int32_t)((int64_t)x + y)) see_number((uint64_t)mos_add_i32(x, y, 0));
    if ((int64_t)x * y == (int32_t)((int64_t)x * y)) see_number((uint64_t)mos_mul_i32(x, y, 0));
    a >>= 33, b >>= 33;
    CHECK(mos_mul_i64(a, b, 0) == a * b, "64-bit product");
    CHECK(mos_add_i64(a, b, 0) == a + b && mos_sub_i64(a, b, 0) == a - b, "64-bit sum");
    see_number((uint64_t)mos_wrapping_mul_i32(x, y)), see_number((uint64_t)mos_saturating_add_i32(x, y)), see_number((uint64_t)mos_saturating_sub_i32(x, y));
  }
  CHECK(mos_mul_i64(INT64_MIN, 1, 0) == INT64_MIN && mos_mul_i64(-1, INT64_MAX, 0) == -INT64_MAX && mos_rem_i64(INT64_MIN, -1, 0) == 0, "limits");
  CHECK(mos_mul_i64(INT64_MIN / 2, 2, 0) == INT64_MIN && mos_mul_i64(0, INT64_MIN, 0) == 0, "limits");
  report("checked arithmetic");
}

static void conversions(void) {
  CHECK(mos_round(0.49999999999999994, 0) == 0 && mos_round(0.5, 0) == 1 && mos_round(-0.5, 0) == -1 && mos_round(2.5, 0) == 3, "round");
  CHECK(mos_round(-2.5, 0) == -3 && mos_round(2147483647.4999, 0) == INT32_MAX && mos_round(-2147483648.4999, 0) == INT32_MIN, "round");
  CHECK(mos_floor_i32(-0.5, 0) == -1 && mos_floor_i32(-2147483648.0, 0) == INT32_MIN && mos_floor_i32(2147483647.9, 0) == INT32_MAX, "floor");
  CHECK(mos_ceil(-0.5, 0) == 0 && mos_ceil(-2147483648.9, 0) == INT32_MIN && mos_ceil(2147483646.1, 0) == INT32_MAX, "ceil");
  CHECK(mos_truncate(-2147483648.9, 0) == INT32_MIN && mos_truncate(-1.9, 0) == -1 && mos_truncate(1.9, 0) == 1, "truncate");
  CHECK(mos_i32_from(-0.0).has && !mos_i32_from(0.5).has && !mos_i32_from(NAN).has && !mos_i32_from(2147483648.0).has, "int.from");
  for (int i = 0; i < 100000; i++) {
    double x = ((double)(random_u64() >> 11) / 9007199254740992.0 - 0.5) * (i % 2 ? 4294967294.0 : 20);
    CHECK(mos_round(x, 0) == round(x) && mos_floor_i32(x, 0) == floor(x) && mos_ceil(x, 0) == ceil(x) && mos_truncate(x, 0) == trunc(x), "%.17g", x);
  }
  CHECK(mos_bytes_scale(3, 0.5, false, 0) == 2 && mos_bytes_scale(-3, 0.5, false, 0) == -2 && mos_bytes_scale(1024, 3, true, 0) == 341, "bytes");
  CHECK(mos_bytes_scale(9007199254740993, 1, false, 0) == 9007199254740992, "bytes");
}

int main(void) {
  checked();
  conversions();

  shows(0, "0"), shows(-0.0, "0"), shows(1, "1"), shows(-1, "-1"), shows(0.1, "0.1"), shows(1e21, "1e+21"), shows(1e20, "100000000000000000000");
  shows(123456789012345680000.0, "123456789012345680000"), shows(1e-6, "0.000001"), shows(1e-7, "1e-7"), shows(1.5e-7, "1.5e-7");
  shows(5e-324, "5e-324"), shows(1.7976931348623157e308, "1.7976931348623157e+308"), shows(NAN, "NaN"), shows(INFINITY, "Infinity");
  shows(-INFINITY, "-Infinity"), shows(0.1 + 0.2, "0.30000000000000004"), shows(2e-44, "2e-44"), shows(9007199254740993.0, "9007199254740992");
  shows(4.35, "4.35"), shows(1e15, "1000000000000000"), shows(1.2345678901234567e19, "12345678901234567000"), shows(2.2250738585072014e-308, "2.2250738585072014e-308");
  shows((double)0.1f, "0.10000000149011612"), shows(9.5367431640625e-7, "9.5367431640625e-7");

  reads("0", 0), reads("-0", -0.0), reads("+1.5", 1.5), reads("1e3", 1000), reads("1E-3", 0.001), reads("1e999", INFINITY), reads("-1e999", -INFINITY);
  reads("1e-999", 0), reads("00001", 1), reads("9007199254740993", 9007199254740992.0), reads("9007199254740993.00000000000000000000000001", 9007199254740994.0);
  reads("2.4703282292062327e-324", 0), reads("2.4703282292062328e-324", 5e-324), reads("1.7976931348623159e308", INFINITY);
  reads("0.000000000000000000000000000000000000000000000000000000000000000000000000000001e78", 1), reads("1.7976931348623158e308", 1.7976931348623157e308);
  reads("2.2250738585072011e-308", 2.225073858507201e-308), reads("0e99999999999", 0), reads("1e-99999999999", 0), reads("1e99999999999", INFINITY);
  reads("5.", 5), reads(".5", 0.5), reads("-.5", -0.5), reads("5.e2", 500), reads("+.0", 0), reads("0.", 0);
  shows32(0.1f, "0.1"), shows32(-37.77778f, "-37.77778"), shows32(123456790.0f, "123456790"), shows32(1e10f, "10000000000");
  shows32(3.4028235e38f, "3.4028235e+38"), shows32(1.17549435e-38f, "1.1754944e-38"), shows32(1e-45f, "1e-45"), shows32(-0.0f, "0");
  shows32(2097152.25f, "2097152.2"), shows32(2097152.75f, "2097152.8"), shows32(9.223372e18f, "9223372000000000000"), shows32(-INFINITY, "-Infinity");
  refuses(""), refuses("-"), refuses("."), refuses("-."), refuses(".e1"), refuses("1e"), refuses("1e+"), refuses(" 1"), refuses("1 "), refuses("0x1"), refuses("nan"), refuses("--1");

  fixed(0.5, 0, "1"), fixed(1.5, 0, "2"), fixed(2.5, 0, "3"), fixed(-2.5, 0, "-3"), fixed(-0.4, 0, "0"), fixed(1.005, 2, "1.00"), fixed(0.125, 2, "0.13");
  fixed(1234.5678, 2, "1234.57"), fixed(0, 3, "0.000"), fixed(-0.0001, 2, "0.00"), fixed(9.995, 2, "9.99"), fixed(0.05, 1, "0.1"), fixed(9.96, 1, "10.0");
  fixed(NAN, 2, "NaN"), fixed(-INFINITY, 2, "-Infinity"), fixed(1e21, 2, "1000000000000000000000.00"), fixed(5e-324, 2, "0.00"), fixed(123, 0, "123");

  char text[1200];
  // Around every power of two and ten, where the neighbors are at different distances.
  for (int e = 0; e < 2047; e++)
    for (int d = -2; d <= 2; d++) {
      uint64_t bits = ((uint64_t)e << 52) + (uint64_t)(int64_t)d;
      if (bits >> 63 || bits == 0) continue;
      round_trip(from_bits(bits));
    }
  for (int e = -330; e < 312; e++)
    for (int d = 1; d < 100; d++) {
      snprintf(text, sizeof text, "%de%d", d, e);
      read_like_library(text);
    }
  report("powers");
  for (int i = 0; i < 100000; i++) {
    double x = from_bits(random_u64());
    if (x - x == 0) round_trip(x);
    round_trip((double)(random_u64() >> 11) / 9007199254740992.0);
    round_trip((double)below(100000000) / 1000);
  }
  report("shortest digits");
  for (int i = 0; i < 200000; i++) {
    unsigned a = below(1000), b = below(1000000000), c = below(100000), d = below(1000000000);
    snprintf(text, sizeof text, "%u%09u%u.%ue%d", a, b, c, d, (int)below(640) - 330);
    read_like_library(text);
  }
  report("read digits");
#if EXACT_LIBRARY
  // The exact middle between two floats, with and without something behind it.
  for (int i = 0; i < 20000; i++) {
    double x = from_bits(random_u64() >> 1), y;
    if (!(x < 1e300)) continue;
    y = nextafter(x, INFINITY);
    long double middle = ((long double)x + (long double)y) / 2;
    if (sizeof(long double) <= 8) break;
    snprintf(text, sizeof text, "%.1100Le", middle);
    char *e = strchr(text, 'e');
    char exponent[16];
    strcpy(exponent, e);
    read_like_library(text);
    e[-1] = '1', strcpy(e, exponent);
    read_like_library(text);
  }
#endif
  seen = UINT64_C(0xcbf29ce484222325), random_state = 2;
  for (int i = 0; i < 20000; i++) {
    double x = from_bits(random_u64()), y = (double)(random_u64() >> 11) / 9007199254740992.0 - 0.5, z = (double)below(100000) / 8;
    y *= (double)(1 << below(30));
    if (x - x == 0) fixed_like_library(x, (int)below(101));
    fixed_like_library(y, (int)below(12));
    fixed_like_library(z, (int)below(4));
  }
  report("fixed decimals");
  for (int i = 0; i < 100000; i++) {
    int64_t x = random_i64(), back = 0;
    uint32_t n = mos_write_i64(text, x);
    text[n] = 0;
    char library[32];
    snprintf(library, sizeof library, "%lld", (long long)x);
    CHECK(strcmp(text, library) == 0, "%s instead of %s", text, library);
    see(text, n);
    CHECK(mos_read_i64(text, n, INT64_MIN, INT64_MAX, &back) && back == x, "%s isn't read back", text);
    int64_t least = -(int64_t)below(1000);
    int64_t greatest = below(1000);
    CHECK(mos_read_i64(text, n, least, greatest, &back) == (x >= least && x <= greatest), "%s in a range", text);
  }
  report("whole numbers");
  // For comparison with JavaScript by the script that runs the tests.
  if (getenv("PRINT_NUMBERS") != NULL)
    for (int i = 0; i < 100000; i++) {
      double x = from_bits(random_u64());
      if (x - x != 0) continue;
      if (i % 2) x = (double)below(1000000000), x /= (double)(1 + below(100000));
      text[mos_write_f64(text, x)] = 0;
      printf("%016llx %s\n", (unsigned long long)to_bits(x), text);
    }
  NO_BLOCKS_LEFT();
  return 0;
}
