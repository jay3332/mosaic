// Text of numbers and numbers in text, with the same results on every target: only integer arithmetic is used.
#include "mosaic/num.h"
#include "mosaic/str.h"

// Wide arithmetic ----------------------------------------------------------------------------------------------------

typedef struct {
  uint64_t high, low;
} wide;

static wide multiply(uint64_t a, uint64_t b) {
#if defined(__SIZEOF_INT128__) && !defined(__wasm__) && !defined(MOS_NO_BUILTINS)
  unsigned __int128 p = (unsigned __int128)a * b;
  return (wide){(uint64_t)(p >> 64), (uint64_t)p};
#else
  uint64_t a0 = (uint32_t)a, a1 = a >> 32, b0 = (uint32_t)b, b1 = b >> 32;
  uint64_t low = a0 * b0, x = a0 * b1 + (low >> 32), y = a1 * b0 + (uint32_t)x;
  return (wide){a1 * b1 + (x >> 32) + (y >> 32), y << 32 | (uint32_t)low};
#endif
}

static int leading_zeros(uint64_t x) {
#if defined(MOS_BUILTINS)
  return __builtin_clzll(x);
#else
  int n = 0;
  for (int by = 32; by; by >>= 1)
    if (!(x >> (64 - by))) n += by, x <<= by;
  return n;
#endif
}

// 10^k for every 27th k from -292, as 128 bits. tools/powers.py makes this and checks what is made from it.
static const wide powers[] = {
    {UINT64_C(0xFF77B1FCBEBCDC4F), UINT64_C(0x25E8E89C13BB0F7B)},
    {UINT64_C(0xCE5D73FF402D98E3), UINT64_C(0xFB0A3D212DC81290)},
    {UINT64_C(0xA6B34AD8C9DFC06F), UINT64_C(0xF42FAA48C0EA481F)},
    {UINT64_C(0x86A8D39EF77164BC), UINT64_C(0xAE5DFF9C02033198)},
    {UINT64_C(0xD98DDAEE19068C76), UINT64_C(0x3BADD624DD9B0958)},
    {UINT64_C(0xAFBD2350644EEACF), UINT64_C(0xE5D1929EF90898FB)},
    {UINT64_C(0x8DF5EFABC5979C8F), UINT64_C(0xCA8D3FFA1EF463C2)},
    {UINT64_C(0xE55990879DDCAABD), UINT64_C(0xCC420A6A101D0516)},
    {UINT64_C(0xB94470938FA89BCE), UINT64_C(0xF808E40E8D5B3E6A)},
    {UINT64_C(0x95A8637627989AAD), UINT64_C(0xDDE7001379A44AA9)},
    {UINT64_C(0xF1C90080BAF72CB1), UINT64_C(0x5324C68B12DD6339)},
    {UINT64_C(0xC350000000000000), UINT64_C(0x0000000000000000)},
    {UINT64_C(0x9DC5ADA82B70B59D), UINT64_C(0xF020000000000000)},
    {UINT64_C(0xFEE50B7025C36A08), UINT64_C(0x02F236D04753D5B5)},
    {UINT64_C(0xCDE6FD5E09ABCF26), UINT64_C(0xED4C0226B55E6F87)},
    {UINT64_C(0xA6539930BF6BFF45), UINT64_C(0x84DB8346B786151D)},
    {UINT64_C(0x865B86925B9BC5C2), UINT64_C(0x0B8A2392BA45A9B3)},
    {UINT64_C(0xD910F7FF28069DA4), UINT64_C(0x1B2BA1518094DA05)},
    {UINT64_C(0xAF58416654A6BABB), UINT64_C(0x387AC8D1970027B3)},
    {UINT64_C(0x8DA471A9DE737E24), UINT64_C(0x5CEAECFED289E5D3)},
    {UINT64_C(0xE4D5E82392A40515), UINT64_C(0x0FABAF3FEAA5334B)},
    {UINT64_C(0xB8DA1662E7B00A17), UINT64_C(0x3D6A751F3B936244)},
    {UINT64_C(0x95527A5202DF0CCB), UINT64_C(0x0F37801E0C43EBC9)},
};

static int log2_of_power(int k) { return (k * 1741647) >> 19; } // floor(log2(10^k))

// 10^k scaled to 128 bits, for k from -292 to 324: above the true value by less than 4 units, or exact.
static wide power_of_ten(int k) {
  int index = (k + 292) / 27, rest = (k + 292) % 27;
  wide base = powers[index];
  if (rest == 0) return base;
  uint64_t five = 1;
  for (uint64_t square = 5; rest; rest >>= 1, square *= square)
    if (rest & 1) five *= square;
  wide high = multiply(base.high, five), low = multiply(base.low, five);
  high.low += low.high;
  high.high += high.low < low.high;
  int by = leading_zeros(high.high);
  // The top word of the product is never empty, because `five` has at least 3 bits and `base` has all 128, but it can be small.
  wide r = {high.high << by | (by ? high.low >> (64 - by) : 0), high.low << by | (by ? low.low >> (64 - by) : 0)};
  r.low += 1;
  r.high += r.low == 0;
  return r;
}

// Shortest digits ----------------------------------------------------------------------------------------------------

typedef struct {
  uint64_t digits; // without zeros at the end
  int exponent;    // of ten, for the last digit
} decimal;

static uint64_t scale_to_odd(wide power, uint64_t x) {
  wide low = multiply(power.low, x), high = multiply(power.high, x);
  high.low += low.high;
  high.high += high.low < low.high;
  return high.high | (high.low > 1);
}

// Raffaello Giulietti's Schubfach: the shortest digits between the neighbors of a positive number, and of those the nearest.
// It has `places` bits after the point, and the exponent of the last one of them is `least` for the smallest numbers.
static decimal shortest(uint64_t bits, int places, int least) {
  uint64_t fraction = bits & ((UINT64_C(1) << places) - 1);
  int exponent = (int)(bits >> places);
  uint64_t c = exponent ? fraction | UINT64_C(1) << places : fraction;
  int q = (exponent ? exponent : 1) - 1 + least;
  bool even = c % 2 == 0, closer_below = fraction == 0 && exponent > 1;
  // floor(log10(2^q)), or of ¾ of that when the lower neighbor is closer.
  int k = (q * 1262611 - (closer_below ? 524031 : 0)) >> 22;
  int h = q + log2_of_power(-k) + 1;
  wide power = power_of_ten(-k);
  uint64_t low = scale_to_odd(power, (4 * c - 2 + closer_below) << h) + !even;
  uint64_t value = scale_to_odd(power, (4 * c) << h);
  uint64_t high = scale_to_odd(power, (4 * c + 2) << h) - !even;
  decimal r;
  uint64_t s = value / 4, tens = s / 10;
  bool below = low <= 40 * tens, above = 40 * tens + 40 <= high;
  if (s >= 10 && below != above) {
    r = (decimal){tens + above, k + 1};
  } else {
    below = low <= 4 * s, above = 4 * s + 4 <= high;
    if (below != above) {
      r = (decimal){s + above, k};
    } else {
      uint64_t middle = 4 * s + 2;
      r = (decimal){s + (value > middle || (value == middle && s % 2)), k};
    }
  }
  while (r.digits % 10 == 0) r.digits /= 10, r.exponent++;
  return r;
}

// Writing ------------------------------------------------------------------------------------------------------------

uint32_t mos_write_u64(char *out, uint64_t x) {
  char room[20];
  int at = 20;
  while (x > UINT32_MAX) { // 32-bit processors divide 64 bits slowly
    uint64_t rest = x / 1000000000;
    uint32_t part = (uint32_t)(x - rest * 1000000000);
    for (int i = 0; i < 9; i++, part /= 10) room[--at] = (char)('0' + part % 10);
    x = rest;
  }
  for (uint32_t y = (uint32_t)x; y || at == 20; y /= 10) room[--at] = (char)('0' + y % 10);
  memcpy(out, room + at, (size_t)(20 - at));
  return (uint32_t)(20 - at);
}

uint32_t mos_write_i64(char *out, int64_t x) {
  if (x >= 0) return mos_write_u64(out, (uint64_t)x);
  *out = '-';
  return 1 + mos_write_u64(out + 1, 0 - (uint64_t)x);
}

static uint32_t zeros(char *out, int count) {
  if (count > 0) memset(out, '0', (size_t)count);
  return count > 0 ? (uint32_t)count : 0;
}

// Places digits by the rules of JavaScript: an exponent only below 1e-6 and from 1e21.
static uint32_t place(char *out, decimal d) {
  char digits[20];
  int count = (int)mos_write_u64(digits, d.digits), point = count + d.exponent;
  char *start = out;
  if (point > 0 && point <= 21) {
    int whole = count < point ? count : point;
    memcpy(out, digits, (size_t)whole), out += whole;
    out += zeros(out, point - count);
    if (count > point) {
      *out++ = '.';
      memcpy(out, digits + point, (size_t)(count - point)), out += count - point;
    }
  } else if (point <= 0 && point > -6) {
    *out++ = '0', *out++ = '.';
    out += zeros(out, -point);
    memcpy(out, digits, (size_t)count), out += count;
  } else {
    *out++ = digits[0];
    if (count > 1) {
      *out++ = '.';
      memcpy(out, digits + 1, (size_t)(count - 1)), out += count - 1;
    }
    *out++ = 'e';
    *out++ = point > 0 ? '+' : '-';
    out += mos_write_u64(out, (uint64_t)(point > 0 ? point - 1 : 1 - point));
  }
  return (uint32_t)(out - start);
}

static uint64_t bits_of(double x) {
  uint64_t bits;
  memcpy(&bits, &x, sizeof bits);
  return bits;
}

static uint32_t odd_number(char *out, double x) {
  const char *text = x != x ? "NaN" : x > 0 ? "Infinity" : "-Infinity";
  uint32_t bytes = (uint32_t)strlen(text);
  memcpy(out, text, bytes);
  return bytes;
}

static uint32_t write_scaled(char *out, double x, int by) {
  uint64_t bits = bits_of(x);
  bool negative = bits >> 63;
  if (negative) *out++ = '-';
  decimal d = shortest(bits << 1 >> 1, 52, -1074);
  d.exponent += by;
  return negative + place(out, d);
}

uint32_t mos_write_f64(char *out, double x) {
  if (x > -1e15 && x < 1e15 && (double)(int64_t)x == x) return mos_write_i64(out, (int64_t)x);
  if (!(x - x == 0)) return odd_number(out, x);
  return write_scaled(out, x, 0);
}

uint32_t mos_write_f32(char *out, float x) {
  if (x > -16777216 && x < 16777216 && (float)(int32_t)x == x) return mos_write_i64(out, (int32_t)x);
  if (!(x - x == 0)) return odd_number(out, x);
  uint32_t bits;
  memcpy(&bits, &x, sizeof bits);
  bool negative = bits >> 31;
  if (negative) *out++ = '-';
  return negative + place(out, shortest(bits << 1 >> 1, 23, -149));
}

uint32_t mos_write_percent(char *out, double x) {
  uint32_t n = x == 0 ? mos_write_u64(out, 0) : x - x == 0 ? write_scaled(out, x, 2) : odd_number(out, x);
  out[n] = '%';
  return n + 1;
}

// Large integers -----------------------------------------------------------------------------------------------------

enum { BIG_WORDS = 124 };
typedef struct {
  int count; // words in use; the last isn't 0
  uint32_t words[BIG_WORDS];
} big;

static void big_set(big *b, uint64_t x) {
  b->words[0] = (uint32_t)x;
  b->words[1] = (uint32_t)(x >> 32);
  b->count = x >> 32 ? 2 : x ? 1 : 0;
}

static void big_multiply_add(big *b, uint32_t by, uint32_t plus) {
  uint64_t carry = plus;
  for (int i = 0; i < b->count; i++) {
    carry += (uint64_t)b->words[i] * by;
    b->words[i] = (uint32_t)carry;
    carry >>= 32;
  }
  if (carry) b->words[b->count++] = (uint32_t)carry;
}

static void big_times_ten(big *b, int power) {
  for (; power >= 9; power -= 9) big_multiply_add(b, 1000000000, 0);
  uint32_t rest = 1;
  while (power-- > 0) rest *= 10;
  big_multiply_add(b, rest, 0);
}

static void big_shift_up(big *b, int by) {
  int words = by / 32, bits = by % 32;
  if (b->count == 0) return;
  b->words[b->count] = 0;
  for (int i = b->count; i >= 0; i--) {
    uint32_t low = i > 0 && bits ? b->words[i - 1] >> (32 - bits) : 0;
    b->words[i + words] = b->words[i] << bits | low;
  }
  memset(b->words, 0, (size_t)words * 4);
  b->count += words + 1;
  while (b->count && b->words[b->count - 1] == 0) b->count--;
}

// Gives whether the last bit shifted out was set.
static bool big_shift_down(big *b, int by) {
  int words = (by - 1) / 32, bits = (by - 1) % 32;
  bool last = words < b->count && b->words[words] >> bits & 1;
  words = by / 32, bits = by % 32;
  for (int i = words; i < b->count; i++) {
    uint32_t high = i + 1 < b->count && bits ? b->words[i + 1] << (32 - bits) : 0;
    b->words[i - words] = b->words[i] >> bits | high;
  }
  b->count = b->count > words ? b->count - words : 0;
  while (b->count && b->words[b->count - 1] == 0) b->count--;
  return last;
}

static int big_compare(const big *a, const big *b) {
  if (a->count != b->count) return a->count < b->count ? -1 : 1;
  for (int i = a->count; i-- > 0;)
    if (a->words[i] != b->words[i]) return a->words[i] < b->words[i] ? -1 : 1;
  return 0;
}

static void big_subtract(big *a, const big *b) {
  int64_t carry = 0;
  for (int i = 0; i < a->count; i++) {
    carry += (int64_t)a->words[i] - (i < b->count ? b->words[i] : 0);
    a->words[i] = (uint32_t)carry;
    carry >>= 32;
  }
  while (a->count && a->words[a->count - 1] == 0) a->count--;
}

static int big_bits(const big *b) {
  return b->count ? b->count * 32 - (leading_zeros(b->words[b->count - 1]) - 32) : 0;
}

// Exactly `decimals` decimals ----------------------------------------------------------------------------------------

mos_str mos_str_fixed(double x, int32_t decimals, mos_at at) {
  if (decimals < 0 || decimals > 100) mos_stop_text("float.digits", "fixed() takes 0 to 100 digits", at);
  char text[416]; // 309 digits, a sign, a point and 100 decimals
  if (!(x - x == 0)) return mos_str_ascii(text, odd_number(text, x));
  uint64_t bits = bits_of(x);
  int exponent = (int)(bits >> 52 & 2047);
  uint64_t mantissa = (bits & ((UINT64_C(1) << 52) - 1)) | (uint64_t)(exponent != 0) << 52;
  exponent = (exponent ? exponent : 1) - 1075;
  big b;
  big_set(&b, mantissa);
  if (exponent >= 0) {
    big_shift_up(&b, exponent);
    big_times_ten(&b, decimals);
  } else {
    big_times_ten(&b, decimals);
    // Half a unit is the last bit shifted out: halves go up.
    if (big_shift_down(&b, -exponent)) {
      if (b.count == 0) big_set(&b, 1);
      else big_multiply_add(&b, 1, 1);
    }
  }
  bool negative = x < 0 && b.count;
  char *end = text + sizeof text, *start = end;
  int digits = 0;
  while (b.count || digits <= decimals) {
    uint64_t rest = 0;
    for (int i = b.count; i-- > 0;) {
      rest = rest << 32 | b.words[i];
      b.words[i] = (uint32_t)(rest / 1000000000);
      rest %= 1000000000;
    }
    while (b.count && b.words[b.count - 1] == 0) b.count--;
    uint32_t part = (uint32_t)rest;
    for (int i = 0; i < 9 && (b.count || part || digits <= decimals); i++, part /= 10) {
      if (digits == decimals && decimals) *--start = '.';
      *--start = (char)('0' + part % 10);
      digits++;
    }
  }
  if (negative) *--start = '-';
  return mos_str_ascii(start, (uint32_t)(end - start));
}

// Reading ------------------------------------------------------------------------------------------------------------

bool mos_read_i64(const char *text, uint32_t bytes, int64_t least, int64_t greatest, int64_t *out) {
  const char *end = text + bytes;
  bool negative = bytes && *text == '-';
  if (bytes && (*text == '-' || *text == '+')) text++;
  if (text == end) return false;
  uint64_t limit = negative ? 0 - (uint64_t)least : (uint64_t)greatest, x = 0;
  for (; text < end; text++) {
    uint32_t digit = (uint32_t)(unsigned char)*text - '0';
    if (digit > 9 || x > (limit - digit) / 10 || limit < digit) return false;
    x = x * 10 + digit;
  }
  *out = (int64_t)(negative ? 0 - x : x);
  return true;
}

// The float nearest to `m * 2^exponent`, where m has its top bit set and `more` says that the true value is a bit above it.
static uint64_t round_to_float(uint64_t m, bool more, int exponent) {
  int above = exponent + 63; // exponent of the top bit
  if (above > 1023) return UINT64_C(2047) << 52;
  int drop = above < -1022 ? 11 + (-1022 - above) : 11;
  if (drop > 64) return 0;
  uint64_t kept = drop == 64 ? 0 : m >> drop, half = UINT64_C(1) << (drop - 1), lost = m & (half - 1);
  if (m & half && (lost || more || kept % 2)) kept++;
  // Rounding up to the next power of two moves into the exponent by itself.
  return above < -1022 ? kept : kept + ((uint64_t)(above + 1022) << 52);
}

static double float_of(uint64_t bits) {
  double x;
  memcpy(&x, &bits, sizeof x);
  return x;
}

// Digits at `text`, with a point somewhere, times 10^exponent: divides exact integers.
static double read_exactly(const char *text, const char *end, int64_t exponent) {
  static const int most = 800; // more digits than a tie between two floats can have
  big top, bottom;
  int used = 0;
  bool more = false, point = false;
  big_set(&top, 0);
  for (; text < end; text++) {
    if (*text == '.') {
      point = true;
      continue;
    }
    if (point) exponent--;
    if (used == most) {
      more |= *text != '0';
      exponent++;
    } else if (top.count) {
      big_multiply_add(&top, 10, (uint32_t)(*text - '0')), used++;
    } else if (*text != '0') {
      big_set(&top, (uint64_t)(*text - '0')), used++;
    }
  }
  if (used + exponent > 310) return float_of(UINT64_C(2047) << 52);
  if (used + exponent < -324) return 0;
  big_set(&bottom, 1);
  big_times_ten(exponent > 0 ? &top : &bottom, (int)(exponent > 0 ? exponent : -exponent));
  // With equally many bits in both, the quotient starts at its first or second bit.
  int by = big_bits(&bottom) - big_bits(&top), steps = 0;
  big_shift_up(by > 0 ? &top : &bottom, by > 0 ? by : -by);
  uint64_t quotient = 0;
  for (;;) {
    if (big_compare(&top, &bottom) >= 0) big_subtract(&top, &bottom), quotient |= 1;
    if (quotient >> 63) break;
    big_shift_up(&top, 1), quotient <<= 1, steps++;
  }
  return float_of(round_to_float(quotient, more || top.count, -by - steps));
}

bool mos_read_f64(const char *text, uint32_t bytes, double *out) {
  const char *end = text + bytes;
  bool negative = bytes && *text == '-';
  if (bytes && (*text == '-' || *text == '+')) text++;
  const char *digits = text;
  uint64_t m = 0;
  int used = 0;
  int64_t exponent = 0;
  bool more = false, any = false;
  for (int part = 0; part < 2; part++) {
    const char *start = text;
    for (; text < end && *text >= '0' && *text <= '9'; text++) {
      if (used < 19) {
        m = m * 10 + (uint64_t)(*text - '0');
        used += m != 0;
        exponent -= part;
      } else {
        more |= *text != '0';
        exponent += 1 - part;
      }
    }
    any |= text != start;
    if (part == 1 || text == end || *text != '.') break;
    text++;
  }
  if (!any) return false;
  const char *last = text;
  int64_t power = 0;
  if (text < end && (*text == 'e' || *text == 'E')) {
    text++;
    bool down = text < end && *text == '-';
    if (text < end && (*text == '-' || *text == '+')) text++;
    const char *start = text;
    for (; text < end && *text >= '0' && *text <= '9'; text++)
      if (power < INT64_C(1) << 40) power = power * 10 + (*text - '0');
    if (text == start) return false;
    if (down) power = -power;
  }
  if (text != end) return false;
  exponent += power;
  double x;
  if (m == 0) {
    x = 0;
  } else if (exponent >= -292 && exponent <= 310) {
    int by = leading_zeros(m);
    wide ten = power_of_ten((int)exponent), low = multiply(m << by, ten.low), product = multiply(m << by, ten.high);
    product.low += low.high;
    product.high += product.low < low.high;
    // The true value is at most 4 below in the second word, and at most the size of `m`'s last digit above.
    wide least = {product.high - (product.low < 5), product.low - 5}, most = product;
    if (more) most.high += UINT64_C(1) << by, most.high = most.high < product.high ? UINT64_MAX : most.high;
    int scale = log2_of_power((int)exponent) - by + 1;
    uint64_t a, b;
    if (least.high >> 63) {
      a = round_to_float(least.high, least.low != 0, scale);
    } else {
      a = round_to_float(least.high << 1 | least.low >> 63, least.low << 1 != 0, scale - 1);
    }
    if (most.high >> 63) {
      b = round_to_float(most.high, true, scale);
    } else {
      b = round_to_float(most.high << 1 | most.low >> 63, true, scale - 1);
    }
    x = a == b ? float_of(a) : read_exactly(digits, last, power);
  } else {
    x = read_exactly(digits, last, power);
  }
  *out = negative ? -x : x;
  return true;
}

mos_opt_i32 mos_i32_parse(mos_str text) {
  int64_t x = 0;
  bool has = mos_read_i64(text->text, text->bytes, INT32_MIN, INT32_MAX, &x);
  return (mos_opt_i32){(int32_t)x, has};
}
mos_opt_i64 mos_i64_parse(mos_str text) {
  mos_opt_i64 r = {0, false};
  r.has = mos_read_i64(text->text, text->bytes, INT64_MIN, INT64_MAX, &r.value);
  return r;
}
mos_opt_f64 mos_f64_parse(mos_str text) {
  mos_opt_f64 r = {0, false};
  r.has = mos_read_f64(text->text, text->bytes, &r.value);
  return r;
}

int64_t mos_bytes_scale(int64_t bytes, double by, bool divide, mos_at at) {
  double x = divide ? (double)bytes / by : (double)bytes * by;
  if (!(x >= -9223372036854775808.0 && x < 9223372036854775808.0)) mos_stop_overflow(at);
  int64_t whole = (int64_t)x;
  double rest = x - (double)whole; // exact: above 2^52 there is no fraction
  return whole + (rest >= 0.5) - (rest <= -0.5);
}
