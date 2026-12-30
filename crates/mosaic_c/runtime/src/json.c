// Writing and reading JSON.
#include "mosaic/json.h"

#include <math.h>

// The next character of a name in the way that `names` says, or 0 at its end. `json_name` in `mosaic_ir` has the rule.
static char next_of(uint8_t names, const char *name, const char **at) {
  const char *p = (*at)++;
  char c = *p, next = c ? p[1] : 0;
  bool small = next >= 'a' && next <= 'z', first = p == name;
  if (c == '_' && !first && p[-1] != '_' && (small || (next >= 'A' && next <= 'Z') || (next >= '0' && next <= '9'))) {
    if (names == MOS_NAMES_KEBAB) return '-';
    ++*at;
    return small ? (char)(next - 32) : next;
  }
  return first && names == MOS_NAMES_PASCAL && c >= 'a' && c <= 'z' ? (char)(c - 32) : c;
}

static bool is_named(uint8_t names, const char *name, const char *text, uint32_t bytes) {
  const char *at = name, *end = text + bytes;
  for (char c; (c = next_of(names, name, &at)); text++)
    if (text == end || *text != c) return false;
  return text == end;
}

static mos_str named(uint8_t names, const char *name) {
  size_t length = strlen(name), bytes = 0;
  if (!names) return mos_str_utf8(name, length);
  char *room = mos_alloc(length + 1);
  for (const char *at = name; (room[bytes] = next_of(names, name, &at));) bytes++;
  mos_str s = mos_str_utf8(room, bytes);
  mos_free(room, length + 1);
  return s;
}

// Writing -------------------------------------------------------------------------------------------------------------

static char *more(mos_writer *w, uint32_t bytes) {
  uint32_t used = w->out->bytes;
  if (bytes > w->room - used) {
    uint64_t room = (uint64_t)w->room * 2;
    if (room < (uint64_t)used + bytes) room = (uint64_t)used + bytes;
    if ((uint64_t)used + bytes > MOS_STR_MOST) mos_stop_memory();
    if (room > MOS_STR_MOST) room = MOS_STR_MOST;
    w->out = mos_realloc(w->out, sizeof(mos_text) + w->room, sizeof(mos_text) + (size_t)room);
    w->room = (uint32_t)room;
  }
  w->out->bytes = used + bytes;
  return w->out->text + used;
}

void mos_json_raw(mos_writer *w, const char *text, uint32_t bytes) { memcpy(more(w, bytes), text, bytes); }

void mos_json_begin(mos_writer *w, bool pretty) {
  w->room = 116;
  w->out = mos_alloc(sizeof(mos_text) + w->room);
  w->out->owners = 1, w->out->bytes = 0;
  w->depth = 0, w->pretty = pretty, w->first = true, w->names = MOS_NAMES_SAME;
}

mos_str mos_json_text(mos_writer *w) {
  mos_str s = w->out;
  uint32_t chars = 0;
  for (uint32_t i = 0; i < s->bytes; i++) chars += (s->text[i] & 0xC0) != 0x80;
  if (chars > INT32_MAX) mos_stop_text("list.too_long", "a string is too long", 0);
  s->chars = chars;
  return mos_realloc(s, sizeof(mos_text) + w->room, mos_str_size(s->bytes));
}

static void line(mos_writer *w) {
  if (!w->pretty) return;
  char *p = more(w, 1 + w->depth * 2);
  *p = '\n';
  memset(p + 1, ' ', (size_t)w->depth * 2);
}

void mos_json_item(mos_writer *w) {
  if (!w->first) MOS_JSON_RAW(w, ",");
  w->first = false;
  line(w);
}

#define DEEPEST 1000

void mos_json_open(mos_writer *w, char bracket) {
  if (w->depth == DEEPEST) mos_stop_text("program.too_deep", "a value that is nested more than 1000 deep can't be written as JSON", 0);
  mos_json_raw(w, &bracket, 1);
  w->depth++;
  w->first = true;
}

void mos_json_close(mos_writer *w, char bracket) {
  w->depth--;
  if (!w->first) line(w);
  w->first = false;
  mos_json_raw(w, &bracket, 1);
}

// How many bytes stand for themselves in a string: up to the first `"`, `\` or control character. A few at a time.
static uint32_t ordinary(const char *p, uint32_t bytes) {
  const size_t ones = (size_t)-1 / 255;
  uint32_t i = 0;
  for (; bytes - i >= sizeof(size_t); i += (uint32_t)sizeof(size_t)) {
    size_t w;
    memcpy(&w, p + i, sizeof w);
    size_t quote = w ^ ones * '"', slash = w ^ ones * '\\';
    size_t found = (((quote - ones) & ~quote) | ((slash - ones) & ~slash) | ((w - ones * 32) & ~w)) & ones << 7;
    if (!found) continue;
#if defined(MOS_BUILTINS) && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
    return i + (uint32_t)__builtin_ctzll(found) / 8; // the lowest one is never wrong
#else
    break;
#endif
  }
  while (i < bytes && (unsigned char)p[i] >= 32 && p[i] != '"' && p[i] != '\\') i++;
  return i;
}

static void quoted(mos_writer *w, const char *text, uint32_t bytes) {
  MOS_JSON_RAW(w, "\"");
  uint32_t from = 0;
  for (uint32_t i = 0; (i += ordinary(text + i, bytes - i)) < bytes; i++) {
    unsigned char c = (unsigned char)text[i];
    mos_json_raw(w, text + from, i - from);
    from = i + 1;
    char escape[6] = {'\\', (char)c, '0', '0', (char)('0' + (c >> 4)), "0123456789abcdef"[c & 15]};
    uint32_t length = 2;
    if (c == '\n') escape[1] = 'n';
    else if (c == '\r') escape[1] = 'r';
    else if (c == '\t') escape[1] = 't';
    else if (c < 32) escape[1] = 'u', length = 6;
    mos_json_raw(w, escape, length);
  }
  mos_json_raw(w, text + from, bytes - from);
  MOS_JSON_RAW(w, "\"");
}

static void colon(mos_writer *w) { mos_json_raw(w, ": ", w->pretty ? 2 : 1); }

// A name with its quotes, which needs no escapes.
static void put_named(mos_writer *w, const char *name, uint32_t bytes) {
  char *p = more(w, bytes + 2), *start = p;
  *p++ = '"';
  for (const char *at = name; (*p = next_of(w->names, name, &at));) p++;
  *p++ = '"';
  w->out->bytes -= bytes + 2 - (uint32_t)(p - start);
}

void mos_json_name(mos_writer *w, const char *name, uint32_t bytes) {
  mos_json_item(w);
  if (w->names) {
    put_named(w, name, bytes);
    return colon(w);
  }
  char *p = more(w, bytes + 2);
  p[0] = p[bytes + 1] = '"';
  memcpy(p + 1, name, bytes);
  colon(w);
}

void mos_json_key(mos_writer *w, mos_str key) {
  mos_json_item(w);
  quoted(w, key->text, key->bytes);
  colon(w);
}

bool mos_json_is_field(const mos_writer *w, const char *const *names, uint32_t count, mos_str key) {
  for (uint32_t i = 0; i < count; i++) {
    bool same = strlen(names[i]) == key->bytes && memcmp(names[i], key->text, key->bytes) == 0;
    if (w->names ? is_named(w->names, names[i], key->text, key->bytes) : same) return true;
  }
  return false;
}

static void key_of_digits(mos_writer *w, const char *text, uint32_t bytes) {
  mos_json_item(w);
  quoted(w, text, bytes);
  colon(w);
}
void mos_json_key_i64(mos_writer *w, int64_t key) {
  char text[MOS_NUMBER_ROOM];
  key_of_digits(w, text, mos_write_i64(text, key));
}
void mos_json_key_u64(mos_writer *w, uint64_t key) {
  char text[MOS_NUMBER_ROOM];
  key_of_digits(w, text, mos_write_u64(text, key));
}
void mos_json_key_case(mos_writer *w, const char *name) { mos_json_name(w, name, (uint32_t)strlen(name)); }

void mos_json_str(mos_writer *w, mos_str s) { quoted(w, s->text, s->bytes); }

void mos_json_name_value(mos_writer *w, const char *name) {
  if (w->names) put_named(w, name, (uint32_t)strlen(name));
  else quoted(w, name, (uint32_t)strlen(name));
}

void mos_json_char(mos_writer *w, mos_char c) {
  mos_str s = mos_str_of_char(c);
  mos_json_str(w, s);
  mos_str_drop(s);
}

void mos_json_color(mos_writer *w, uint32_t color) {
  mos_str s = mos_color_hex(color);
  mos_json_str(w, s);
  mos_str_drop(s);
}

void mos_json_f64(mos_writer *w, double x) {
  char text[MOS_NUMBER_ROOM];
  if (isfinite(x)) mos_json_raw(w, text, mos_write_f64(text, x));
  else MOS_JSON_RAW(w, "null");
}
void mos_json_f32(mos_writer *w, float x) {
  char text[MOS_NUMBER_ROOM];
  if (isfinite(x)) mos_json_raw(w, text, mos_write_f32(text, x));
  else MOS_JSON_RAW(w, "null");
}
void mos_json_i64(mos_writer *w, int64_t x) {
  char text[MOS_NUMBER_ROOM];
  mos_json_raw(w, text, mos_write_i64(text, x));
}
void mos_json_u64(mos_writer *w, uint64_t x) {
  char text[MOS_NUMBER_ROOM];
  mos_json_raw(w, text, mos_write_u64(text, x));
}

// Errors --------------------------------------------------------------------------------------------------------------

static bool fail(mos_reader *r, mos_str given) {
  r->error = (mos_json_error){given, MOS_EMPTY};
  return false;
}

bool mos_json_bad(mos_reader *r, const char *message) { return fail(r, mos_str_utf8(message, strlen(message))); }

static bool in_name(mos_reader *r, mos_str given_name) {
  static MOS_LITERAL(dot, 1, 1, ".");
  mos_str rest = r->error.path;
  if (mos_str_is_empty(rest)) {
    r->error.path = given_name;
  } else {
    r->error.path = MOS_FORMAT(MOS_S(given_name), MOS_S(MOS_STR(dot)), MOS_S(rest));
    mos_str_drop(given_name);
    mos_str_drop(rest);
  }
  return false;
}
bool mos_json_in(mos_reader *r, const char *name) { return in_name(r, named(r->names, name)); }
bool mos_json_in_item(mos_reader *r, uint32_t index) { return in_name(r, mos_str_of_i64(index)); }

static bool fail_with(mos_reader *r, const char *before, const char *text, size_t bytes, const char *after) {
  mos_str a = mos_str_utf8(before, strlen(before)), b = mos_str_utf8(text, bytes), c = mos_str_utf8(after, strlen(after));
  fail(r, MOS_FORMAT(MOS_S(a), MOS_S(b), MOS_S(c)));
  mos_str_drop(a), mos_str_drop(b), mos_str_drop(c);
  return false;
}
static bool fail_named(mos_reader *r, const char *before, const char *name, const char *after) {
  mos_str s = named(r->names, name);
  fail_with(r, before, s->text, s->bytes, after);
  mos_str_drop(s);
  return false;
}
bool mos_json_no_field(mos_reader *r, const char *name) { return fail_named(r, "there is no \"", name, "\""), mos_json_in(r, name); }
bool mos_json_no_item(mos_reader *r, uint32_t index) { return mos_json_bad(r, "too few items"), mos_json_in_item(r, index); }
bool mos_json_refused(mos_reader *r, const char *type) { return fail_with(r, "the value isn't a `", type, strlen(type), "`"); }

static const char *kind_at(const mos_reader *r) {
  switch (r->text[r->now.at]) {
    case 'n': return "null";
    case '[': return "a list";
    case '{': return "an object";
    case '"': return "a text";
    case 't':
    case 'f': return "a boolean";
    default: return "a number";
  }
}
static bool expected(mos_reader *r, const char *what) {
  const char *found = kind_at(r);
  mos_str a = mos_str_utf8(what, strlen(what));
  fail_with(r, "expected ", a->text, a->bytes, " but found ");
  mos_str_drop(a);
  mos_str b = mos_str_utf8(found, strlen(found));
  MOS_EXTEND(&r->error.message, MOS_S(b));
  mos_str_drop(b);
  return false;
}

// Checking ------------------------------------------------------------------------------------------------------------

static bool blank(char c) { return c == ' ' || c == '\n' || c == '\r' || c == '\t'; }
static uint32_t skip_blank(const mos_reader *r, uint32_t at) {
  while (at < r->bytes && blank(r->text[at])) at++;
  return at;
}
static bool digit(const mos_reader *r, uint32_t at) { return at < r->bytes && r->text[at] >= '0' && r->text[at] <= '9'; }

static uint32_t hex4(const char *p) {
  uint32_t code = 0;
  for (int i = 0; i < 4; i++) {
    char c = p[i];
    uint32_t value = c >= '0' && c <= '9' ? (uint32_t)(c - '0') : (c | 32) >= 'a' && (c | 32) <= 'f' ? (uint32_t)((c | 32) - 'a' + 10) : 16;
    if (value == 16) return UINT32_MAX;
    code = code << 4 | value;
  }
  return code;
}

// Where the token that starts here ends, or 0 when it is none.
static uint32_t check_string(const mos_reader *r, uint32_t at) {
  for (at++; (at += ordinary(r->text + at, r->bytes - at)) < r->bytes; at++) {
    unsigned char c = (unsigned char)r->text[at];
    if (c == '"') return at + 1;
    if (c < 32 || ++at == r->bytes) return 0;
    c = (unsigned char)r->text[at];
    if (c == 'u') {
      if (r->bytes - at < 5 || hex4(r->text + at + 1) == UINT32_MAX) return 0;
      at += 4;
    } else if (!c || !strchr("\"\\/bfnrt", c)) {
      return 0;
    }
  }
  return 0;
}
static uint32_t check_number(const mos_reader *r, uint32_t at) {
  if (r->text[at] == '-') at++;
  if (!digit(r, at)) return 0;
  if (r->text[at] == '0') at++;
  else while (digit(r, at)) at++;
  if (at < r->bytes && r->text[at] == '.') {
    if (!digit(r, ++at)) return 0;
    while (digit(r, at)) at++;
  }
  if (at < r->bytes && (r->text[at] | 32) == 'e') {
    at++;
    if (at < r->bytes && (r->text[at] == '+' || r->text[at] == '-')) at++;
    if (!digit(r, at)) return 0;
    while (digit(r, at)) at++;
  }
  return at;
}
static uint32_t check_plain(const mos_reader *r, uint32_t at) {
  static const char *const words[] = {"null", "true", "false"};
  if (r->text[at] == '"') return check_string(r, at);
  for (int i = 0; i < 3; i++) {
    size_t n = strlen(words[i]);
    if (r->bytes - at >= n && memcmp(r->text + at, words[i], n) == 0) return at + (uint32_t)n;
  }
  return check_number(r, at);
}

bool mos_json_start(mos_reader *r, mos_str text) {
  *r = (mos_reader){text->text, {0, 0}, NULL, 0, 0, text->bytes, {NULL, NULL}, MOS_NAMES_SAME};
  uint32_t open[DEEPEST], depth = 0, at = skip_blank(r, 0);
  // `value`: one must follow. `start`: directly after a bracket, where the end may follow too.
  bool value = true, start = false;
  r->now.at = at;
  while (value || depth) {
    if (at >= r->bytes) return mos_json_bad(r, "the text ends too early");
    char c = r->text[at];
    mos_json_box *box = depth ? &r->boxes[open[depth - 1]] : NULL;
    bool object = box && r->text[box->end] == '{';
    if (box && c == (object ? '}' : ']') && (start || !value)) {
      box->end = at + 1;
      box->next = r->box_count;
      depth--;
      at++;
      value = false, start = false;
    } else if (!value) {
      if (c != ',') goto bad;
      at++;
      value = true;
    } else {
      if (box) box->count++;
      if (object) {
        uint32_t end = c == '"' ? check_string(r, at) : 0;
        if (!end) goto bad;
        at = skip_blank(r, end);
        if (at >= r->bytes || r->text[at] != ':') goto bad;
        at = skip_blank(r, at + 1);
        if (at >= r->bytes) continue;
        c = r->text[at];
      }
      if (c == '{' || c == '[') {
        if (depth == DEEPEST) return mos_json_bad(r, "lists and objects are nested too deep");
        if (r->box_count == r->box_room) {
          uint32_t room = r->box_room ? r->box_room * 2 : 16;
          r->boxes = r->boxes ? mos_realloc(r->boxes, r->box_room * sizeof *r->boxes, room * sizeof *r->boxes) : mos_alloc(room * sizeof *r->boxes);
          r->box_room = room;
        }
        open[depth++] = r->box_count;
        r->boxes[r->box_count++] = (mos_json_box){at, 0, 0}; // `end` is the start until the end is known
        at++;
        start = true;
      } else {
        uint32_t end = check_plain(r, at);
        if (!end) goto bad;
        at = end;
        value = false, start = false;
      }
    }
    at = skip_blank(r, at);
  }
  if (at == r->bytes) return true;
bad:
  if (at >= r->bytes) return mos_json_bad(r, "the text ends too early");
  uint32_t characters = 1, lines = 1;
  for (uint32_t i = 0; i < at; i++) {
    if (r->text[i] == '\n') lines++, characters = 1;
    else characters += (r->text[i] & 0xC0) != 0x80;
  }
  const char *p = r->text + at;
  mos_str c = mos_str_of_char(mos_char_next(&p));
  static MOS_LITERAL(before, 12, 12, "unexpected '");
  static MOS_LITERAL(line_text, 10, 10, "' in line ");
  static MOS_LITERAL(column, 9, 9, ", column ");
  fail(r, MOS_FORMAT(MOS_S(MOS_STR(before)), MOS_S(c), MOS_S(MOS_STR(line_text)), MOS_I(lines), MOS_S(MOS_STR(column)), MOS_I(characters)));
  mos_str_drop(c);
  return false;
}

void mos_json_stop(mos_reader *r) {
  if (r->boxes) mos_free(r->boxes, r->box_room * sizeof *r->boxes);
  r->boxes = NULL;
}

// Going through the text, which is known to be right ------------------------------------------------------------------

static uint32_t string_end(const mos_reader *r, uint32_t at) {
  for (at++;; at += 2) { // after a `\`
    at += ordinary(r->text + at, r->bytes - at);
    if (r->text[at] == '"') return at + 1;
  }
}
static uint32_t plain_end(const mos_reader *r, uint32_t at) {
  if (r->text[at] == '"') return string_end(r, at);
  while (at < r->bytes && !blank(r->text[at]) && r->text[at] != ',' && r->text[at] != ']' && r->text[at] != '}') at++;
  return at;
}

void mos_json_next(mos_reader *r, mos_spot after) {
  char c = r->text[after.at];
  if (c == '{' || c == '[') {
    const mos_json_box *box = &r->boxes[after.box];
    after = (mos_spot){box->end, box->next};
  } else {
    after.at = plain_end(r, after.at);
  }
  after.at = skip_blank(r, after.at);
  if (after.at < r->bytes && r->text[after.at] == ',') after.at = skip_blank(r, after.at + 1);
  r->now = after;
}

// Into an object or list with something in it.
static const mos_json_box *enter(mos_reader *r) {
  const mos_json_box *box = &r->boxes[r->now.box++];
  r->now.at = skip_blank(r, r->now.at + 1);
  return box;
}

// How many bytes it has, or UINT32_MAX when half of a surrogate pair is in it, which is no character.
static uint32_t unescaped(char *out, const char *p, const char *end) {
  char *start = out;
  for (;;) {
    uint32_t bytes = ordinary(p, (uint32_t)(end - p));
    memcpy(out, p, bytes);
    out += bytes, p += bytes;
    if (p == end) return (uint32_t)(out - start);
    p += 2;
    switch (p[-1]) {
      case 'b': *out++ = '\b'; break;
      case 'f': *out++ = '\f'; break;
      case 'n': *out++ = '\n'; break;
      case 'r': *out++ = '\r'; break;
      case 't': *out++ = '\t'; break;
      case 'u': {
        uint32_t c = hex4(p);
        p += 4;
        if (c >= 0xD800 && c < 0xDC00 && end - p >= 6 && p[0] == '\\' && p[1] == 'u') {
          uint32_t low = hex4(p + 2);
          if (low >= 0xDC00 && low < 0xE000) c = 0x10000 + ((c & 1023) << 10 | (low & 1023)), p += 6;
        }
        if (c >= 0xD800 && c < 0xE000) return UINT32_MAX;
        mos_str s = mos_str_of_char(c);
        memcpy(out, s->text, s->bytes);
        out += s->bytes;
        mos_str_drop(s);
        break;
      }
      default: *out++ = p[-1];
    }
  }
}

// The text of a string, or null when it isn't one.
static mos_str string_at(const mos_reader *r, uint32_t at) {
  const char *p = r->text + at + 1;
  uint32_t bytes = ordinary(p, r->bytes - at - 1);
  if (p[bytes] == '"') return mos_str_utf8(p, bytes);
  bytes = string_end(r, at) - at - 2;
  char *room = mos_alloc(bytes);
  uint32_t left = unescaped(room, p, p + bytes);
  mos_str s = left == UINT32_MAX ? NULL : mos_str_utf8(room, left);
  mos_free(room, bytes);
  return s;
}

static bool string_is(const mos_reader *r, uint32_t at, const char *name) {
  const char *p = r->text + at + 1;
  uint32_t left = r->bytes - at - 1;
  if (r->names) {
    uint32_t bytes = ordinary(p, left);
    if (p[bytes] == '"') return is_named(r->names, name, p, bytes);
    mos_str s = string_at(r, at);
    bool same = s && is_named(r->names, name, s->text, s->bytes);
    if (s) mos_str_drop(s);
    return same;
  }
  size_t length = strlen(name); // names need no escapes
  if (left > length && p[length] == '"' && memcmp(p, name, length) == 0) return true;
  if (p[ordinary(p, left)] == '"') return false;
  mos_str s = string_at(r, at);
  if (!s) return false;
  bool same = length == s->bytes && memcmp(s->text, name, length) == 0;
  mos_str_drop(s);
  return same;
}

void mos_json_value(mos_reader *r, mos_spot entry) {
  r->now = (mos_spot){skip_blank(r, skip_blank(r, string_end(r, entry.at)) + 1), entry.box};
}

bool mos_json_in_entry(mos_reader *r, mos_spot entry) {
  mos_str key = string_at(r, entry.at);
  return key && in_name(r, key);
}

// Values --------------------------------------------------------------------------------------------------------------

static char first(const mos_reader *r) { return r->text[r->now.at]; }
static bool is_number(const mos_reader *r) { return first(r) == '-' || digit(r, r->now.at); }

bool mos_json_null(mos_reader *r) { return first(r) == 'n'; }
char mos_json_kind(const mos_reader *r) {
  char c = first(r);
  return c == 't' || c == 'f' ? 'b' : is_number(r) ? '0' : c;
}

bool mos_json_read_bool(mos_reader *r, bool *out) {
  if (first(r) != 't' && first(r) != 'f') return expected(r, "a boolean");
  *out = first(r) == 't';
  return true;
}

bool mos_json_read_f64(mos_reader *r, double *out) {
  if (!is_number(r)) return expected(r, "a number");
  mos_read_f64(r->text + r->now.at, plain_end(r, r->now.at) - r->now.at, out);
  return true;
}
bool mos_json_read_f32(mos_reader *r, float *out) {
  double x;
  if (!mos_json_read_f64(r, &x)) return false;
  *out = (float)x;
  return true;
}

// The value of digits without their sign, when it is whole and fits.
static bool whole(const char *p, const char *end, uint64_t *out) {
  uint64_t x = 0;
  const char *exponent = p;
  while (exponent < end && (*exponent | 32) != 'e') exponent++;
  // Zeros at the end count only as places.
  const char *last = exponent;
  bool point = memchr(p, '.', (size_t)(exponent - p));
  int64_t zeros = 0;
  while (last > p && (last[-1] == '0' || last[-1] == '.')) {
    if (*--last == '.') point = false, zeros = 0;
    else zeros++;
  }
  if (point) zeros = 0;
  for (bool after = false; p < last; p++) {
    if (*p == '.') {
      after = true;
      continue;
    }
    uint32_t digit = (uint32_t)(*p - '0');
    if (x > (UINT64_MAX - digit) / 10) return false;
    x = x * 10 + digit;
    zeros -= after;
  }
  if (exponent < end) {
    int64_t power = 0;
    bool down = *++exponent == '-';
    for (exponent += down || *exponent == '+'; exponent < end; exponent++)
      if (power < INT64_MAX / 100) power = power * 10 + (*exponent - '0');
    zeros += down ? -power : power;
  }
  *out = x;
  if (x == 0) return true;
  if (zeros < 0) return false;
  for (; zeros; zeros--) {
    if (x > UINT64_MAX / 10) return false;
    x *= 10;
  }
  *out = x;
  return true;
}

static bool read_int(mos_reader *r, uint64_t below, uint64_t above, uint64_t *out) {
  if (!is_number(r)) return expected(r, "a number");
  const char *p = r->text + r->now.at, *end = r->text + plain_end(r, r->now.at);
  bool negative = *p == '-';
  uint64_t x;
  if (!whole(p + negative, end, &x) || x > (negative ? below : above)) return fail_with(r, "", p, (size_t)(end - p), " isn't a whole number that fits");
  *out = negative ? 0 - x : x;
  return true;
}
bool mos_json_read_int_in(mos_reader *r, int64_t least, int64_t greatest, int64_t *out) {
  uint64_t x;
  if (!read_int(r, 0 - (uint64_t)least, (uint64_t)greatest, &x)) return false;
  *out = (int64_t)x;
  return true;
}
bool mos_json_read_u64(mos_reader *r, uint64_t *out) { return read_int(r, 0, UINT64_MAX, out); }

static bool no_key(mos_reader *r, mos_str given) {
  fail_with(r, "the key \"", given->text, given->bytes, "\" isn't a whole number that fits");
  mos_str_drop(given);
  return false;
}
bool mos_json_read_key_in(mos_reader *r, int64_t least, int64_t greatest, int64_t *out) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  if (!mos_read_i64(s->text, s->bytes, least, greatest, out)) return no_key(r, s);
  mos_str_drop(s);
  return true;
}
bool mos_json_read_key_u64(mos_reader *r, uint64_t *out) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  const char *p = s->text, *end = p + s->bytes;
  bool negative = p < end && *p == '-', ok = true;
  if (p < end && (*p == '-' || *p == '+')) p++;
  if (p == end) return no_key(r, s);
  for (uint64_t x = *out = 0; p < end && ok; p++, x = *out) {
    uint32_t digit = (uint32_t)(unsigned char)*p - '0';
    ok = digit < 10 && x <= (UINT64_MAX - digit) / 10 && !(negative && digit);
    *out = x * 10 + digit;
  }
  if (!ok) return no_key(r, s);
  mos_str_drop(s);
  return true;
}

bool mos_json_read_str(mos_reader *r, mos_str *out) {
  if (first(r) != '"') return expected(r, "a text");
  *out = string_at(r, r->now.at);
  return *out || mos_json_bad(r, "the text has half of a character in it");
}

bool mos_json_read_char(mos_reader *r, mos_char *out) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  bool one = s->chars == 1;
  if (one) {
    const char *p = s->text;
    *out = mos_char_next(&p);
  }
  mos_str_drop(s);
  return one || mos_json_bad(r, "expected one character");
}

bool mos_json_read_color(mos_reader *r, uint32_t *out) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  mos_opt_u32 color = mos_color_parse(s);
  if (!color.has) fail_with(r, "\"", s->text, s->bytes, "\" isn't a color such as \"#ff8000\"");
  mos_str_drop(s);
  *out = color.value;
  return color.has;
}

bool mos_json_fields(mos_reader *r, const char *const *names, uint32_t count, mos_spot *at) {
  if (first(r) != '{') return expected(r, "an object");
  for (uint32_t i = 0; i < count; i++) at[i] = (mos_spot){MOS_MISSING, 0};
  mos_spot *order = &at[count]; // the next one, and whether they are in the order of the struct, as usual
  *order = (mos_spot){0, true};
  uint32_t entries = enter(r)->count, likely = 0;
  for (; entries; entries--) {
    uint32_t key = r->now.at, i = 0;
    mos_json_value(r, r->now);
    // Usually in the order of the struct.
    if (likely < count && string_is(r, key, names[likely])) i = likely;
    else while (i < count && !string_is(r, key, names[i])) i++;
    if (i < likely) order->box = false;
    if (i < count) at[i] = r->now, likely = i + 1;
    mos_json_next(r, r->now);
  }
  return true;
}

uint32_t mos_json_field(mos_reader *r, mos_spot *at, uint32_t count) {
  mos_spot *order = &at[count];
  uint32_t next = order->at;
  if (order->box) {
    while (next < count && at[next].at == MOS_MISSING) next++;
    order->at = next + 1;
  } else {
    next = count;
    for (uint32_t i = 0; i < count; i++)
      if (at[i].at != MOS_MISSING && !mos_json_has(at[i]) && (next == count || at[i].at < at[next].at)) next = i;
  }
  if (next >= count) return count;
  r->now = at[next];
  at[next].box |= MOS_JSON_READ;
  return next;
}
bool mos_json_in_field(mos_reader *r, const char *const *names, mos_spot *at, uint32_t i) {
  at[i].box = 0;
  return mos_json_in(r, names[i]);
}

bool mos_json_fields_and_rest(mos_reader *r, const char *const *names, uint32_t count, mos_spot *at, mos_json_rest *rest) {
  mos_spot object = r->now;
  if (!mos_json_fields(r, names, count, at)) return false;
  r->now = object;
  rest->left = enter(r)->count;
  rest->next = rest->entry = r->now;
  rest->entries = NULL;
  return true;
}

uint32_t mos_json_entry(mos_reader *r, const char *const *names, mos_spot *at, uint32_t count, mos_json_rest *rest) {
  while (rest->left) {
    rest->left--;
    rest->entry = rest->next;
    mos_json_value(r, rest->entry);
    mos_spot value = r->now;
    mos_json_next(r, value);
    rest->next = r->now;
    uint32_t i = 0;
    while (i < count && !string_is(r, rest->entry.at, names[i])) i++;
    if (i == count) return r->now = rest->entry, count;
    // Of several with this name the last one counts.
    if (at[i].at != value.at) continue;
    r->now = value;
    at[i].box |= MOS_JSON_READ;
    return i;
  }
  return count + 1;
}

static bool no_case(mos_reader *r, uint32_t at) {
  mos_str s = string_at(r, at);
  if (!s) return mos_json_bad(r, "the text has half of a character in it");
  fail_with(r, "there is no case \"", s->text, s->bytes, "\"");
  mos_str_drop(s);
  return false;
}

bool mos_json_read_case(mos_reader *r, const char *const *names, uint32_t count, uint8_t *out) {
  if (first(r) != '"') return expected(r, "a text");
  for (uint32_t i = 0; i < count; i++)
    if (string_is(r, r->now.at, names[i])) return *out = (uint8_t)i, true;
  return no_case(r, r->now.at);
}

bool mos_json_read_variant(mos_reader *r, const mos_json_case *cases, uint32_t count, uint8_t *out) {
  bool payload = first(r) == '{';
  if (!payload && first(r) != '"') return expected(r, "a text or an object");
  uint32_t entries = payload ? enter(r)->count : 0;
  if (payload && !entries) return mos_json_bad(r, "the object is empty");
  mos_spot key = r->now;
  const mos_json_case *c = cases;
  while (c < cases + count && !string_is(r, key.at, c->name)) c++;
  if (c == cases + count) return no_case(r, key.at);
  if (c->payload != payload) return fail_named(r, "\"", c->name, payload ? "\" has no values, so it is written as a text" : "\" needs values");
  *out = (uint8_t)(c - cases);
  if (!payload) return true;
  // Of several with this name the last one counts.
  for (mos_spot value = {0, 0};; entries--) {
    if (!entries) return r->now = value, true;
    bool same = string_is(r, r->now.at, c->name);
    mos_json_value(r, r->now);
    if (same) value = r->now;
    mos_json_next(r, r->now);
  }
}

bool mos_json_list(mos_reader *r, uint32_t *count) {
  if (first(r) != '[') return expected(r, "a list");
  *count = enter(r)->count;
  return true;
}

bool mos_json_tuple(mos_reader *r, uint32_t count, mos_spot *at) {
  uint32_t items = 0;
  if (!mos_json_list(r, &items)) return false;
  for (uint32_t i = 0; i < count; i++) {
    at[i] = i < items ? r->now : (mos_spot){MOS_MISSING, 0};
    if (i < items) mos_json_next(r, r->now);
  }
  return true;
}

bool mos_json_dict(mos_reader *r, uint32_t *count) {
  if (first(r) != '{') return expected(r, "an object");
  *count = enter(r)->count;
  return true;
}

// What counts of an object with entries that have the same key, looked for when a value can't be read.
typedef struct entry_place {
  mos_spot last;
  enum { NEW, READ, WRONG } state; // of the last one's value
} entry_place;
MOS_MAP(places, mos_str, entry_place, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP, MOS_NOTHING, MOS_NOTHING)
struct mos_json_entries {
  places all;
  bool numbers;
};

// "+01" is the same number as "1".
static mos_str key_at(const mos_reader *r, uint32_t at, bool number) {
  mos_str s = string_at(r, at);
  if (!s || !number) return s;
  const char *p = s->text, *end = p + s->bytes;
  bool minus = p < end && *p == '-';
  if (p < end && (*p == '-' || *p == '+')) p++;
  while (p + 1 < end && *p == '0') p++;
  if (p < end && *p == '0') minus = false;
  char *text = mos_alloc(s->bytes + 1);
  text[0] = '-';
  memcpy(text + minus, p, (size_t)(end - p));
  mos_str plain = mos_str_utf8(text, (size_t)(end - p) + minus);
  mos_free(text, s->bytes + 1);
  mos_str_drop(s);
  return plain;
}
static entry_place *place_of(mos_reader *r, mos_json_entries *entries, mos_spot entry) {
  mos_str key = key_at(r, entry.at, entries->numbers);
  bool found; // always: each key was put in
  entry_place *place = places_open(&entries->all, key, &found);
  mos_str_drop(key);
  return place;
}

bool mos_json_counts(mos_reader *r, mos_json_entries *entries, mos_spot entry) {
  if (entries) {
    entry_place *place = place_of(r, entries, entry);
    if (place->state == READ || (place->state == WRONG && place->last.at != entry.at)) return false;
    place->state = READ;
    entry = place->last;
  }
  mos_json_value(r, entry);
  return true;
}

bool mos_json_excused(mos_reader *r, mos_json_entries **entries, mos_spot entry, uint32_t left, bool numbers) {
  if (*entries) {
    place_of(r, *entries, entry)->state = WRONG;
  } else {
    mos_json_entries *e = *entries = mos_alloc(sizeof *e);
    *e = (mos_json_entries){places_new(0), numbers};
    r->now = entry;
    for (;; left--) {
      mos_spot place = r->now;
      mos_str key = key_at(r, place.at, numbers);
      if (key) places_put(&e->all, key, (entry_place){place, NEW}), mos_str_drop(key);
      if (!left) break;
      mos_json_value(r, place);
      mos_json_next(r, r->now);
    }
  }
  if (place_of(r, *entries, entry)->last.at == entry.at) return false;
  mos_str_drop(r->error.message), mos_str_drop(r->error.path);
  r->error = (mos_json_error){NULL, NULL};
  return true;
}

void mos_json_entries_drop(mos_json_entries *entries) {
  if (!entries) return;
  places_drop(entries->all);
  mos_free(entries, sizeof *entries);
}
