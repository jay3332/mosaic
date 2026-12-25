// Moments, days and times of day as texts: `2026-12-25T09:30:00.250Z`. `const_intrinsics/moment.rs` in `mosaic_ir` says what each function gives.

#include "mosaic/json.h"

#define DAY INT64_C(86400000)
#define LAST_MOMENT 8.64e15

static int64_t quotient(int64_t a, int64_t b) { return a / b - (a % b < 0); } // rounded down

// Days from 1970-01-01. Years are counted from March, so that the leap day is the last of one. An era is 400 years.
static int64_t days_until(int64_t year, int64_t month, int64_t day) {
  if (month <= 2) year--;
  int64_t era = quotient(year, 400);
  year -= era * 400;
  return era * 146097 + year * 365 + year / 4 - year / 100 + (153 * ((month + 9) % 12) + 2) / 5 + day - 1 - 719468;
}

typedef struct date { int32_t year, month, day; } date;
static date date_of(int64_t days) {
  int64_t era = quotient(days + 719468, 146097), day = days + 719468 - era * 146097;
  int64_t year = (day - day / 1460 + day / 36524 - day / 146096) / 365;
  day -= 365 * year + year / 4 - year / 100;
  int64_t month = (5 * day + 2) / 153;
  return (date){(int32_t)(year + era * 400 + (month >= 10)), (int32_t)(month < 10 ? month + 3 : month - 9), (int32_t)(day - (153 * month + 2) / 5 + 1)};
}

// Writing -------------------------------------------------------------------------------------------------------------

enum { ROOM = 48 }; // three numbers with their signs

// With zeros in front of the whole text, also of a sign.
static char *put(char *to, int32_t number, uint32_t width) {
  char digits[MOS_NUMBER_ROOM];
  uint32_t count = mos_write_i64(digits, number);
  for (uint32_t i = count; i < width; i++) *to++ = '0';
  memcpy(to, digits, count);
  return to + count;
}
static char *put_date(char *to, int32_t year, int32_t month, int32_t day) {
  if (year >= 0 && year <= 9999) {
    to = put(to, year, 4);
  } else {
    char digits[MOS_NUMBER_ROOM];
    uint32_t count = mos_write_i64(digits, year < 0 ? -(int64_t)year : year);
    *to++ = year < 0 ? '-' : '+';
    for (uint32_t i = count; i < 6; i++) *to++ = '0';
    memcpy(to, digits, count);
    to += count;
  }
  *to++ = '-', to = put(to, month, 2);
  *to++ = '-';
  return put(to, day, 2);
}
static char *put_time(char *to, int32_t hour, int32_t minute, int32_t second) {
  to = put(to, hour, 2), *to++ = ':';
  to = put(to, minute, 2), *to++ = ':';
  return put(to, second, 2);
}
static char *put_moment(char *to, double x) {
  x = !(x == x) ? 0 : x < -LAST_MOMENT ? -LAST_MOMENT : x > LAST_MOMENT ? LAST_MOMENT : mos_floor(x);
  int64_t ms = (int64_t)x, days = quotient(ms, DAY);
  int32_t rest = (int32_t)(ms - days * DAY);
  date d = date_of(days);
  to = put_date(to, d.year, d.month, d.day), *to++ = 'T';
  to = put_time(to, rest / 3600000, rest / 60000 % 60, rest / 1000 % 60), *to++ = '.';
  to = put(to, rest % 1000, 3), *to++ = 'Z';
  return to;
}

mos_str mos_instant_iso(double ms) {
  char text[ROOM];
  return mos_str_ascii(text, (uint32_t)(put_moment(text, ms) - text));
}
mos_str mos_date_iso(int32_t year, int32_t month, int32_t day) {
  char text[ROOM];
  return mos_str_ascii(text, (uint32_t)(put_date(text, year, month, day) - text));
}
mos_str mos_time_iso(int32_t hour, int32_t minute, int32_t second) {
  char text[ROOM];
  return mos_str_ascii(text, (uint32_t)(put_time(text, hour, minute, second) - text));
}

// Reading -------------------------------------------------------------------------------------------------------------

typedef struct rest { const char *at, *end; } rest;

static char one_of(rest *r, const char *all) {
  if (r->at == r->end || !*r->at || !strchr(all, *r->at)) return 0;
  return *r->at++;
}
static bool number(rest *r, int digits, int64_t most, int64_t *out) {
  if (r->end - r->at < digits) return false;
  for (*out = 0; digits; digits--, r->at++) {
    if (*r->at < '0' || *r->at > '9') return false;
    *out = *out * 10 + *r->at - '0';
  }
  return *out <= most;
}
static bool read_date(rest *r, int64_t *days) {
  int64_t year, month, day;
  char sign = one_of(r, "+-");
  if (!number(r, sign ? 6 : 4, 999999, &year) || !one_of(r, "-") || !number(r, 2, 12, &month) || !one_of(r, "-") || !number(r, 2, 31, &day)) return false;
  if (sign == '-' && !(year = -year)) return false; // ISO 8601 has no year -000000
  *days = days_until(year, month, day);
  // The 30th of February is a day in March, and month 0 is one of the year before.
  date d = date_of(*days);
  return month && *days <= 100000000 && *days >= -100000000 && d.year == year && d.month == month && d.day == day;
}
static bool read_time(rest *r, int64_t last_second, int64_t *seconds, int64_t *ms) {
  int64_t hour, minute, second = 0;
  *ms = 0;
  if (!number(r, 2, 23, &hour) || !one_of(r, ":") || !number(r, 2, 59, &minute)) return false;
  if (one_of(r, ":")) {
    if (!number(r, 2, last_second, &second)) return false;
    if (one_of(r, ".")) {
      const char *start = r->at;
      for (int unit = 100; r->at < r->end && *r->at >= '0' && *r->at <= '9'; unit /= 10) *ms += unit * (*r->at++ - '0');
      if (r->at == start) return false;
    }
  }
  *seconds = hour * 3600 + minute * 60 + second;
  return true;
}
static rest rest_of(mos_str text) { return (rest){text->text, text->text + text->bytes}; }

mos_opt_f64 mos_instant_parse(mos_str text) {
  mos_opt_f64 none = {0, false};
  rest r = rest_of(text);
  int64_t days, seconds, ms, hours = 0, minutes = 0;
  if (!read_date(&r, &days) || !one_of(&r, "Tt ") || !read_time(&r, 60, &seconds, &ms)) return none;
  char zone = one_of(&r, "Zz+-");
  if (!zone) return none;
  if (zone == '+' || zone == '-') {
    if (!number(&r, 2, 23, &hours)) return none;
    if (r.at < r.end) {
      one_of(&r, ":");
      if (!number(&r, 2, 59, &minutes)) return none;
    }
  }
  int64_t offset = (hours * 60 + minutes) * 60000;
  double x = (double)(days * DAY + seconds * 1000 + ms + (zone == '-' ? offset : -offset));
  return r.at < r.end || x > LAST_MOMENT || x < -LAST_MOMENT ? none : (mos_opt_f64){x, true};
}
mos_opt_i32 mos_date_parse(mos_str text) {
  mos_opt_i32 none = {0, false};
  rest r = rest_of(text);
  int64_t days;
  if (!read_date(&r, &days) || r.at < r.end || days < days_until(-9999, 1, 1) || days >= days_until(10000, 1, 1)) return none;
  return (mos_opt_i32){(int32_t)days, true};
}
mos_opt_i32 mos_time_parse(mos_str text) {
  mos_opt_i32 none = {0, false};
  rest r = rest_of(text);
  int64_t seconds, ms;
  if (!read_time(&r, 59, &seconds, &ms) || r.at < r.end) return none;
  return (mos_opt_i32){(int32_t)seconds, true};
}

// JSON ----------------------------------------------------------------------------------------------------------------

static void put_text(mos_writer *w, const char *text, const char *end) {
  mos_json_raw(w, "\"", 1), mos_json_raw(w, text, (uint32_t)(end - text)), mos_json_raw(w, "\"", 1);
}
void mos_json_instant(mos_writer *w, double ms) {
  char text[ROOM];
  put_text(w, text, put_moment(text, ms));
}
void mos_json_date(mos_writer *w, int32_t year, int32_t month, int32_t day) {
  char text[ROOM];
  put_text(w, text, put_date(text, year, month, day));
}
void mos_json_time(mos_writer *w, int32_t hour, int32_t minute, int32_t second) {
  char text[ROOM];
  put_text(w, text, put_time(text, hour, minute, second));
}

bool mos_json_read_instant(mos_reader *r, double *ms) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  mos_opt_f64 x = mos_instant_parse(s);
  mos_str_drop(s);
  *ms = x.value;
  return x.has || mos_json_bad(r, "expected a moment such as 2026-12-25T09:30:00.250Z");
}
bool mos_json_read_date(mos_reader *r, int32_t *year, int32_t *month, int32_t *day) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  mos_opt_i32 x = mos_date_parse(s);
  mos_str_drop(s);
  date d = date_of(x.value);
  *year = d.year, *month = d.month, *day = d.day;
  return x.has || mos_json_bad(r, "expected a day such as 2026-12-25");
}
bool mos_json_read_time(mos_reader *r, int32_t *hour, int32_t *minute, int32_t *second) {
  mos_str s = NULL;
  if (!mos_json_read_str(r, &s)) return false;
  mos_opt_i32 x = mos_time_parse(s);
  mos_str_drop(s);
  *hour = x.value / 3600, *minute = x.value / 60 % 60, *second = x.value % 60;
  return x.has || mos_json_bad(r, "expected a time such as 09:30:00");
}
