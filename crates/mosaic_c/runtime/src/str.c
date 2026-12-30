// Strings.
#include "mosaic/str.h"

#include "mosaic.h"

const mos_text mos_no_text = {MOS_STATIC, 0, 0};

static void keep_strings(const void *items, uint32_t count) {
  for (const mos_str *s = items, *end = s + count; s < end; s++) mos_str_keep_some(*s);
}
static void drop_strings(void *items, uint32_t count) {
  for (mos_str *s = items, *end = s + count; s < end; s++) mos_str_drop_some(*s);
}
const mos_type mos_strings = {sizeof(mos_str), keep_strings, drop_strings};

mos_str mos_str_alloc(uint32_t bytes, uint32_t chars) {
  if (bytes == 0) return MOS_EMPTY;
  mos_str s = mos_alloc(mos_str_size(bytes));
  s->owners = 1, s->bytes = bytes, s->chars = chars;
  return s;
}

// Strings of one ASCII character are made once and never freed, because taking text apart makes many of them.
#if defined(MOS_THREADS)
// They are there from the start, so that no thread sees one that is half made.
#define ONE(c) {MOS_STATIC, 1, 1, {c}}
#define FOUR(c) ONE(c), ONE(c + 1), ONE(c + 2), ONE(c + 3)
#define SIXTEEN(c) FOUR(c), FOUR(c + 4), FOUR(c + 8), FOUR(c + 12)
static mos_str one_character(char c) {
  static const struct {
    uint32_t owners, bytes, chars;
    char text[4];
  } all[128] = {SIXTEEN(0), SIXTEEN(16), SIXTEEN(32), SIXTEEN(48), SIXTEEN(64), SIXTEEN(80), SIXTEEN(96), SIXTEEN(112)};
  return MOS_STR(all[(unsigned char)c]);
}

bool mos_str_mark(mos_str s) {
  if (!mos_mark(s)) return false;
  s->text[s->bytes] = 0; // for `mos_foreign_text`, which can't write it any more
  return true;
}
#else
static mos_str one_character(char c) {
  static uint32_t all[128][sizeof(mos_text) / 4 + 1];
  mos_str s = (mos_str)(void *)all[(unsigned char)c];
  if (!s->owners) {
    char *text = s->text;
    *text = c;
    s->bytes = s->chars = 1;
    s->owners = MOS_STATIC;
  }
  return s;
}
#endif

// Copies text with a known number of characters.
static mos_str copy_of(const char *text, uint32_t bytes, uint32_t chars) {
  if (bytes == 1) return one_character(*text);
  mos_str s = mos_str_alloc(bytes, chars);
  if (bytes) memcpy(s->text, text, bytes);
  return s;
}

mos_str mos_str_ascii(const char *text, uint32_t bytes) { return copy_of(text, bytes, bytes); }

// Characters, many bytes at a time: every byte that doesn't continue a character starts one.
#define ONES ((size_t)-1 / 255)
static uint32_t starts_in(const char *p) {
  size_t w;
  memcpy(&w, p, sizeof w);
  size_t inside = (w >> 7) & ~(w >> 6) & ONES;
  return (uint32_t)(sizeof w - ((inside * ONES) >> (8 * (sizeof w - 1))));
}
static bool starts(const char *p) { return ((unsigned char)*p & 0xC0) != 0x80; }

static uint32_t characters(const char *p, size_t bytes) {
  const char *end = p + bytes;
  uint32_t count = 0;
  for (; (size_t)(end - p) >= sizeof(size_t); p += sizeof(size_t)) count += starts_in(p);
  for (; p < end; p++) count += starts(p);
  return count;
}

// Where the character after `count` others starts, or the end.
static const char *skip(const char *p, const char *end, uint32_t count) {
  while (count >= sizeof(size_t) && (size_t)(end - p) >= sizeof(size_t)) count -= starts_in(p), p += sizeof(size_t);
  for (; p < end; p++) {
    if (!starts(p)) continue;
    if (count-- == 0) break;
  }
  return p;
}

static bool is_ascii(mos_str s) { return s->bytes == s->chars; }

// `s` is ASCII when the text it was taken from is.
static uint32_t characters_of(mos_str whole, const char *p, size_t bytes) {
  return is_ascii(whole) ? (uint32_t)bytes : characters(p, bytes);
}

static MOS_NORETURN MOS_COLD void too_long(void) { mos_stop_text("list.too_long", "a string is too long", 0); }
// The number of characters must be an `int`, and the bytes must fit into 32 bits and into the address space.
static void check_length(uint64_t bytes, uint64_t chars) {
  if (MOS_UNLIKELY(bytes > MOS_STR_MOST || chars > INT32_MAX)) {
    if (chars > INT32_MAX) too_long();
    mos_stop_memory();
  }
}

mos_str mos_str_utf8(const char *text, size_t bytes) {
  if (bytes > MOS_STR_MOST) mos_stop_memory();
  uint32_t chars = characters(text, bytes);
  check_length(bytes, chars);
  return copy_of(text, (uint32_t)bytes, chars);
}

static uint32_t encode(char *out, mos_char c) {
  if (c < 0x80) return out[0] = (char)c, 1;
  if (c < 0x800) return out[0] = (char)(0xC0 | c >> 6), out[1] = (char)(0x80 | (c & 63)), 2;
  if (c < 0x10000) return out[0] = (char)(0xE0 | c >> 12), out[1] = (char)(0x80 | (c >> 6 & 63)), out[2] = (char)(0x80 | (c & 63)), 3;
  out[0] = (char)(0xF0 | c >> 18), out[1] = (char)(0x80 | (c >> 12 & 63)), out[2] = (char)(0x80 | (c >> 6 & 63)), out[3] = (char)(0x80 | (c & 63));
  return 4;
}

mos_str mos_str_of_char(mos_char c) {
  char text[4];
  return copy_of(text, encode(text, c), 1);
}

mos_str mos_str_of_i64(int64_t x) {
  char text[MOS_NUMBER_ROOM];
  return mos_str_ascii(text, mos_write_i64(text, x));
}

bool mos_str_same(mos_str a, mos_str b) { return memcmp(a->text, b->text, a->bytes) == 0; }

int mos_str_compare(mos_str a, mos_str b) {
  // UTF-8 sorts like the numbers of its characters.
  int order = memcmp(a->text, b->text, a->bytes < b->bytes ? a->bytes : b->bytes);
  return order ? order : a->bytes < b->bytes ? -1 : a->bytes > b->bytes;
}

uint32_t mos_str_hash(mos_str s) {
  const uint64_t by = UINT64_C(0x9E3779B97F4A7C15);
  const char *p = s->text;
  uint32_t left = s->bytes;
  uint64_t h = left * by, w = 0;
  for (; left > 8; left -= 8, p += 8) {
    memcpy(&w, p, 8);
    h = (h ^ w) * by;
    h ^= h >> 32;
  }
  if (left >= 4) {
    uint32_t a, b;
    memcpy(&a, p, 4), memcpy(&b, p + left - 4, 4);
    w = (uint64_t)b << 32 | a;
  } else if (left) {
    w = (uint64_t)(unsigned char)p[0] << 16 | (uint64_t)(unsigned char)p[left / 2] << 8 | (unsigned char)p[left - 1];
  } else {
    w = 0;
  }
  h = (h ^ w) * by;
  return mos_hash_u64(h ^ h >> 32);
}

void mos_stop_str(const char *code, mos_str message, mos_at at) {
  mos_stop_giving(code, message->text, message->bytes, message, mos_str_size(message->bytes), at);
}

// Interpolation ------------------------------------------------------------------------------------------------------

static uint32_t write_part(char *out, const mos_part *p) {
  static const char units[][4] = {"px", "fr", "deg", "ms"};
  switch (p->kind) {
    case MOS_PART_INT: return mos_write_i64(out, p->as.i);
    case MOS_PART_UINT: return mos_write_u64(out, p->as.u);
    case MOS_PART_FLOAT: return mos_write_f64(out, p->as.f);
    case MOS_PART_FLOAT32: return mos_write_f32(out, (float)p->as.f);
    case MOS_PART_RATIO: return mos_write_percent(out, p->as.f);
    case MOS_PART_CHAR: return encode(out, (mos_char)p->as.u);
    case MOS_PART_BOOL: return p->as.u ? (memcpy(out, "true", 4), 4) : (memcpy(out, "false", 5), 5);
    case MOS_PART_BYTES: {
      uint32_t n = mos_write_i64(out, p->as.i);
      out[n] = 'b';
      return n + 1;
    }
    default: {
      uint32_t n = mos_write_f64(out, p->as.f);
      memcpy(out + n, units[p->kind - MOS_PART_PX], 4);
      return n + (p->kind == MOS_PART_DEG ? 3 : 2);
    }
  }
}

// Numbers are written once when there are few of them: here first, for their length, and then copied.
enum { KEPT = 8 };
typedef struct {
  char text[KEPT][MOS_NUMBER_ROOM];
  uint32_t bytes[KEPT];
} written;

static void measure(const mos_part *parts, uint32_t count, uint64_t *bytes, uint64_t *chars, written *kept) {
  uint32_t numbers = 0;
  char spare[MOS_NUMBER_ROOM];
  for (uint32_t i = 0; i < count; i++) {
    const mos_part *p = &parts[i];
    if (p->kind == MOS_PART_STR) {
      *bytes += p->as.s->bytes, *chars += p->as.s->chars;
      continue;
    }
    uint32_t n = write_part(numbers < KEPT ? kept->text[numbers] : spare, p);
    if (numbers < KEPT) kept->bytes[numbers++] = n;
    *bytes += n, *chars += p->kind == MOS_PART_CHAR ? 1 : n;
  }
  check_length(*bytes, *chars);
}

static void write_parts(char *out, const mos_part *parts, uint32_t count, const written *kept) {
  uint32_t numbers = 0;
  for (uint32_t i = 0; i < count; i++) {
    const mos_part *p = &parts[i];
    uint32_t n;
    if (p->kind == MOS_PART_STR) {
      n = p->as.s->bytes;
      memcpy(out, p->as.s->text, n);
    } else if (numbers < KEPT) {
      n = kept->bytes[numbers];
      memcpy(out, kept->text[numbers++], n);
    } else {
      char spare[MOS_NUMBER_ROOM];
      n = write_part(spare, p);
      memcpy(out, spare, n);
    }
    out += n;
  }
}

mos_str mos_str_from(const mos_part *parts, uint32_t count) {
  written kept;
  uint64_t bytes = 0, chars = 0;
  measure(parts, count, &bytes, &chars, &kept);
  if (bytes == 1) {
    char c;
    write_parts(&c, parts, count, &kept);
    return one_character(c);
  }
  mos_str s = mos_str_alloc((uint32_t)bytes, (uint32_t)chars);
  if (bytes) write_parts(s->text, parts, count, &kept);
  return s;
}

void mos_str_extend(mos_str *slot, const mos_part *parts, uint32_t count) {
  mos_str s = *slot;
  written kept;
  uint64_t bytes = s->bytes, chars = s->chars;
  uint32_t before = s->bytes;
  measure(parts, count, &bytes, &chars, &kept);
  if (bytes == before) return;
  bool in_place = mos_is_only(s);
  for (uint32_t i = 0; i < count; i++) in_place &= parts[i].kind != MOS_PART_STR || parts[i].as.s != s;
  if (in_place) {
    size_t old_size = mos_str_size(before), size = mos_str_size((uint32_t)bytes);
    if (size != old_size) *slot = s = mos_realloc(s, old_size, size);
    s->bytes = (uint32_t)bytes, s->chars = (uint32_t)chars;
    write_parts(s->text + before, parts, count, &kept);
    return;
  }
  mos_str longer = mos_str_alloc((uint32_t)bytes, (uint32_t)chars);
  memcpy(longer->text, s->text, before);
  write_parts(longer->text + before, parts, count, &kept);
  *slot = longer;
  mos_str_drop(s);
}

static MOS_COLD void append_slowly(mos_str *slot, mos_str part) {
  mos_str s = *slot;
  uint32_t before = s->bytes, more = part->bytes, chars = s->chars + part->chars;
  if (more == 0) return;
  if (before == 0) {
    mos_str_set(slot, mos_str_keep(part));
    return;
  }
  check_length((uint64_t)before + more, chars);
  if (mos_is_only(s) && s != part) {
    *slot = s = mos_realloc(s, mos_str_size(before), mos_str_size(before + more));
    s->bytes = before + more, s->chars = chars;
    memcpy(s->text + before, part->text, more);
    return;
  }
  mos_str longer = mos_str_alloc(before + more, chars);
  memcpy(longer->text, s->text, before);
  memcpy(longer->text + before, part->text, more);
  *slot = longer;
  mos_str_drop(s);
}

void mos_str_append(mos_str *slot, mos_str part) {
  mos_str s = *slot;
  uint32_t before = s->bytes, more = part->bytes, chars = s->chars + part->chars;
  // Most texts fit where the string is.
  if (MOS_LIKELY(mos_is_only(s) && s != part && more < mos_str_size(before) - sizeof *s - before && chars <= INT32_MAX)) {
    s->bytes = before + more, s->chars = chars;
    memcpy(s->text + before, part->text, more);
  } else {
    append_slowly(slot, part);
  }
}

// Text functions -----------------------------------------------------------------------------------------------------

// The byte where the character at `position` starts, or the end.
static const char *at_position(mos_str s, uint32_t position) {
  const char *end = s->text + s->bytes;
  if (position >= s->chars) return end;
  return is_ascii(s) ? s->text + position : skip(s->text, end, position);
}

mos_str mos_str_slice(mos_str s, int32_t start, int32_t end) {
  uint32_t from = start < 0 ? 0 : (uint32_t)start, to = end < 0 ? 0 : (uint32_t)end;
  if (to > s->chars) to = s->chars;
  if (from >= to) return MOS_EMPTY;
  if (to - from == s->chars) return mos_str_keep(s);
  const char *a = at_position(s, from);
  const char *b = is_ascii(s) ? a + (to - from) : skip(a, s->text + s->bytes, to - from);
  return copy_of(a, (uint32_t)(b - a), to - from);
}

bool mos_str_part_is(mos_str s, int32_t start, int32_t end, mos_str other) {
  mos_cut part = mos_cut_of(s->chars, start, end);
  if (part.count != other->chars) return false;
  // With as many characters, it can only be the same text if it begins with all bytes of the other.
  const char *a = at_position(s, part.from);
  return (size_t)(s->text + s->bytes - a) >= other->bytes && memcmp(a, other->text, other->bytes) == 0;
}

static const char *find(const char *p, const char *end, mos_str part) {
  uint32_t n = part->bytes;
  if (n <= 1) return n ? memchr(p, part->text[0], (size_t)(end - p)) : p;
  while ((size_t)(end - p) >= n) {
    p = memchr(p, part->text[0], (size_t)(end - p) - n + 1);
    if (!p) return NULL;
    if (memcmp(p, part->text, n) == 0) return p;
    p++;
  }
  return NULL;
}

mos_opt_i32 mos_str_index_of(mos_str s, mos_str part, int32_t from) {
  mos_opt_i32 r = {0, false};
  uint32_t start = from < 0 ? 0 : (uint32_t)from;
  if (start > s->chars) return r;
  const char *p = at_position(s, start), *found = find(p, s->text + s->bytes, part);
  if (!found) return r;
  r.has = true;
  r.value = (int32_t)(start + characters_of(s, p, (size_t)(found - p)));
  return r;
}

bool mos_str_starts_with(mos_str s, mos_str part) {
  return s->bytes >= part->bytes && memcmp(s->text, part->text, part->bytes) == 0;
}
bool mos_str_ends_with(mos_str s, mos_str part) {
  return s->bytes >= part->bytes && memcmp(s->text + s->bytes - part->bytes, part->text, part->bytes) == 0;
}

static uint32_t occurrences(mos_str s, mos_str part) {
  uint32_t count = 0;
  const char *end = s->text + s->bytes;
  for (const char *p = s->text; (p = find(p, end, part)); p += part->bytes) count++;
  return count;
}

mos_str mos_str_replace(mos_str s, mos_str part, mos_str with) {
  uint32_t count = part->bytes ? occurrences(s, part) : 0;
  if (count == 0) return mos_str_keep(s);
  uint64_t bytes = s->bytes - (uint64_t)count * part->bytes + (uint64_t)count * with->bytes;
  uint64_t chars = s->chars - (uint64_t)count * part->chars + (uint64_t)count * with->chars;
  check_length(bytes, chars);
  if (bytes == 0) return MOS_EMPTY;
  mos_str r = mos_str_alloc((uint32_t)bytes, (uint32_t)chars);
  char *out = r->text;
  const char *p = s->text, *end = p + s->bytes, *next;
  while ((next = find(p, end, part))) {
    memcpy(out, p, (size_t)(next - p)), out += next - p;
    memcpy(out, with->text, with->bytes), out += with->bytes;
    p = next + part->bytes;
  }
  memcpy(out, p, (size_t)(end - p));
  return r;
}

mos_strs mos_str_split(mos_str s, mos_str separator) {
  if (separator->bytes == 0) {
    mos_strs out = mos_strs_new(s->chars);
    for (const char *p = s->text, *end = p + s->bytes; p < end;) {
      const char *start = p;
      mos_char_next(&p);
      out->at[out->head.count++] = copy_of(start, (uint32_t)(p - start), 1);
    }
    return out;
  }
  mos_strs out = mos_strs_new(occurrences(s, separator) + 1);
  const char *p = s->text, *end = p + s->bytes, *next;
  do {
    next = find(p, end, separator);
    size_t bytes = (size_t)((next ? next : end) - p);
    out->at[out->head.count++] = copy_of(p, (uint32_t)bytes, characters_of(s, p, bytes));
    if (next) p = next + separator->bytes;
  } while (next);
  return out;
}

mos_str mos_strs_join(mos_strs parts, mos_str separator) {
  uint32_t count = parts->head.count;
  if (count == 0) return MOS_EMPTY;
  if (count == 1) return mos_str_keep(parts->at[0]);
  uint64_t bytes = (uint64_t)separator->bytes * (count - 1);
  uint64_t chars = (uint64_t)separator->chars * (count - 1);
  MOS_EACH(mos_str, s, parts) bytes += (*s)->bytes, chars += (*s)->chars;
  check_length(bytes, chars);
  if (bytes == 0) return MOS_EMPTY;
  mos_str r = mos_str_alloc((uint32_t)bytes, (uint32_t)chars);
  char *out = r->text;
  for (uint32_t i = 0; i < count; i++) {
    if (i && separator->bytes) memcpy(out, separator->text, separator->bytes), out += separator->bytes;
    memcpy(out, parts->at[i]->text, parts->at[i]->bytes), out += parts->at[i]->bytes;
  }
  return r;
}

bool mos_char_is_space(mos_char c) {
  if (c < 0x80) return c == ' ' || (c >= 9 && c <= 13);
  return c == 0x85 || c == 0xA0 || c == 0x1680 || (c >= 0x2000 && c <= 0x200A) || c == 0x2028 || c == 0x2029 || c == 0x202F || c == 0x205F || c == 0x3000;
}
bool mos_char_is_letter(mos_char c) {
  if (c < 0x80) return (c | 32) - 'a' < 26;
  return mos_unicode_is_letter(c);
}

mos_str mos_str_trim(mos_str s) {
  const char *a = s->text, *b = a + s->bytes;
  while (a < b) {
    const char *next = a;
    if (!mos_char_is_space(mos_char_next(&next))) break;
    a = next;
  }
  while (a < b) {
    const char *last = b - 1;
    while (!starts(last)) last--;
    const char *p = last;
    if (!mos_char_is_space(mos_char_next(&p))) break;
    b = last;
  }
  size_t bytes = (size_t)(b - a);
  return bytes == s->bytes ? mos_str_keep(s) : copy_of(a, (uint32_t)bytes, characters_of(s, a, bytes));
}

// Letters from `first` on become the other case.
static mos_str ascii_case(mos_str s, char first) {
  uint32_t i = 0;
  while (i < s->bytes && (unsigned char)(s->text[i] - first) >= 26) i++;
  if (i == s->bytes) return mos_str_keep(s);
  mos_str r = copy_of(s->text, s->bytes, s->chars);
  if (mos_owners(r) == MOS_STATIC) return one_character((char)(s->text[0] ^ 32));
  for (; i < r->bytes; i++)
    if ((unsigned char)(r->text[i] - first) < 26) r->text[i] ^= 32;
  return r;
}
mos_str mos_str_upper(mos_str s) { return is_ascii(s) ? ascii_case(s, 'a') : mos_unicode_upper(s); }
mos_str mos_str_lower(mos_str s) { return is_ascii(s) ? ascii_case(s, 'A') : mos_unicode_lower(s); }

mos_strs mos_str_graphemes(mos_str s) {
  // In ASCII only a line break of two characters is one of them.
  if (!is_ascii(s) || memchr(s->text, '\r', s->bytes)) return mos_unicode_graphemes(s);
  return mos_str_split(s, MOS_EMPTY);
}

int32_t mos_str_cells(mos_str s) {
  if (!is_ascii(s)) return mos_unicode_cells(s);
  uint32_t cells = 0;
  for (uint32_t i = 0; i < s->bytes; i++) cells += s->text[i] >= ' ' && s->text[i] < 127;
  return (int32_t)cells;
}

mos_chars mos_str_chars(mos_str s) {
  mos_chars out = mos_chars_new(s->chars);
  uint32_t i = 0;
  for (const char *p = s->text, *end = p + s->bytes; p < end;) out->at[i++] = mos_char_next(&p);
  if (i) out->head.count = i;
  return out;
}

mos_str mos_str_from_chars_at(const mos_char *chars, uint32_t count) {
  uint64_t bytes = 0;
  MOS_EACH_OF(mos_char, c, chars, count) bytes += *c < 0x80 ? 1 : *c < 0x800 ? 2 : *c < 0x10000 ? 3 : 4;
  check_length(bytes, count);
  if (bytes < 2) return bytes ? one_character((char)chars[0]) : MOS_EMPTY;
  mos_str s = mos_str_alloc((uint32_t)bytes, count);
  char *out = s->text;
  MOS_EACH_OF(mos_char, c, chars, count) out += encode(out, *c);
  return s;
}
mos_str mos_str_from_chars(mos_chars chars) { return mos_str_from_chars_at(chars->at, chars->head.count); }
mos_str mos_str_from_chars_part(mos_chars chars, int32_t start, int32_t end) {
  mos_cut part = mos_cut_of(chars->head.count, start, end);
  return mos_str_from_chars_at(chars->at + part.from, part.count);
}

mos_bytes mos_str_to_bytes(mos_str s) {
  mos_bytes out = mos_bytes_new(s->bytes);
  if (s->bytes) memcpy(out->at, s->text, s->bytes), out->head.count = s->bytes;
  return out;
}

bool mos_utf8_valid(const char *text, size_t bytes) {
  const unsigned char *p = (const unsigned char *)text, *end = p + bytes;
  while (p < end) {
    uint32_t c = *p++;
    if (c < 0x80) continue;
    int more = c >= 0xC2 && c < 0xE0 ? 1 : c >= 0xE0 && c < 0xF0 ? 2 : c >= 0xF0 && c < 0xF5 ? 3 : 0;
    if (more == 0 || end - p < more) return false;
    // The second byte rules out longer forms than needed, surrogates, and numbers above 10FFFF.
    uint32_t least = c == 0xE0 ? 0xA0 : c == 0xF0 ? 0x90 : 0x80, most = c == 0xED ? 0x9F : c == 0xF4 ? 0x8F : 0xBF;
    if (*p < least || *p > most) return false;
    for (p++; --more; p++)
      if ((*p & 0xC0) != 0x80) return false;
  }
  return true;
}

mos_str mos_str_from_bytes_at(const uint8_t *bytes, uint32_t count) {
  if (!mos_utf8_valid((const char *)bytes, count)) return NULL;
  return mos_str_utf8((const char *)bytes, count);
}
mos_str mos_str_from_bytes(mos_bytes bytes) { return mos_str_from_bytes_at(bytes->at, bytes->head.count); }
mos_str mos_str_from_bytes_part(mos_bytes bytes, int32_t start, int32_t end) {
  mos_cut part = mos_cut_of(bytes->head.count, start, end);
  return mos_str_from_bytes_at(bytes->at + part.from, part.count);
}

// Colors as text -----------------------------------------------------------------------------------------------------

mos_str mos_color_hex(uint32_t color) {
  char text[9] = "#";
  int digits = (color & 255) == 255 ? 6 : 8;
  for (int i = 0; i < digits; i++) text[1 + i] = "0123456789abcdef"[color >> (28 - 4 * i) & 15];
  return mos_str_ascii(text, (uint32_t)digits + 1);
}

mos_opt_u32 mos_color_parse(mos_str s) {
  mos_opt_u32 r = {0, false};
  uint32_t n = 0;
  if (s->bytes != 4 && s->bytes != 7 && s->bytes != 9) return r;
  if (s->text[0] != '#') return r;
  for (uint32_t i = 1; i < s->bytes; i++) {
    uint32_t c = (unsigned char)s->text[i], digit = c - '0' < 10 ? c - '0' : (c | 32) - 'a' < 6 ? (c | 32) - 'a' + 10 : 16;
    if (digit == 16) return r;
    n = n << 4 | digit;
  }
  if (s->bytes == 4) n = (n >> 8 & 15) * 0x110000 | (n >> 4 & 15) * 0x1100 | (n & 15) * 0x11;
  r.has = true;
  r.value = s->bytes == 9 ? n : n << 8 | 255;
  return r;
}
