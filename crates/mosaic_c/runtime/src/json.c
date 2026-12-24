// Writing and reading JSON.
#include "mosaic/json.h"

#include <math.h>

// Writing -------------------------------------------------------------------------------------------------------------

static char *more(mos_writer *w, uint32_t bytes) {
  uint32_t used = w->out->bytes;
  if (bytes > w->room - used) {
    uint64_t room = (uint64_t)w->room * 2;
    if (room < (uint64_t)used + bytes) room = (uint64_t)used + bytes;
    if (room > UINT32_MAX - 64) mos_stop_text("list.too_long", "a string is too long", 0);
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
  w->depth = 0, w->pretty = pretty, w->first = true;
}

mos_str mos_json_text(mos_writer *w) {
  mos_str s = w->out;
  uint32_t chars = 0;
  for (uint32_t i = 0; i < s->bytes; i++) chars += (s->text[i] & 0xC0) != 0x80;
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

void mos_json_open(mos_writer *w, char bracket) {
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

static void quoted(mos_writer *w, const char *text, uint32_t bytes) {
  MOS_JSON_RAW(w, "\"");
  uint32_t from = 0;
  for (uint32_t i = 0; i < bytes; i++) {
    unsigned char c = (unsigned char)text[i];
    if (c >= 32 && c != '"' && c != '\\') continue;
    mos_json_raw(w, text + from, i - from);
    from = i + 1;
    static const char names[] = "btn\0fr"; // of 8 to 13
    char escape[6] = {'\\', (char)c, '0', '0', (char)('0' + (c >> 4)), "0123456789abcdef"[c & 15]};
    if (c >= 32) {
      mos_json_raw(w, escape, 2);
    } else if (c >= 8 && c <= 13 && c != 11) {
      escape[1] = names[c - 8];
      mos_json_raw(w, escape, 2);
    } else {
      escape[1] = 'u';
      mos_json_raw(w, escape, 6);
    }
  }
  mos_json_raw(w, text + from, bytes - from);
  MOS_JSON_RAW(w, "\"");
}

static void colon(mos_writer *w) { mos_json_raw(w, ": ", w->pretty ? 2 : 1); }

void mos_json_name(mos_writer *w, const char *name, uint32_t bytes) {
  mos_json_item(w);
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

void mos_json_str(mos_writer *w, mos_str s) { quoted(w, s->text, s->bytes); }

void mos_json_name_value(mos_writer *w, const char *name) { quoted(w, name, (uint32_t)strlen(name)); }

void mos_json_char(mos_writer *w, mos_char c) {
  mos_str s = mos_str_of_char(c);
  mos_json_str(w, s);
  mos_str_drop(s);
}

void mos_json_f64(mos_writer *w, double x) {
  char text[MOS_NUMBER_ROOM];
  if (isfinite(x)) mos_json_raw(w, text, mos_write_f64(text, x));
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

bool mos_json_in_key(mos_reader *r, mos_str given_name) {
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
bool mos_json_in(mos_reader *r, const char *name) { return mos_json_in_key(r, mos_str_utf8(name, strlen(name))); }
bool mos_json_in_item(mos_reader *r, uint32_t index) { return mos_json_in_key(r, mos_str_of_i64(index)); }

static bool fail_with(mos_reader *r, const char *before, const char *text, size_t bytes, const char *after) {
  mos_str a = mos_str_utf8(before, strlen(before)), b = mos_str_utf8(text, bytes), c = mos_str_utf8(after, strlen(after));
  fail(r, MOS_FORMAT(MOS_S(a), MOS_S(b), MOS_S(c)));
  mos_str_drop(a), mos_str_drop(b), mos_str_drop(c);
  return false;
}
bool mos_json_no_field(mos_reader *r, const char *name) { return fail_with(r, "there is no \"", name, strlen(name), "\""); }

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
  for (at++; at < r->bytes; at++) {
    unsigned char c = (unsigned char)r->text[at];
    if (c == '"') return at + 1;
    if (c < 32) return 0;
    if (c != '\\') continue;
    if (++at == r->bytes) return 0;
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

#define DEEPEST 1000

bool mos_json_start(mos_reader *r, mos_str text) {
  *r = (mos_reader){text->text, {0, 0}, NULL, 0, 0, text->bytes, {NULL, NULL}};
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
  static MOS_LITERAL(before, 12, 12, "unexpected \"");
  static MOS_LITERAL(line_text, 10, 10, "\" in line ");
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
  for (at++; r->text[at] != '"'; at++)
    if (r->text[at] == '\\') at++;
  return at + 1;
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

static uint32_t unescaped(char *out, const char *p, const char *end) {
  char *start = out;
  while (p < end) {
    if (*p != '\\') {
      *out++ = *p++;
      continue;
    }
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
        if (c >= 0xD800 && c < 0xE000) c = 0xFFFD; // half of a pair is no character
        mos_str s = mos_str_of_char(c);
        memcpy(out, s->text, s->bytes);
        out += s->bytes;
        mos_str_drop(s);
        break;
      }
      default: *out++ = p[-1];
    }
  }
  return (uint32_t)(out - start);
}

static mos_str string_at(const mos_reader *r, uint32_t at) {
  const char *p = r->text + at + 1;
  uint32_t bytes = string_end(r, at) - at - 2;
  if (!memchr(p, '\\', bytes)) return mos_str_utf8(p, bytes);
  char *room = mos_alloc(bytes);
  mos_str s = mos_str_utf8(room, unescaped(room, p, p + bytes));
  mos_free(room, bytes);
  return s;
}

static bool string_is(const mos_reader *r, uint32_t at, const char *name) {
  const char *p = r->text + at + 1;
  uint32_t bytes = string_end(r, at) - at - 2;
  if (!memchr(p, '\\', bytes)) return strlen(name) == bytes && memcmp(p, name, bytes) == 0;
  mos_str s = string_at(r, at);
  bool same = strlen(name) == s->bytes && memcmp(s->text, name, s->bytes) == 0;
  mos_str_drop(s);
  return same;
}

// From a key to its value.
static void pass_key(mos_reader *r) { r->now.at = skip_blank(r, skip_blank(r, string_end(r, r->now.at)) + 1); }

// Values --------------------------------------------------------------------------------------------------------------

static char first(const mos_reader *r) { return r->text[r->now.at]; }
static bool is_number(const mos_reader *r) { return first(r) == '-' || digit(r, r->now.at); }

bool mos_json_null(mos_reader *r) { return first(r) == 'n'; }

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

static bool no_int(mos_reader *r, double x) {
  char text[MOS_NUMBER_ROOM];
  uint32_t bytes = mos_write_f64(text, x);
  return fail_with(r, "", text, bytes, " is not a whole number that fits");
}

bool mos_json_read_i64(mos_reader *r, int64_t least, int64_t greatest, int64_t *out) {
  if (!is_number(r)) return expected(r, "a number");
  if (mos_read_i64(r->text + r->now.at, plain_end(r, r->now.at) - r->now.at, least, greatest, out)) return true;
  // Written like `1e3` or `5.0`, perhaps.
  double x;
  mos_json_read_f64(r, &x);
  if (!(x >= -0x1p63 && x < 0x1p63) || x != (double)(int64_t)x || (int64_t)x < least || (int64_t)x > greatest) return no_int(r, x);
  *out = (int64_t)x;
  return true;
}
bool mos_json_read_i32(mos_reader *r, int32_t *out) {
  int64_t x;
  if (!mos_json_read_i64(r, INT32_MIN, INT32_MAX, &x)) return false;
  *out = (int32_t)x;
  return true;
}
bool mos_json_read_u64(mos_reader *r, uint64_t *out) {
  if (!is_number(r)) return expected(r, "a number");
  uint32_t at = r->now.at, end = plain_end(r, at);
  uint64_t sum = 0;
  for (; at < end; at++) {
    uint64_t next = digit(r, at) ? (uint64_t)(r->text[at] - '0') : 10;
    if (next == 10 || sum > (UINT64_MAX - next) / 10) break;
    sum = sum * 10 + next;
  }
  if (at < end) {
    double x;
    mos_json_read_f64(r, &x);
    if (!(x >= 0 && x < 0x1p64) || x != (double)(uint64_t)x) return no_int(r, x);
    sum = (uint64_t)x;
  }
  *out = sum;
  return true;
}

bool mos_json_read_str(mos_reader *r, mos_str *out) {
  if (first(r) != '"') return expected(r, "a text");
  *out = string_at(r, r->now.at);
  return true;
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

bool mos_json_fields(mos_reader *r, const char *const *names, uint32_t count, mos_spot *at) {
  if (first(r) != '{') return expected(r, "an object");
  for (uint32_t i = 0; i < count; i++) at[i] = (mos_spot){MOS_MISSING, 0};
  uint32_t entries = enter(r)->count, likely = 0;
  for (; entries; entries--) {
    uint32_t key = r->now.at, i = 0;
    pass_key(r);
    // Usually in the order of the struct.
    if (likely < count && string_is(r, key, names[likely])) i = likely;
    else while (i < count && !string_is(r, key, names[i])) i++;
    if (i < count) at[i] = r->now, likely = i + 1;
    mos_json_next(r, r->now);
  }
  return true;
}

static bool find_case(mos_reader *r, uint32_t at, const char *const *names, uint32_t count, uint8_t *out) {
  for (uint32_t i = 0; i < count; i++)
    if (string_is(r, at, names[i])) {
      *out = (uint8_t)i;
      return true;
    }
  mos_str s = string_at(r, at);
  fail_with(r, "there is no case \"", s->text, s->bytes, "\"");
  mos_str_drop(s);
  return false;
}

bool mos_json_read_case(mos_reader *r, const char *const *names, uint32_t count, uint8_t *out) {
  return first(r) == '"' ? find_case(r, r->now.at, names, count, out) : expected(r, "a text");
}

bool mos_json_read_variant(mos_reader *r, const char *const *names, uint32_t count, uint8_t *out, bool *payload) {
  *payload = first(r) == '{';
  if (first(r) == '"') return find_case(r, r->now.at, names, count, out);
  if (!*payload) return expected(r, "an object");
  if (!enter(r)->count) return mos_json_bad(r, "the object is empty");
  uint32_t key = r->now.at;
  pass_key(r);
  return find_case(r, key, names, count, out);
}
bool mos_json_no_payload(mos_reader *r, const char *name) { return fail_with(r, "\"", name, strlen(name), "\" needs values"); }

bool mos_json_list(mos_reader *r, uint32_t *count) {
  if (first(r) != '[') return expected(r, "a list");
  *count = enter(r)->count;
  return true;
}

bool mos_json_tuple(mos_reader *r, uint32_t count, mos_spot *at) {
  uint32_t items = 0;
  if (!mos_json_list(r, &items)) return false;
  for (uint32_t i = 0; i < count; i++) {
    if (i == items) {
      mos_json_bad(r, "too few items");
      return mos_json_in_item(r, i);
    }
    at[i] = r->now;
    mos_json_next(r, r->now);
  }
  return true;
}

bool mos_json_dict(mos_reader *r, uint32_t *count) {
  if (first(r) != '{') return expected(r, "an object");
  *count = enter(r)->count;
  return true;
}

mos_str mos_json_entry(mos_reader *r) {
  mos_str key = string_at(r, r->now.at);
  pass_key(r);
  return key;
}

bool mos_json_again(mos_reader *r, mos_str key, mos_spot at, uint32_t left) {
  mos_spot last = {MOS_MISSING, 0};
  for (mos_json_next(r, at); left; left--) {
    mos_str other = mos_json_entry(r);
    if (mos_str_eq(other, key)) last = r->now;
    mos_str_drop(other);
    mos_json_next(r, r->now);
  }
  if (!mos_json_go(r, last)) return false;
  mos_str_drop(r->error.message), mos_str_drop(r->error.path);
  r->error = (mos_json_error){NULL, NULL};
  return true;
}
