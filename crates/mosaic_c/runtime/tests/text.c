// Strings against a model that is an array of characters.
#include "test.h"

typedef struct {
  mos_char at[400];
  uint32_t count;
} model;

static const mos_char letters[] = {'a', 'b', 'a', ' ', 'z', 'A', 'Q', '0', '\n', 0, 0xE9, 0xDF, 0x416, 0x20AC, 0x3000, 0x1F600, 0xA0};

static model random_model(uint32_t most, bool ascii) {
  model m;
  m.count = below(most + 1);
  for (uint32_t i = 0; i < m.count; i++) m.at[i] = letters[below(ascii ? 10 : 17)];
  return m;
}
static mos_str make(const model *m) {
  char bytes[1600];
  uint32_t n = 0;
  for (uint32_t i = 0; i < m->count; i++) {
    mos_char c = m->at[i];
    if (c < 0x80) bytes[n++] = (char)c;
    else if (c < 0x800) bytes[n++] = (char)(0xC0 | c >> 6), bytes[n++] = (char)(0x80 | (c & 63));
    else if (c < 0x10000) bytes[n++] = (char)(0xE0 | c >> 12), bytes[n++] = (char)(0x80 | (c >> 6 & 63)), bytes[n++] = (char)(0x80 | (c & 63));
    else bytes[n++] = (char)(0xF0 | c >> 18), bytes[n++] = (char)(0x80 | (c >> 12 & 63)), bytes[n++] = (char)(0x80 | (c >> 6 & 63)), bytes[n++] = (char)(0x80 | (c & 63));
  }
  return mos_str_utf8(bytes, n);
}
// Checks a result and releases it.
static void is(mos_str given, const model *m, const char *what) {
  mos_str want = make(m);
  CHECK(want->chars == m->count, "characters were counted wrong");
  CHECK(mos_str_eq(given, want) && given->chars == want->chars, "%s: \"%.*s\" and not \"%.*s\"", what, FAKE_TEXT(given), FAKE_TEXT(want));
  CHECK(mos_str_hash(given) == mos_str_hash(want), "%s: another hash", what);
  see_text(given);
  mos_str_drop(given), mos_str_drop(want);
}
static model part_of(const model *m, int32_t start, int32_t end) {
  model r = {.count = 0};
  for (int32_t i = start < 0 ? 0 : start; i < end && i < (int32_t)m->count; i++) r.at[r.count++] = m->at[i];
  return r;
}
static bool at_place(const model *m, uint32_t i, const model *part) {
  if (i + part->count > m->count) return false;
  for (uint32_t j = 0; j < part->count; j++)
    if (m->at[i + j] != part->at[j]) return false;
  return true;
}
static bool is_space(mos_char c) { return c == ' ' || c == '\n' || c == 0xA0 || c == 0x3000; }

static void positions(void) {
  for (int round = 0; round < 30000; round++) {
    bool ascii = below(2);
    model m = random_model(round % 100 ? 40 : 300, ascii), part = random_model(3, ascii), with = random_model(4, below(2));
    mos_str s = make(&m), p = make(&part), w = make(&with);

    int32_t start = (int32_t)below(m.count + 8) - 4, end = (int32_t)below(m.count + 8) - 4;
    model r = part_of(&m, start, end);
    is(mos_str_slice(s, start, end), &r, "slice");
    mos_str cut = make(&r);
    CHECK(mos_str_part_is(s, start, end, cut), "part_is");
    CHECK(mos_str_part_is(s, start, end, p) == mos_str_eq(cut, p), "part_is of another text");
    // One that is as long, but differs somewhere.
    if (r.count) {
      r.at[(uint32_t)round % r.count] ^= 1;
      mos_str near = make(&r);
      CHECK(mos_str_part_is(s, start, end, near) == mos_str_eq(cut, near), "part_is of a similar text");
      mos_str_drop(near);
    }
    mos_str_drop(cut);
    is(mos_str_slice(s, INT32_MIN, INT32_MAX), &m, "slice of everything");

    int32_t from = (int32_t)below(m.count + 4) - 2, want = -1;
    for (uint32_t i = from < 0 ? 0 : (uint32_t)from; want < 0 && i <= m.count; i++)
      if (at_place(&m, i, &part)) want = (int32_t)i;
    mos_opt_i32 found = mos_str_index_of(s, p, from);
    if (from <= (int32_t)m.count) CHECK((found.has ? found.value : -1) == want, "index_of \"%.*s\" in \"%.*s\" from %d: %d and not %d", FAKE_TEXT(p), FAKE_TEXT(s), from, found.has ? found.value : -1, want);
    CHECK(mos_str_starts_with(s, p) == at_place(&m, 0, &part), "starts_with");
    CHECK(mos_str_ends_with(s, p) == (part.count <= m.count && at_place(&m, m.count - part.count, &part)), "ends_with");

    if (part.count) {
      // `replace`, and `split` with `join`, which is the same.
      r.count = 0;
      uint32_t pieces = 1;
      for (uint32_t i = 0; i < m.count;) {
        if (r.count + with.count > 390) break;
        if (!at_place(&m, i, &part)) {
          r.at[r.count++] = m.at[i++];
          continue;
        }
        for (uint32_t j = 0; j < with.count; j++) r.at[r.count++] = with.at[j];
        i += part.count, pieces++;
      }
      if (r.count < 380) {
        is(mos_str_replace(s, p, w), &r, "replace");
        mos_strs list = mos_str_split(s, p);
        CHECK(list->head.count == pieces, "split into %u pieces and not %u", list->head.count, pieces);
        is(mos_strs_join(list, w), &r, "split and join");
        mos_strs_drop(list);
      }
    }

    uint32_t a = 0, b = m.count;
    while (a < b && is_space(m.at[a])) a++;
    while (b > a && is_space(m.at[b - 1])) b--;
    r = part_of(&m, (int32_t)a, (int32_t)b);
    is(mos_str_trim(s), &r, "trim");

    mos_chars chars = mos_str_chars(s);
    CHECK(chars->head.count == m.count && memcmp(chars->at, m.at, m.count * 4) == 0, "chars");
    is(mos_str_from_chars(chars), &m, "from_chars");
    mos_chars_drop(chars);
    mos_bytes bytes = mos_str_to_bytes(s);
    mos_str back = mos_str_from_bytes(bytes);
    CHECK(back, "from_bytes");
    is(back, &m, "from_bytes");
    mos_bytes_drop(bytes);
    uint32_t i = 0;
    for (const char *q = s->text, *stop = q + s->bytes; q < stop;) CHECK(mos_char_next(&q) == m.at[i++], "characters one by one");

    model other = random_model(5, ascii);
    m.count = m.count > 5 ? 5 : m.count;
    mos_str x = make(&m), y = make(&other);
    int order = 0;
    for (uint32_t j = 0; !order; j++) {
      if (j == m.count || j == other.count) {
        order = m.count == other.count ? 0 : m.count < other.count ? -1 : 1;
        break;
      }
      order = m.at[j] == other.at[j] ? 0 : m.at[j] < other.at[j] ? -1 : 1;
    }
    int got = mos_str_compare(x, y);
    CHECK((got > 0) - (got < 0) == order, "compare \"%.*s\" and \"%.*s\"", FAKE_TEXT(x), FAKE_TEXT(y));
    CHECK(mos_str_eq(x, y) == (order == 0), "eq");
    mos_str_drop(x), mos_str_drop(y);
    mos_str_drop(s), mos_str_drop(p), mos_str_drop(w);
  }
  report("positions");
}

// Appends to texts of which some are shared, also with themselves.
static void building(void) {
  for (int round = 0; round < 3000; round++) {
    model m = random_model(4, below(2)), copy = m;
    mos_str s = make(&m), other = mos_str_keep(s);
    for (int step = 0; step < 40; step++) {
      model more = random_model(6, below(3));
      mos_str t = make(&more);
      int32_t number = (int32_t)below(2000) - 1000;
      char digits[16];
      int length = snprintf(digits, sizeof digits, "%d", number);
      bool twice = m.count < 60 && below(8) == 0;
      if (m.count + (twice ? m.count : 0) + more.count + (uint32_t)length > 380) {
        mos_str_drop(t);
        break;
      }
      if (twice) MOS_EXTEND(&s, MOS_S(s), MOS_S(t), MOS_I(number));
      else MOS_EXTEND(&s, MOS_S(t), MOS_I(number));
      if (twice) memcpy(m.at + m.count, m.at, m.count * 4), m.count *= 2;
      memcpy(m.at + m.count, more.at, more.count * 4), m.count += more.count;
      for (int i = 0; i < length; i++) m.at[m.count++] = (mos_char)digits[i];
      mos_str_drop(t);
      is(mos_str_keep(other), &copy, "a shared text");
      is(mos_str_keep(s), &m, "an extended text");
      if (below(4) == 0) mos_str_drop(other), other = mos_str_keep(s), copy = m;
    }
    mos_str_drop(s), mos_str_drop(other);
  }
  report("building");
}

static void says(mos_str given, const char *want) {
  CHECK(given->bytes == strlen(want) && memcmp(given->text, want, given->bytes) == 0, "\"%.*s\" and not \"%s\"", FAKE_TEXT(given), want);
  see_text(given);
  mos_str_drop(given);
}

static void parts(void) {
  static MOS_LITERAL(hi, 2, 2, "hi");
  static MOS_LITERAL(accents, 3, 2, "\xC3\xA9t");
  says(MOS_FORMAT(MOS_S(MOS_STR(hi)), MOS_I(-5), MOS_U(UINT64_MAX), MOS_F(0.1), MOS_C(0x1F600), MOS_B(true), MOS_B(false)), "hi-5184467440737095516150.1\xF0\x9F\x98\x80truefalse");
  says(MOS_FORMAT(MOS_RATIO(0.07), MOS_PX(1.5), MOS_FR(2), MOS_DEG(90), MOS_MS(250), MOS_BYTES(2048)), "7%1.5px2fr90deg250ms2048b");
  says(MOS_FORMAT(MOS_MS(1500), MOS_S(MOS_EMPTY), MOS_MS(60000)), "1500ms60000ms");
  says(mos_str_upper(MOS_STR(accents)), "\xC3\x89T");
  says(mos_str_lower(MOS_STR(hi)), "hi");
  says(mos_str_fixed(2.5, 0, 0), "3");
  says(mos_str_fixed(1.005, 2, 0), "1.00");
  says(mos_str_of_i64(INT64_MIN), "-9223372036854775808");
  says(mos_color_hex(0x11223344), "#11223344");
  says(mos_color_hex(0x112233FF), "#112233");
  mos_str s = mos_str_ascii("#abc", 4);
  mos_opt_u32 c = mos_color_parse(s);
  CHECK(c.has && c.value == 0xAABBCCFF, "color.parse");
  mos_str_drop(s);
  static const unsigned char bad[][4] = {{0x80}, {0xC0, 0x80}, {0xE0, 0x80, 0x80}, {0xED, 0xA0, 0x80}, {0xF4, 0x90, 0x80, 0x80}, {0xF0, 0x80, 0x80, 0x80}, {0xC3}, {0xFF}};
  static const uint32_t sizes[] = {1, 2, 3, 3, 4, 4, 1, 1};
  for (int i = 0; i < 8; i++) {
    mos_bytes b = mos_bytes_new(4);
    memcpy(b->at, bad[i], sizes[i]);
    b->head.count = sizes[i];
    CHECK(!mos_str_from_bytes(b), "text from bytes that aren't UTF-8, %d", i);
    mos_bytes_drop(b);
  }
  CHECK(mos_char_is_letter('g') && !mos_char_is_letter('1') && mos_char_is_letter(0xE9) && mos_char_is_space(0x2003) && !mos_char_is_space('x'), "characters");
  CHECK(mos_char_from_code(0x41).has && !mos_char_from_code(0xD800).has && !mos_char_from_code(-1).has && !mos_char_from_code(0x110000).has, "char.from_code");
  // One allocation per interpolation, and none for appending with room.
#if defined(MOS_COUNT_BLOCKS)
  int64_t before = mos_blocks_made;
  mos_str t = MOS_FORMAT(MOS_S(MOS_STR(hi)), MOS_I(123456), MOS_F(1.25));
  CHECK(mos_blocks_made == before + 1, "an interpolation allocates %d times", (int)(mos_blocks_made - before));
  before = mos_blocks_made;
  for (int i = 0; i < 10000; i++) MOS_EXTEND(&t, MOS_I(i % 10));
  CHECK(mos_blocks_made - before < 60, "appending allocates %d times", (int)(mos_blocks_made - before));
  mos_str_drop(t);
#endif
  report("parts");
}

int main(void) {
  positions();
  building();
  parts();
  NO_BLOCKS_LEFT();
  return 0;
}
