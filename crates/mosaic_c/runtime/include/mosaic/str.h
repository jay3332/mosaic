// Strings: UTF-8 with its length in bytes and characters, shared by counting owners. `mosaic_scene::Str` is the same thing.
//
// Functions borrow their arguments and give a new owner, unless a comment says otherwise. Positions are in characters.
#ifndef MOSAIC_STR_H
#define MOSAIC_STR_H

#include "list.h"
#include "num.h"

typedef struct mos_text {
  uint32_t owners;
  uint32_t bytes;
  uint32_t chars;
  char text[]; // `mos_str_size(bytes)` says how much is allocated
} mos_text;
typedef mos_text *mos_str;

// A literal: `static MOS_LITERAL(hello, 5, 5, "Hello");`, then `MOS_STR(hello)`.
#define MOS_LITERAL(name, bytes_, chars_, value) \
  const struct { \
    uint32_t owners, bytes, chars; \
    char text[(bytes_) + 1]; \
  } name = {MOS_STATIC, bytes_, chars_, value}
#define MOS_STR(name) ((mos_str) & (name))

#if defined(MOS_THREADS)
bool mos_str_mark(mos_str s); // as `mos_mark`
#endif

extern const mos_text mos_no_text;
#define MOS_EMPTY ((mos_str) & mos_no_text)

typedef uint32_t mos_char;

// The most bytes in a string: with what mos_str_size adds, that fits into 32 bits, and on 32-bit systems into half of the addresses.
#define MOS_STR_MOST (SIZE_MAX > UINT32_MAX ? UINT32_MAX - 64 : (uint32_t)INT32_MAX / 2)

// How much is allocated for this many bytes. Sizes grow in steps of about an eighth to a quarter, so appending within a step is in place,
// and appending many times costs time in proportion to the result, without storing a capacity. There is always room for one byte more, where
// `mos_foreign_text` writes the zero that C wants. Nothing else can count on a zero there.
MOS_INLINE size_t mos_str_size(uint32_t bytes) {
  size_t size = sizeof(mos_text) + (size_t)bytes + 1;
  if (size <= 64) return (size + 15) & ~(size_t)15;
#if defined(MOS_BUILTINS)
  int top = 8 * (int)sizeof(unsigned long long) - 1 - __builtin_clzll(size - 1);
#else
  int top = 6;
  while ((size - 1) >> (top + 1)) top++;
#endif
  size_t step = (size_t)1 << (top - 2);
  return (size + step - 1) & ~(step - 1);
}

MOS_INLINE mos_str mos_str_keep(mos_str s) {
  mos_keep(s);
  return s;
}
MOS_INLINE void mos_str_drop(mos_str s) {
  if (mos_left(s)) mos_free(s, mos_str_size(s->bytes));
}
// `string?`, where null is `none`.
MOS_INLINE mos_str mos_str_keep_some(mos_str s) {
  if (s) mos_keep(s);
  return s;
}
MOS_INLINE void mos_str_drop_some(mos_str s) {
  if (s) mos_str_drop(s);
}
// `slot = value`, giving `value` away.
MOS_INLINE void mos_str_set(mos_str *slot, mos_str value) {
  mos_str old = *slot;
  *slot = value;
  mos_str_drop(old);
}

MOS_INLINE void mos_str_set_some(mos_str *slot, mos_str value) {
  mos_str old = *slot;
  *slot = value;
  mos_str_drop_some(old);
}

mos_str mos_str_alloc(uint32_t bytes, uint32_t chars); // the text must be written before anything reads it
mos_str mos_str_ascii(const char *text, uint32_t bytes);
mos_str mos_str_utf8(const char *text, size_t bytes); // counts characters
bool mos_utf8_valid(const char *text, size_t bytes);
mos_str mos_str_of_char(mos_char c);

bool mos_str_same(mos_str a, mos_str b);    // the slow half of mos_str_eq
MOS_INLINE bool mos_str_eq(mos_str a, mos_str b) {
  return a == b || (a->bytes == b->bytes && mos_str_same(a, b));
}
bool mos_str_part_is(mos_str s, int32_t start, int32_t end, mos_str other); // `s.slice(start, end) == other`, without making the part
MOS_INLINE bool mos_str_eq_some(mos_str a, mos_str b) { return a == b || (a && b && mos_str_eq(a, b)); }
MOS_INLINE bool mos_str_is_empty(mos_str s) { return s->bytes == 0; }
int mos_str_compare(mos_str a, mos_str b); // below, at or above 0; by Unicode numbers
MOS_INLINE int mos_str_order(mos_str a, mos_str b) { // exactly -1, 0 or 1
  int order = mos_str_compare(a, b);
  return (order > 0) - (order < 0);
}
uint32_t mos_str_hash(mos_str s);
MOS_INLINE uint32_t mos_str_hash_some(mos_str s) { return s ? mos_str_hash(s) : 1; }

// Interpolation: measures every part, allocates once and writes. Parts are borrowed.
typedef struct mos_part {
  uint32_t kind;
  union {
    mos_str s;
    int64_t i;
    uint64_t u;
    double f;
  } as;
} mos_part;
enum { MOS_PART_STR, MOS_PART_INT, MOS_PART_UINT, MOS_PART_FLOAT, MOS_PART_RATIO, MOS_PART_CHAR, MOS_PART_BOOL, MOS_PART_PX, MOS_PART_FR, MOS_PART_DEG, MOS_PART_MS, MOS_PART_BYTES, MOS_PART_FLOAT32 };
#define MOS_S(x) {MOS_PART_STR, {.s = (x)}}
#define MOS_I(x) {MOS_PART_INT, {.i = (x)}} // int and smaller, int64
#define MOS_U(x) {MOS_PART_UINT, {.u = (x)}}
#define MOS_F(x) {MOS_PART_FLOAT, {.f = (x)}}
#define MOS_F32(x) {MOS_PART_FLOAT32, {.f = (x)}}
#define MOS_C(x) {MOS_PART_CHAR, {.u = (x)}}
#define MOS_B(x) {MOS_PART_BOOL, {.u = (x)}}
#define MOS_RATIO(x) {MOS_PART_RATIO, {.f = (x)}}
#define MOS_PX(x) {MOS_PART_PX, {.f = (x)}}
#define MOS_FR(x) {MOS_PART_FR, {.f = (x)}}
#define MOS_DEG(x) {MOS_PART_DEG, {.f = (x)}}
#define MOS_MS(x) {MOS_PART_MS, {.f = (x)}}
#define MOS_BYTES(x) {MOS_PART_BYTES, {.i = (x)}}

mos_str mos_str_from(const mos_part *parts, uint32_t count);
// `slot = "$slot…"`: writes behind what is there when `slot` is the only owner and has room. Parts may be `*slot` itself.
void mos_str_extend(mos_str *slot, const mos_part *parts, uint32_t count);
#define MOS_FORMAT(...) mos_str_from((const mos_part[]){__VA_ARGS__}, (uint32_t)(sizeof((mos_part[]){__VA_ARGS__}) / sizeof(mos_part)))
#define MOS_EXTEND(slot, ...) mos_str_extend(slot, (const mos_part[]){__VA_ARGS__}, (uint32_t)(sizeof((mos_part[]){__VA_ARGS__}) / sizeof(mos_part)))
void mos_str_append(mos_str *slot, mos_str part); // the same with one string: `slot += part`
mos_str mos_str_of_i64(int64_t x); // `"$x"`

// Stops the program with a message that this gets the owner of: `panic(message)`.
MOS_NORETURN MOS_COLD void mos_stop_str(const char *code, mos_str message, mos_at at);

// std/core/text.mos and the text functions of std/core/numbers.mos ----------------------------------------------------

MOS_INLINE int32_t mos_str_count(mos_str s) { return (int32_t)s->chars; }
mos_str mos_str_slice(mos_str s, int32_t start, int32_t end);
mos_opt_i32 mos_str_index_of(mos_str s, mos_str part, int32_t from);
mos_str mos_str_replace(mos_str s, mos_str part, mos_str with);
mos_str mos_str_trim(mos_str s);
mos_str mos_str_upper(mos_str s);
mos_str mos_str_lower(mos_str s);
mos_str mos_str_fixed(double x, int32_t decimals, mos_at at);
mos_opt_i32 mos_i32_parse(mos_str text);
mos_opt_i64 mos_i64_parse(mos_str text);
mos_opt_f64 mos_f64_parse(mos_str text);
mos_str mos_color_hex(uint32_t color);
mos_opt_u32 mos_color_parse(mos_str text);
// `2026-12-25T09:30:00.250Z`, `2026-12-25` and `09:30:00`. Reading gives milliseconds since 1970, days since 1970, and seconds since midnight.
mos_str mos_instant_iso(double ms);
mos_opt_f64 mos_instant_parse(mos_str text);
mos_str mos_date_iso(int32_t year, int32_t month, int32_t day);
mos_opt_i32 mos_date_parse(mos_str text);
mos_str mos_time_iso(int32_t hour, int32_t minute, int32_t second);
mos_opt_i32 mos_time_parse(mos_str text);
// The library writes these with `slice` and `index_of`; here they copy nothing.
bool mos_str_starts_with(mos_str s, mos_str part);
bool mos_str_ends_with(mos_str s, mos_str part);
MOS_INLINE bool mos_str_contains(mos_str s, mos_str part) { return mos_str_index_of(s, part, 0).has; }

MOS_LIST(mos_chars, mos_char, mos_plain4)
MOS_LIST(mos_bytes, uint8_t, mos_plain1)
MOS_LIST(mos_strs, mos_str, mos_strings)

mos_chars mos_str_chars(mos_str s);
mos_str mos_str_from_chars(mos_chars chars);
mos_str mos_str_from_chars_at(const mos_char *chars, uint32_t count);
mos_str mos_str_from_chars_part(mos_chars chars, int32_t start, int32_t end); // of `slice`, without making it
mos_bytes mos_str_to_bytes(mos_str s);
mos_str mos_str_from_bytes(mos_bytes bytes); // null when they aren't UTF-8
mos_str mos_str_from_bytes_at(const uint8_t *bytes, uint32_t count);
mos_str mos_str_from_bytes_part(mos_bytes bytes, int32_t start, int32_t end);
mos_strs mos_str_split(mos_str s, mos_str separator);
mos_strs mos_str_graphemes(mos_str s);
int32_t mos_str_cells(mos_str s); // of a terminal
mos_str mos_strs_join(mos_strs parts, mos_str separator);

bool mos_char_is_space(mos_char c);
bool mos_char_is_letter(mos_char c);
MOS_INLINE mos_opt_u32 mos_char_from_code(int32_t code) {
  mos_opt_u32 r = {0, false};
  if (code >= 0 && code <= 0x10FFFF && (code < 0xD800 || code > 0xDFFF)) r.value = (uint32_t)code, r.has = true;
  return r;
}

// `for c in text`: `for (const char *p = s->text, *end = p + s->bytes; p < end;) { mos_char c = mos_char_next(&p); … }`
MOS_INLINE mos_char mos_char_next(const char **at) {
  const unsigned char *p = (const unsigned char *)*at;
  uint32_t c = *p;
  if (MOS_LIKELY(c < 0x80)) return *at += 1, c;
  if (c < 0xE0) return *at += 2, (c & 31) << 6 | (p[1] & 63u);
  if (c < 0xF0) return *at += 3, (c & 15) << 12 | (p[1] & 63u) << 6 | (p[2] & 63u);
  return *at += 4, (c & 7) << 18 | (p[1] & 63u) << 12 | (p[2] & 63u) << 6 | (p[3] & 63u);
}

#endif
