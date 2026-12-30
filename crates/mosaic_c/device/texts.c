// Numbers, dates and times in the languages of the program, as `mosaic_locale` writes them: this reads the same tables, which the compiler has put
// into the program with only what it uses. Lines of a table are fields with `|` between them, and the first letter says what they are for.
#include <string.h>

#include "board.h"
#include "mosaic/program.h"

typedef struct piece { const char *at; size_t bytes; } piece;
typedef struct table {
  piece base, regions; // the lines of the language, and those that begin with `@` and what changes there
  piece region;        // `AT` in `de-AT`, or nothing
  char zero[5];        // the first digit of the language, if it isn't 0
} table;

static bool is_same(piece a, const char *b, size_t bytes) { return a.bytes == bytes && !memcmp(a.at, b, bytes); }

// Takes off what stands before `mark`, and the mark too. Everything if it isn't there.
static piece take(piece *from, char mark) {
  const char *end = from->bytes ? memchr(from->at, mark, from->bytes) : NULL;
  piece first = {from->at, end ? (size_t)(end - from->at) : from->bytes};
  size_t gone = first.bytes + (end ? 1 : 0);
  from->at += gone, from->bytes -= gone;
  return first;
}
static piece nth(piece fields, uint32_t index) {
  while (index-- && fields.bytes) take(&fields, '|');
  return take(&fields, '|');
}

static bool is_letter(char c) { return (c | 32) >= 'a' && (c | 32) <= 'z'; }
static piece region_of(piece tag) {
  take(&tag, '-');
  while (tag.bytes) {
    piece part = take(&tag, '-');
    if (part.bytes < 2) break;
    if ((part.bytes == 2 && is_letter(part.at[0]) && is_letter(part.at[1])) || (part.bytes == 3 && !is_letter(part.at[0]))) return part;
  }
  return (piece){"", 0};
}

// The lines of the regions that follow the one where this region is, and in `above` the region that it goes by otherwise.
static piece lines_of(piece regions, piece region, piece *above) {
  bool is_it = false;
  *above = (piece){"", 0};
  while (regions.bytes) {
    piece rest = regions, line = take(&regions, '\n');
    if (!line.bytes || *line.at != '@') {
      if (is_it) return rest;
      continue;
    }
    if (is_it) break;
    line.at++, line.bytes--;
    piece names = take(&line, '<');
    while (names.bytes && !is_it) {
      piece name = take(&names, ' ');
      is_it = is_same(name, region.at, region.bytes);
    }
    if (is_it) *above = line;
  }
  return (piece){"", 0};
}

static piece field(const table *t, char part, uint32_t index) {
  piece region = t->region;
  for (int depth = 0; depth < 5 && region.bytes; depth++) {
    piece above, lines = lines_of(t->regions, region, &above);
    while (lines.bytes && *lines.at != '@') {
      piece line = take(&lines, '\n');
      if (!line.bytes || *line.at != part || !memchr(line.at, '=', line.bytes)) continue;
      line.at++, line.bytes--;
      piece name = take(&line, '=');
      if (!name.bytes) return nth(line, index);
      uint32_t number = 0;
      for (size_t i = 0; i < name.bytes; i++) number = name.at[i] >= '0' && name.at[i] <= '9' ? number * 10 + (uint32_t)(name.at[i] - '0') : 1000;
      if (number == index) return line;
    }
    region = above;
  }
  for (piece lines = t->base; lines.bytes;) {
    piece line = take(&lines, '\n');
    if (line.bytes && *line.at == part) return line.at++, line.bytes--, nth(line, index);
  }
  return (piece){"", 0};
}
static piece field_or(const table *t, char part, char other, uint32_t index) {
  piece own = field(t, part, index);
  return own.bytes ? own : field(t, other, index);
}

// The table for a tag, or for the same language in another region, or the first one. Gives the tag that it goes by.
static piece find(mos_str languages, piece tag, table *t) {
  piece rest = {languages->text, languages->bytes}, language = tag, chosen = {"", 0};
  language = take(&language, '-');
  int best = -1;
  while (rest.bytes) {
    piece line = take(&rest, '\n');
    if (!line.bytes || *line.at != '=') continue;
    piece own = {line.at + 1, line.bytes - 1}, first = own, body = rest;
    first = take(&first, '-');
    int fits = is_same(own, tag.at, tag.bytes) ? 2 : is_same(first, language.at, language.bytes) ? 1 : 0;
    if (fits <= best) continue;
    best = fits, chosen = fits ? tag : own, *t = (table){.base = body, .region = region_of(fits ? tag : own)};
  }
  // It ends where the next one begins, and the regions follow the language.
  piece body = t->base;
  t->base.bytes = 0;
  bool is_region = false;
  while (body.bytes && *body.at != '=') {
    if (*body.at == '@' && !is_region) is_region = true, t->regions.at = body.at;
    piece line = take(&body, '\n');
    size_t end = (size_t)(line.at + line.bytes - (is_region ? t->regions.at : t->base.at));
    if (is_region) t->regions.bytes = end;
    else t->base.bytes = end;
  }
  piece zero = field(t, 'n', 4);
  if (zero.bytes && zero.bytes < sizeof t->zero) memcpy(t->zero, zero.at, zero.bytes);
  return chosen;
}
static table table_for(mos_str tag, mos_str languages) {
  table t = {.base = {"", 0}, .regions = {"", 0}, .region = {"", 0}};
  find(languages, (piece){tag->text, tag->bytes}, &t);
  return t;
}

// What is written, piece by piece.
typedef struct line { char *at; size_t bytes, room; } line;
static void put(line *to, piece p) {
  if (to->bytes + p.bytes > to->room) {
    size_t room = (to->bytes + p.bytes) * 2 + 32;
    char *more = mos_alloc(room);
    if (to->bytes) memcpy(more, to->at, to->bytes);
    if (to->at) mos_free(to->at, to->room);
    to->at = more, to->room = room;
  }
  if (p.bytes) memcpy(to->at + to->bytes, p.at, p.bytes), to->bytes += p.bytes;
}
static void put_digit(line *to, const table *t, char digit) {
  char own[5];
  size_t bytes = strlen(t->zero);
  // Digits of all languages follow each other, and the last byte has room for ten.
  if (bytes) memcpy(own, t->zero, bytes), own[bytes - 1] = (char)(own[bytes - 1] + digit - '0');
  else own[0] = digit, bytes = 1;
  put(to, (piece){own, bytes});
}
static mos_str done(line *l) {
  mos_str s = mos_str_utf8(l->at ? l->at : "", l->bytes);
  if (l->at) mos_free(l->at, l->room);
  return s;
}

// Numbers -------------------------------------------------------------------------------------------------------------

typedef struct number { bool is_negative, is_plain; piece whole, fraction, all; } number;
static bool are_digits(piece p) {
  for (size_t i = 0; i < p.bytes; i++) {
    if (p.at[i] < '0' || p.at[i] > '9') return false;
  }
  return p.bytes > 0;
}
static number number_of(piece text) {
  number n = {.is_negative = text.bytes && *text.at == '-'};
  if (n.is_negative) text.at++, text.bytes--;
  n.all = text;
  bool has_point = text.bytes && memchr(text.at, '.', text.bytes);
  n.whole = take(&text, '.'), n.fraction = text;
  n.is_plain = are_digits(n.whole) && (!has_point || are_digits(n.fraction));
  return n;
}

static void put_number(line *to, const table *t, const number *n) {
  if (!n->is_plain) {
    put(to, is_same(n->all, "Infinity", 8) ? (piece){"∞", 3} : n->all);
    return;
  }
  piece group = field(t, 'n', 1), least = field(t, 'n', 6);
  size_t second = is_same(field(t, 'n', 5), "2", 1) ? 2 : 3, whole = n->whole.bytes;
  bool is_grouped = whole >= 3 + (are_digits(least) ? (size_t)(*least.at - '0') : 1);
  for (size_t i = 0; i < whole; i++) {
    size_t left = whole - i;
    if (is_grouped && i && left >= 3 && (left - 3) % second == 0) put(to, group);
    put_digit(to, t, n->whole.at[i]);
  }
  if (n->fraction.bytes) put(to, field(t, 'n', 0));
  for (size_t i = 0; i < n->fraction.bytes; i++) put_digit(to, t, n->fraction.at[i]);
}

mos_str mos_decimal(double value, int32_t digits) {
  mos_str fixed = mos_str_fixed(value, digits < 0 ? 0 : digits > 100 ? 100 : digits, 0);
  size_t bytes = fixed->bytes;
  if (!memchr(fixed->text, '.', bytes)) return fixed;
  while (fixed->text[bytes - 1] == '0') bytes--;
  if (fixed->text[bytes - 1] == '.') bytes--;
  mos_str s = mos_str_ascii(fixed->text, bytes);
  mos_str_drop(fixed);
  return s;
}

mos_str mos_number_text(mos_str text, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  number n = number_of((piece){text->text, text->bytes});
  line out = {0};
  if (n.is_negative) put(&out, field(&t, 'n', 2));
  put_number(&out, &t, &n);
  return done(&out);
}

mos_str mos_percent_text(mos_str text, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  number n = number_of((piece){text->text, text->bytes});
  line moved = {0};
  if (n.is_plain) { // the point goes two places to the right
    put(&moved, n.whole);
    for (size_t i = 0; i < 2; i++) put(&moved, i < n.fraction.bytes ? (piece){n.fraction.at + i, 1} : (piece){"0", 1});
    size_t zeros = 0;
    while (zeros + 1 < moved.bytes && moved.at[zeros] == '0') zeros++;
    n.whole = (piece){moved.at + zeros, moved.bytes - zeros};
    if (n.fraction.bytes > 2) n.fraction.at += 2, n.fraction.bytes -= 2;
    else n.fraction.bytes = 0;
  }
  // `# %`, or with another pattern for negative numbers behind a `;`.
  piece own = field(&t, 'n', 7), pattern = take(&own, ';'), minus = field(&t, 'n', 2);
  line out = {0};
  if (n.is_negative && own.bytes) pattern = own;
  else if (n.is_negative) put(&out, minus);
  for (size_t i = 0; i < pattern.bytes; i++) {
    char c = pattern.at[i];
    if (c == '#') put_number(&out, &t, &n);
    else if (c == '%') put(&out, field(&t, 'n', 3));
    else if (c == '-' && n.is_negative && own.bytes) put(&out, minus);
    else put(&out, (piece){pattern.at + i, 1});
  }
  if (moved.at) mos_free(moved.at, moved.room);
  return done(&out);
}

// Dates and times -----------------------------------------------------------------------------------------------------

typedef struct moment { bool has_date, has_time; int year, month, day, hour, minute, second; } moment;

static int within(int x, int low, int high) { return x < low ? low : x > high ? high : x; }
static moment date_of(int year, int month, int day) {
  return (moment){.has_date = true, .year = year, .month = within(month, 1, 12), .day = within(day, 1, 31)};
}
static moment time_of(int hour, int minute, int second) {
  return (moment){.has_time = true, .hour = within(hour, 0, 23), .minute = within(minute, 0, 59), .second = within(second, 0, 59)};
}
// From 0 for a Monday.
static uint32_t weekday_of(const moment *m) {
  // A year that begins in March has its leap day at the end, and all days repeat after 400 years.
  int year = (m->year - (m->month < 3)) % 400, month = (m->month + 9) % 12;
  if (year < 0) year += 400;
  return (uint32_t)(year * 365 + year / 4 - year / 100 + (153 * month + 2) / 5 + m->day + 1) % 7;
}

static void put_int(line *to, const table *t, int value, uint32_t digits) {
  char text[12];
  uint32_t count = 0, left = value < 0 ? 0u - (uint32_t)value : (uint32_t)value;
  do text[count++] = (char)('0' + left % 10), left /= 10; while (left);
  uint32_t bytes = count + (value < 0);
  for (; bytes < digits; bytes++) put_digit(to, t, '0');
  if (value < 0) put(to, (piece){"-", 1});
  while (count) put_digit(to, t, text[--count]);
}

static piece part_of_day(const table *t, int hour) {
  piece parts = field(t, 't', 7), found = {"", 0};
  if (!parts.bytes) return field(t, 't', hour >= 12 ? 6 : 5);
  while (parts.bytes) {
    piece part = take(&parts, '~');
    int from = 0;
    size_t digits = 0;
    while (digits < part.bytes && part.at[digits] >= '0' && part.at[digits] <= '9') from = from * 10 + part.at[digits++] - '0';
    if (digits && from <= hour) found = (piece){part.at + digits, part.bytes - digits};
  }
  return found;
}

static void put_field(line *to, const table *t, char letter, uint32_t count, const moment *m) {
  if (m->has_date) {
    uint32_t month = (uint32_t)m->month - 1;
    if (letter == 'y') put_int(to, t, count == 2 ? (m->year % 100 + 100) % 100 : m->year, count == 2 ? 2 : 1);
    else if ((letter == 'M' || letter == 'L') && count < 3) put_int(to, t, m->month, count);
    else if (letter == 'M') put(to, field(t, count == 3 ? 's' : 'm', month));
    else if (letter == 'L') put(to, count == 3 ? field_or(t, 'S', 's', month) : field_or(t, 'M', 'm', month));
    else if (letter == 'd') put_int(to, t, m->day, count);
    else if (letter == 'E') put(to, field(t, count == 4 ? 'w' : 'x', weekday_of(m)));
    else if (letter == 'c') put(to, count == 4 ? field_or(t, 'W', 'w', weekday_of(m)) : field_or(t, 'X', 'x', weekday_of(m)));
  }
  if (m->has_time) {
    int hour = m->hour % 12;
    if (letter == 'H') put_int(to, t, m->hour, count);
    else if (letter == 'h') put_int(to, t, hour ? hour : 12, count);
    else if (letter == 'K') put_int(to, t, hour, count);
    else if (letter == 'm') put_int(to, t, m->minute, count);
    else if (letter == 's') put_int(to, t, m->second, count);
    else if (letter == 'a') put(to, field(t, 't', m->hour >= 12 ? 6 : 5));
    else if (letter == 'B') put(to, part_of_day(t, m->hour));
  }
}
// Fills a pattern such as `d. MMMM y`.
static void put_moment(line *to, const table *t, piece pattern, const moment *m) {
  while (pattern.bytes) {
    char c = *pattern.at;
    uint32_t count = 1;
    if (c == '\'') {
      pattern.at++, pattern.bytes--;
      put(to, take(&pattern, '\''));
      continue;
    }
    if (is_letter(c)) {
      while (count < pattern.bytes && pattern.at[count] == c) count++;
      put_field(to, t, c, count, m);
    } else {
      put(to, (piece){pattern.at, 1});
    }
    pattern.at += count, pattern.bytes -= count;
  }
}

static bool has_24_hours(const table *t) { return !is_same(field(t, 't', 0), "h", 1); }
static void put_date(line *to, const table *t, const moment *m, int32_t style) {
  put_moment(to, t, field(t, 'd', style < 0 || style > 10 ? 1 : (uint32_t)style), m);
}
static void put_time(line *to, const table *t, const moment *m, bool with_seconds) {
  put_moment(to, t, field(t, 't', 1 + 2 * (uint32_t)has_24_hours(t) + with_seconds), m);
}

mos_str mos_date_text(int32_t year, int32_t month, int32_t day, int32_t style, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  moment m = date_of(year, month, day);
  line out = {0};
  put_date(&out, &t, &m, style);
  return done(&out);
}
mos_str mos_time_text(int32_t hour, int32_t minute, int32_t second, bool seconds, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  moment m = time_of(hour, minute, second);
  line out = {0};
  put_time(&out, &t, &m, seconds);
  return done(&out);
}
mos_str mos_moment_text(int32_t year, int32_t month, int32_t day, int32_t hour, int32_t minute, int32_t style, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  moment date = date_of(year, month, day), time = time_of(hour, minute, 0);
  // `@` is the place of the date and `#` that of the time. Other styles are as short as the medium one.
  piece join = field(&t, 'd', 11 + (style >= 0 && style < 4 ? (uint32_t)style : 1));
  line out = {0};
  for (size_t i = 0; i < join.bytes; i++) {
    if (join.at[i] == '@') put_date(&out, &t, &date, style);
    else if (join.at[i] == '#') put_time(&out, &t, &time, false);
    else put(&out, (piece){join.at + i, 1});
  }
  return done(&out);
}
mos_str mos_weekday_text(int32_t weekday, int32_t length, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  uint32_t day = (uint32_t)((weekday % 7 + 7) % 7);
  piece name = length == 0 ? field_or(&t, 'W', 'w', day) : length == 1 ? field_or(&t, 'X', 'x', day) : field(&t, 'y', day);
  return mos_str_utf8(name.at, name.bytes);
}
mos_str mos_month_text(int32_t month, int32_t length, mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  uint32_t index = (uint32_t)within(month, 1, 12) - 1;
  piece name = length == 0 ? field_or(&t, 'M', 'm', index) : field_or(&t, 'S', 's', index);
  return mos_str_utf8(name.at, name.bytes);
}

// Languages -----------------------------------------------------------------------------------------------------------

// Nobody has set one in a device, so it is the first one of the program.
mos_str mos_locale_here(mos_str languages) {
  table t = {.base = {"", 0}, .regions = {"", 0}, .region = {"", 0}};
  piece tag = find(languages, (piece){"", 0}, &t);
  return mos_str_utf8(tag.at, tag.bytes);
}
mos_str mos_locale_tag(mos_str wanted, mos_str languages) {
  table t = {.base = {"", 0}, .regions = {"", 0}, .region = {"", 0}};
  piece tag = find(languages, (piece){wanted->text, wanted->bytes}, &t);
  return mos_str_utf8(tag.at, tag.bytes);
}
bool mos_locale_has_24_hours(mos_str tag, mos_str languages) {
  table t = table_for(tag, languages);
  return has_24_hours(&t);
}
