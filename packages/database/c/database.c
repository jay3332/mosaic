// SQLite with the settings for programs in Mosaic, and what `database.h` says.

#if !defined(DATABASE_OF_SYSTEM)
#define SQLITE_DEFAULT_MEMSTATUS 0
#define SQLITE_DQS 0 // "text" is a column and never a text
#define SQLITE_ENABLE_FTS5
#define SQLITE_ENABLE_MATH_FUNCTIONS
#define SQLITE_LIKE_DOESNT_MATCH_BLOBS
#define SQLITE_MAX_EXPR_DEPTH 0
#define SQLITE_OMIT_DEPRECATED
#define SQLITE_OMIT_LOAD_EXTENSION
#define SQLITE_OMIT_SHARED_CACHE
#if defined(__ANDROID__)
#define SQLITE_TEMP_STORE 3 // there is no folder for such files
#endif
#define SQLITE_THREADSAFE 2 // a connection is never used by two threads at once
#include "../sqlite/sqlite3.c" // `sqlite/get.sh` fetches it
#else
#include <sqlite3.h>
#endif

#include "database.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if defined(__STDC_NO_ATOMICS__) || defined(_MSC_VER)
#define SHARED(T) T volatile // without atomics; a pointer and a flag that one thread writes
#else
#include <stdatomic.h>
#define SHARED(T) _Atomic(T)
#endif

enum { WAIT_MS = 5000 };
#define MOST_BYTES INT64_C(1000000000)
static const char BLOB_KEY[] = "{\"blob_in_base64\":\"";
static char no_memory[] = "there is no memory left";

// Text ----------------------------------------------------------------------------------------------------------------

typedef struct {
  char *at;
  size_t count, room;
  bool is_full; // no memory, or larger than a text may be
} text;

static bool grow(text *t, size_t more) {
  if (t->is_full) return false;
  size_t wanted = t->count + more + 1;
  if (wanted <= t->room) return true;
  size_t room = t->room ? t->room * 2 : 256;
  while (room < wanted) room *= 2;
  char *at = t->count + more > (size_t)MOST_BYTES ? NULL : realloc(t->at, room);
  if (!at) return t->is_full = true, false;
  t->at = at, t->room = room;
  return true;
}
static void add(text *t, const char *from, size_t count) {
  if (!grow(t, count)) return;
  if (count) memcpy(t->at + t->count, from, count);
  t->at[t->count += count] = 0;
}
static void add_text(text *t, const char *from) { add(t, from, strlen(from)); }

static void add_quoted(text *t, const char *from, size_t count) {
  add(t, "\"", 1);
  for (size_t i = 0, start = 0; i <= count; i++) {
    unsigned char c = i < count ? (unsigned char)from[i] : 0;
    if (i < count && c >= 0x20 && c != '"' && c != '\\') continue;
    add(t, from + start, i - start), start = i + 1;
    if (i == count) break;
    char code[8];
    if (c < 0x20) snprintf(code, sizeof code, "\\u%04x", c);
    else code[0] = '\\', code[1] = (char)c, code[2] = 0;
    add_text(t, code);
  }
  add(t, "\"", 1);
}

static const char SIGNS[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
static void add_blob(text *t, const unsigned char *from, size_t count) {
  add_text(t, BLOB_KEY);
  if (count > (size_t)MOST_BYTES / 4 * 3) t->is_full = true;
  if (grow(t, (count + 2) / 3 * 4)) {
    char *to = t->at + t->count;
    for (size_t i = 0; i < count; i += 3) {
      uint32_t bits = (uint32_t)from[i] << 16 | (uint32_t)(i + 1 < count ? from[i + 1] : 0) << 8 | (i + 2 < count ? from[i + 2] : 0);
      *to++ = SIGNS[bits >> 18], *to++ = SIGNS[bits >> 12 & 63];
      *to++ = i + 1 < count ? SIGNS[bits >> 6 & 63] : '=', *to++ = i + 2 < count ? SIGNS[bits & 63] : '=';
    }
    t->count = (size_t)(to - t->at), *to = 0;
  }
  add_text(t, "\"}");
}

// The sign that the C library has between a number and its fraction: other code of the program can have changed it.
static char point(void) {
  char half[8];
  snprintf(half, sizeof half, "%.1f", 0.5);
  return half[1];
}
static void add_number(text *t, double x) {
  char digits[40];
  if (!isfinite(x)) {
    add_text(t, "null");
    return;
  }
  snprintf(digits, sizeof digits, "%.17g", x);
  char *at = strchr(digits, point());
  if (at) *at = '.';
  add_text(t, digits);
}

// JSON ----------------------------------------------------------------------------------------------------------------

enum { MOST_LEVELS = 200 };
static const char *after_space(const char *s) {
  while (*s == ' ' || *s == '\t' || *s == '\n' || *s == '\r') s++;
  return s;
}
static bool is_hex(char c) { return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F'); }
static const char *after_digits(const char *s) {
  if (*s < '0' || *s > '9') return NULL;
  while (*s >= '0' && *s <= '9') s++;
  return s;
}
static const char *after_string(const char *s) {
  if (*s++ != '"') return NULL;
  for (; *s != '"'; s++) {
    if ((unsigned char)*s < 0x20) return NULL;
    if (*s != '\\') continue;
    s++;
    if (*s == 'u') {
      for (int i = 0; i < 4; i++)
        if (!is_hex(*++s)) return NULL;
    } else if (!*s || !strchr("\"\\/bfnrt", *s)) return NULL;
  }
  return s + 1;
}
// Where the value ends that begins here, or null if it isn't one.
static const char *after_value(const char *s, int levels) {
  if (levels > MOST_LEVELS) return NULL;
  if (*s == '"') return after_string(s);
  if (*s == '[' || *s == '{') {
    bool has_names = *s == '{';
    char end = has_names ? '}' : ']';
    s = after_space(s + 1);
    if (*s == end) return s + 1;
    for (;; s = after_space(s + 1)) {
      if (has_names) {
        s = after_string(s);
        if (!s || *(s = after_space(s)) != ':') return NULL;
        s = after_space(s + 1);
      }
      s = after_value(s, levels + 1);
      if (!s) return NULL;
      s = after_space(s);
      if (*s == end) return s + 1;
      if (*s != ',') return NULL;
    }
  }
  static const char *const words[] = {"null", "true", "false"};
  for (int i = 0; i < 3; i++)
    if (!strncmp(s, words[i], strlen(words[i]))) return s + strlen(words[i]);
  if (*s == '-') s++;
  s = *s == '0' ? s + 1 : after_digits(s);
  if (s && *s == '.') s = after_digits(s + 1);
  if (s && (*s == 'e' || *s == 'E')) s++, s = after_digits(*s == '+' || *s == '-' ? s + 1 : s);
  return s;
}
static bool is_json(const char *s) {
  s = after_value(after_space(s), 0);
  return s && !*after_space(s);
}

static uint32_t four_hex(const char *s) {
  char digits[5] = {s[0], s[1], s[2], s[3], 0};
  return (uint32_t)strtoul(digits, NULL, 16);
}
static void add_char(text *t, uint32_t c) {
  char bytes[4];
  size_t count = c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
  if (count == 1) bytes[0] = (char)c;
  else {
    for (size_t i = count; i-- > 1; c >>= 6) bytes[i] = (char)(0x80 | (c & 0x3F));
    bytes[0] = (char)((0xF0 << (4 - count)) | c);
  }
  add(t, bytes, count);
}
// What a string of valid JSON says. Gives the place behind it.
static const char *read_string(const char *s, text *to) {
  add(to, "", 0);
  for (s++; *s != '"';) {
    if (*s != '\\') {
      const char *start = s;
      while (*s != '"' && *s != '\\') s++;
      add(to, start, (size_t)(s - start));
      continue;
    }
    char c = s[1];
    s += 2;
    if (c != 'u') {
      const char *place = strchr("b\bf\fn\nr\rt\t", c);
      add(to, place ? place + 1 : &c, 1);
      continue;
    }
    uint32_t code = four_hex(s);
    s += 4;
    if (code >= 0xD800 && code < 0xDC00 && s[0] == '\\' && s[1] == 'u') {
      uint32_t low = four_hex(s + 2);
      if (low >= 0xDC00 && low < 0xE000) code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00), s += 6;
    }
    add_char(to, code >= 0xD800 && code < 0xE000 ? 0xFFFD : code);
  }
  return s + 1;
}

// One database --------------------------------------------------------------------------------------------------------

typedef struct {
  char **names;
  int count, room;
  bool is_full;
} tables;

struct database {
  SHARED(sqlite3 *) db;
  SHARED(bool) is_stopped;
  tables written; // by the statement that is prepared or runs
};

static void forget(tables *t) {
  for (int i = 0; i < t->count; i++) free(t->names[i]);
  free(t->names);
  *t = (tables){0};
}
static void note(tables *t, const char *name) {
  for (int i = 0; i < t->count; i++)
    if (!strcmp(t->names[i], name)) return;
  if (t->count == t->room) {
    int room = t->room ? t->room * 2 : 4;
    char **names = realloc(t->names, (size_t)room * sizeof *names);
    if (!names) return (void)(t->is_full = true);
    t->names = names, t->room = room;
  }
  size_t bytes = strlen(name) + 1;
  char *copy = malloc(bytes);
  if (!copy) return (void)(t->is_full = true);
  t->names[t->count++] = memcpy(copy, name, bytes);
}
// SQLite asks before it prepares a statement, also for its triggers and for what foreign keys do. Nothing is forbidden.
static int on_prepare(void *context, int what, const char *name, const char *column, const char *schema, const char *trigger) {
  (void)column, (void)schema, (void)trigger;
  database *d = context;
  if ((what == SQLITE_INSERT || what == SQLITE_UPDATE || what == SQLITE_DELETE) && name && strncmp(name, "sqlite_", 7)) note(&d->written, name);
  return SQLITE_OK;
}

static char *copied(const char *from) {
  size_t bytes = strlen(from) + 1;
  char *copy = malloc(bytes);
  return copy ? memcpy(copy, from, bytes) : no_memory;
}
void database_free(void *text) {
  if (text != no_memory) free(text);
}
const char *database_version(void) { return sqlite3_libversion(); }

database *database_new(void) {
  database *d = calloc(1, sizeof *d);
  if (!d) abort();
  return d;
}
void database_close(database *d) {
  sqlite3_close_v2(d->db);
  forget(&d->written);
  free(d);
}
// `sqlite3_interrupt` does nothing before the first step of a statement, and this counts from the beginning of a call.
static int on_progress(void *d) { return ((database *)d)->is_stopped; }
void database_stop(database *d) {
  d->is_stopped = true;
  sqlite3 *db = d->db;
  if (db) sqlite3_interrupt(db);
}

static database_outcome outcome_of(int code) {
  switch (code & 0xFF) {
    case SQLITE_OK:
    case SQLITE_ROW:
    case SQLITE_DONE: return DATABASE_OK;
    case SQLITE_CONSTRAINT: return DATABASE_REFUSED;
    case SQLITE_BUSY:
    case SQLITE_LOCKED: return DATABASE_BUSY;
    case SQLITE_ERROR:
    case SQLITE_MISMATCH:
    case SQLITE_MISUSE:
    case SQLITE_RANGE: return DATABASE_WRONG;
    default: return DATABASE_FAILED;
  }
}
static database_outcome failed(sqlite3 *db, int code, char **problem) {
  database_free(*problem);
  *problem = copied(db ? sqlite3_errmsg(db) : sqlite3_errstr(code));
  return outcome_of(code);
}
static database_outcome run(sqlite3 *db, const char *sql, char **problem) {
  int code = sqlite3_exec(db, sql, NULL, NULL, NULL);
  return code == SQLITE_OK ? DATABASE_OK : failed(db, code, problem);
}

// The first number that a question gives, or 0 without a row.
static database_outcome number_of(sqlite3 *db, const char *sql, int64_t *number, bool *is_there, char **problem) {
  sqlite3_stmt *statement = NULL;
  int code = sqlite3_prepare_v2(db, sql, -1, &statement, NULL);
  if (code == SQLITE_OK) code = sqlite3_step(statement);
  *is_there = code == SQLITE_ROW;
  *number = *is_there ? sqlite3_column_int64(statement, 0) : 0;
  database_outcome outcome = outcome_of(code) == DATABASE_OK ? DATABASE_OK : failed(db, code, problem);
  sqlite3_finalize(statement);
  return outcome;
}

static database_outcome run_steps(sqlite3 *db, const char *steps, int64_t seen, char **problem) {
  database_outcome outcome = DATABASE_OK;
  text step = {0};
  const char *s = after_space(steps + 1);
  for (int64_t i = 0; *s == '"' && outcome == DATABASE_OK; i++) {
    step.count = 0;
    s = after_space(read_string(s, &step));
    if (*s == ',') s = after_space(s + 1);
    if (step.is_full) outcome = failed(NULL, SQLITE_NOMEM, problem);
    else if (i >= seen) outcome = run(db, step.at, problem);
    if (outcome == DATABASE_OK || step.is_full) continue;
    text said = {0};
    char number[40];
    snprintf(number, sizeof number, "step %lld: ", (long long)i + 1);
    add_text(&said, number), add_text(&said, *problem);
    if (said.is_full) free(said.at);
    else database_free(*problem), *problem = said.at;
  }
  free(step.at);
  return outcome;
}
static database_outcome bring_up_to_date(sqlite3 *db, const char *steps, char **problem) {
  int64_t count = 0, seen = 0, broken = 0;
  bool is_there;
  for (const char *s = after_space(steps + 1); *s == '"'; count++) {
    s = after_space(after_string(s));
    if (*s == ',') s = after_space(s + 1);
  }
  database_outcome outcome = number_of(db, "pragma user_version", &seen, &is_there, problem);
  if (outcome != DATABASE_OK || seen == count) return outcome;
  outcome = run(db, "begin immediate", problem);
  // Another program may have been faster.
  if (outcome == DATABASE_OK) outcome = number_of(db, "pragma user_version", &seen, &is_there, problem);
  if (outcome == DATABASE_OK && seen > count) {
    char said[120];
    snprintf(said, sizeof said, "the file is from a newer version: it has seen %lld steps, and there are %lld", (long long)seen, (long long)count);
    *problem = copied(said), outcome = DATABASE_NEWER;
  }
  if (outcome == DATABASE_OK) outcome = run_steps(db, steps, seen, problem);
  if (outcome == DATABASE_OK) outcome = number_of(db, "select 1 from pragma_foreign_key_check", &broken, &is_there, problem);
  if (outcome == DATABASE_OK && is_there) *problem = copied("after the steps, a foreign key leads nowhere"), outcome = DATABASE_REFUSED;
  if (outcome == DATABASE_OK) {
    char set[60];
    snprintf(set, sizeof set, "pragma user_version = %lld", (long long)count);
    outcome = run(db, set, problem);
  }
  if (outcome == DATABASE_OK) outcome = run(db, "commit", problem);
  if (outcome != DATABASE_OK && !sqlite3_get_autocommit(db)) sqlite3_exec(db, "rollback", NULL, NULL, NULL);
  return outcome;
}

int database_open(database *d, const char *path, const char *steps, char **problem) {
  *problem = NULL;
  d->is_stopped = false;
  sqlite3 *db = NULL;
  int code = sqlite3_open_v2(path ? path : ":memory:", &db, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE, NULL);
  database_outcome outcome = code == SQLITE_OK ? DATABASE_OK : failed(db, code, problem);
  // What isn't there or not allowed is no mistake in the program.
  if (outcome == DATABASE_WRONG) outcome = DATABASE_FAILED;
  d->db = db; // Only `database_close` closes it, because `database_stop` can come at any time.
  if (outcome == DATABASE_OK) {
    sqlite3_progress_handler(db, 1000, on_progress, d);
    sqlite3_extended_result_codes(db, 1);
    sqlite3_busy_timeout(db, WAIT_MS);
    sqlite3_db_config(db, SQLITE_DBCONFIG_ENABLE_FKEY, 0, NULL);
    outcome = bring_up_to_date(db, steps, problem);
  }
  if (outcome == DATABASE_OK) {
    // Files can come from others.
    sqlite3_db_config(db, SQLITE_DBCONFIG_TRUSTED_SCHEMA, 0, NULL);
    sqlite3_db_config(db, SQLITE_DBCONFIG_DEFENSIVE, 1, NULL);
    sqlite3_db_config(db, SQLITE_DBCONFIG_ENABLE_FKEY, 1, NULL);
    sqlite3_set_authorizer(db, on_prepare, d);
  }
  return outcome;
}

int database_work(database *d, int mark, char **problem) {
  *problem = NULL;
  d->is_stopped = false;
  sqlite3 *db = d->db;
  // An error such as a full disk has undone it already.
  bool is_over = sqlite3_get_autocommit(db);
  if (mark == DATABASE_ROLL_BACK && is_over) return DATABASE_OK;
  if (mark == DATABASE_COMMIT && is_over) return *problem = copied("a mistake before has undone everything"), DATABASE_FAILED;
  static const char *const words[] = {"begin immediate", "commit", "rollback"};
  database_outcome outcome = run(db, words[mark], problem);
  if (mark == DATABASE_COMMIT && outcome != DATABASE_OK && !sqlite3_get_autocommit(db)) sqlite3_exec(db, "rollback", NULL, NULL, NULL);
  return outcome;
}

// A question ----------------------------------------------------------------------------------------------------------

static int base64_value(char c) {
  const char *at = c ? strchr(SIGNS, c) : NULL;
  return at ? (int)(at - SIGNS) : -1;
}
static int bind_blob(sqlite3_stmt *statement, int place, const char *s) {
  size_t length = strcspn(s, "\""), count = 0;
  unsigned char *bytes = malloc(length / 4 * 3 + 3);
  if (!bytes) return SQLITE_NOMEM;
  uint32_t bits = 0;
  for (size_t i = 0; i < length && s[i] != '='; i++) {
    int value = base64_value(s[i]);
    if (value < 0) return free(bytes), SQLITE_MISMATCH;
    bits = bits << 6 | (uint32_t)value;
    if (i % 4 > 0) bytes[count++] = (unsigned char)(bits >> (6 - i % 4 * 2));
  }
  return sqlite3_bind_blob64(statement, place, bytes, count, free);
}
static int bind_number(sqlite3_stmt *statement, int place, const char *s, size_t length) {
  char digits[400];
  if (length >= sizeof digits) return SQLITE_RANGE;
  memcpy(digits, s, length), digits[length] = 0;
  if (!strpbrk(digits, ".eE")) {
    bool is_below = *digits == '-', fits = true;
    int64_t whole = 0;
    // Below zero there is one number more than above.
    for (const char *at = digits + is_below; *at && fits; at++) {
      int digit = *at - '0';
      fits = whole >= (INT64_MIN + digit) / 10;
      if (fits) whole = whole * 10 - digit;
    }
    if (fits && (is_below || whole != INT64_MIN)) return sqlite3_bind_int64(statement, place, is_below ? whole : -whole);
    return SQLITE_RANGE;
  }
  char *at = strchr(digits, '.');
  if (at) *at = point();
  return sqlite3_bind_double(statement, place, strtod(digits, NULL));
}
// Gives the value at `s` to a place.
static int bind_value(sqlite3_stmt *statement, int place, const char *s) {
  const char *end = after_value(s, 0);
  switch (*s) {
    case 'n': return sqlite3_bind_null(statement, place);
    case 't': return sqlite3_bind_int(statement, place, 1);
    case 'f': return sqlite3_bind_int(statement, place, 0);
    case '"': {
      text said = {0};
      read_string(s, &said);
      if (said.is_full) return free(said.at), SQLITE_NOMEM;
      return sqlite3_bind_text64(statement, place, said.at, said.count, free, SQLITE_UTF8);
    }
    case '{':
      if (!strncmp(s, BLOB_KEY, sizeof BLOB_KEY - 1)) return bind_blob(statement, place, s + sizeof BLOB_KEY - 1);
      // fall through
    case '[': return sqlite3_bind_text64(statement, place, s, (sqlite3_uint64)(end - s), SQLITE_TRANSIENT, SQLITE_UTF8);
    default: return bind_number(statement, place, s, (size_t)(end - s));
  }
}

// What an object has under a name, or null.
static const char *value_of(const char *object, const char *name) {
  const char *found = NULL;
  text key = {0};
  for (const char *s = after_space(object + 1); *s == '"';) {
    key.count = 0;
    const char *value = after_space(after_space(read_string(s, &key)) + 1);
    if (!key.is_full && !strcmp(key.at, name)) found = value;
    s = after_space(after_value(value, 0));
    if (*s == ',') s = after_space(s + 1);
  }
  free(key.at);
  return found;
}

static bool has_name(const char *list, const char *name) {
  bool found = false;
  text one = {0};
  for (const char *s = after_space(list + 1); *s == '"' && !found;) {
    one.count = 0;
    s = after_space(read_string(s, &one));
    found = !one.is_full && !strcmp(one.at, name);
    if (*s == ',') s = after_space(s + 1);
  }
  free(one.at);
  return found;
}
static bool has_place(sqlite3_stmt *statement, const char *name) {
  for (int i = sqlite3_bind_parameter_count(statement); i > 0; i--) {
    const char *place = sqlite3_bind_parameter_name(statement, i);
    if (place && !strcmp(place + 1, name)) return true;
  }
  return false;
}
// Adds the names of an object or a list that have no place.
static void add_unused(sqlite3_stmt *statement, const char *names, text *said) {
  bool has_values = *names == '{';
  text one = {0};
  for (const char *s = after_space(names + 1); *s == '"';) {
    one.count = 0;
    s = after_space(read_string(s, &one));
    if (has_values) s = after_space(after_value(after_space(s + 1), 0));
    if (*s == ',') s = after_space(s + 1);
    if (one.is_full || has_place(statement, one.at)) continue;
    add_text(said, said->count ? ", and no place for `" : "there is no place for `");
    add(said, one.at, one.count), add_text(said, "`");
  }
  free(one.at);
}
// Each place needs a name. A value of `names` that isn't in the object is none.
static int bind_names(sqlite3_stmt *statement, const char *values, const char *names, text *said) {
  int places = sqlite3_bind_parameter_count(statement), code = SQLITE_OK;
  for (int i = 1; i <= places && code == SQLITE_OK; i++) {
    const char *name = sqlite3_bind_parameter_name(statement, i);
    if (!name || *name == '?') return add_text(said, "the values are a struct, so each needs a place with a name, such as `:title`"), SQLITE_ERROR;
    const char *value = value_of(values, name + 1);
    if (value || has_name(names, name + 1)) code = bind_value(statement, i, value ? value : "null");
    else add_text(said, said->count ? ", and no value for `" : "there is no value for `"), add_text(said, name), add_text(said, "`");
  }
  if (code != SQLITE_OK) return code;
  // A struct has all of its names in the list. That it has more than the statement needs is no mistake, but shows one in the name of a place. A map has
  // no names there: each was written for this statement.
  bool is_struct = after_space(names + 1)[0] != ']';
  if (said->count || !is_struct) add_unused(statement, is_struct ? names : values, said);
  return said->count ? SQLITE_ERROR : SQLITE_OK;
}

// Gives all places their values. What is wrong is in `said`, if it isn't an error of SQLite.
static int bind_all(sqlite3_stmt *statement, const char *values, const char *names, text *said) {
  int places = sqlite3_bind_parameter_count(statement), code = SQLITE_OK;
  if (*values == '{' && strncmp(values, BLOB_KEY, sizeof BLOB_KEY - 1)) return bind_names(statement, values, names, said);
  int count = 0;
  if (*values != '[') {
    count = 1;
    if (places == 1) code = bind_value(statement, 1, values);
  } else {
    for (const char *s = after_space(values + 1); *s != ']' && code == SQLITE_OK; count++) {
      if (count < places) code = bind_value(statement, count + 1, s);
      s = after_space(after_value(s, 0));
      if (*s == ',') s = after_space(s + 1);
    }
  }
  if (code == SQLITE_RANGE) add_text(said, "a whole number among the values has more than 64 bits");
  if (code != SQLITE_OK || count == places) return code;
  char numbers[100];
  snprintf(numbers, sizeof numbers, "there %s %d value%s for %d place%s", count == 1 ? "is" : "are", count, count == 1 ? "" : "s", places, places == 1 ? "" : "s");
  return add_text(said, numbers), SQLITE_ERROR;
}

typedef enum { AS_IT_IS, AS_BOOLEAN, AS_JSON } column_kind;
static column_kind kind_of(sqlite3_stmt *statement, int column) {
  const char *declared = sqlite3_column_decltype(statement, column);
  if (!declared) return AS_IT_IS;
  if (!sqlite3_stricmp(declared, "boolean") || !sqlite3_stricmp(declared, "bool")) return AS_BOOLEAN;
  return sqlite3_stricmp(declared, "json") ? AS_IT_IS : AS_JSON;
}
static void add_cell(text *t, sqlite3_stmt *statement, int column, column_kind kind) {
  switch (sqlite3_column_type(statement, column)) {
    case SQLITE_INTEGER: {
      int64_t whole = sqlite3_column_int64(statement, column);
      char digits[24];
      snprintf(digits, sizeof digits, "%lld", (long long)whole);
      add_text(t, kind != AS_BOOLEAN || (whole != 0 && whole != 1) ? digits : whole ? "true" : "false");
      break;
    }
    case SQLITE_FLOAT: add_number(t, sqlite3_column_double(statement, column)); break;
    case SQLITE_TEXT: {
      const char *said = (const char *)sqlite3_column_text(statement, column);
      size_t count = (size_t)sqlite3_column_bytes(statement, column);
      if (!said) t->is_full = true;
      else if (kind == AS_JSON && strlen(said) == count && is_json(said)) add(t, said, count);
      else add_quoted(t, said, count);
      break;
    }
    case SQLITE_BLOB: {
      const unsigned char *bytes = sqlite3_column_blob(statement, column);
      add_blob(t, bytes, (size_t)sqlite3_column_bytes(statement, column));
      break;
    }
    default: add_text(t, "null");
  }
}

typedef struct {
  text name; // `"title":`
  column_kind kind;
} column;

// Takes all steps, and writes the rows.
static int read_rows(sqlite3_stmt *statement, int form, text *rows, text *said) {
  int count = form == DATABASE_NOTHING ? 0 : sqlite3_column_count(statement), code;
  if (form != DATABASE_NOTHING && !count) return add_text(said, "this gives no rows. `run` is for that"), SQLITE_ERROR;
  if (form == DATABASE_COLUMN) count = 1;
  column *columns = calloc((size_t)count + 1, sizeof *columns);
  if (!columns) return SQLITE_NOMEM;
  for (int i = 0; i < count; i++) {
    const char *name = sqlite3_column_name(statement, i);
    columns[i].kind = kind_of(statement, i);
    if (name) add_quoted(&columns[i].name, name, strlen(name)), add(&columns[i].name, ":", 1);
    if (!name || columns[i].name.is_full) rows->is_full = true;
  }
  add(rows, "[", 1);
  while ((code = sqlite3_step(statement)) == SQLITE_ROW && !rows->is_full) {
    if (!count) continue;
    if (rows->count > 1) add(rows, ",", 1);
    if (form == DATABASE_COLUMN) add_cell(rows, statement, 0, columns[0].kind);
    else {
      for (int i = 0; i < count; i++) {
        add(rows, i ? "," : "{", 1);
        add(rows, columns[i].name.at, columns[i].name.count);
        add_cell(rows, statement, i, columns[i].kind);
      }
      add(rows, "}", 1);
    }
  }
  add(rows, "]", 1);
  for (int i = 0; i < count; i++) free(columns[i].name.at);
  free(columns);
  if (rows->is_full) return add_text(said, "the rows are larger than 1 GB, or there is no memory for them"), SQLITE_TOOBIG;
  return code == SQLITE_DONE ? SQLITE_OK : code;
}

static int prepare(sqlite3 *db, const char *sql, sqlite3_stmt **statement, text *said) {
  const char *rest = NULL;
  int code = sqlite3_prepare_v2(db, sql, -1, statement, &rest);
  if (code != SQLITE_OK) return code;
  if (!*statement) return add_text(said, "there is no statement in it"), SQLITE_ERROR;
  sqlite3_stmt *next = NULL;
  code = sqlite3_prepare_v2(db, rest, -1, &next, NULL);
  sqlite3_finalize(next);
  if (code == SQLITE_OK && !next) return code;
  return add_text(said, "there is more than one statement in it. `all_or_none` is for several"), SQLITE_ERROR;
}

char *database_ask(database *d, const char *sql, const char *values, const char *names, int form, bool in_work, int64_t *size, int *outcome,
                   int64_t *changed, int64_t *id, char **changed_tables) {
  sqlite3 *db = d->db;
  sqlite3_stmt *statement = NULL;
  text rows = {0}, said = {0}, list = {0};
  int code = SQLITE_OK;
  d->is_stopped = false;
  *changed = 0;
  forget(&d->written);
  if (in_work && sqlite3_get_autocommit(db)) add_text(&said, "a mistake before has undone everything"), code = SQLITE_ABORT;
  if (code == SQLITE_OK) code = prepare(db, sql, &statement, &said);
  // Such a question can be left at any time, and then nobody would hear of what it has written.
  if (code == SQLITE_OK && !in_work && form != DATABASE_NOTHING && !sqlite3_stmt_readonly(statement))
    add_text(&said, "this writes. `run` is for that, or `all_or_none` if it gives rows, too"), code = SQLITE_ERROR;
  if (code == SQLITE_OK) code = bind_all(statement, values, names, &said);
  int64_t before = sqlite3_total_changes(db);
  if (code == SQLITE_OK) code = read_rows(statement, form, &rows, &said);
  bool has_changed = sqlite3_total_changes(db) != before;
  if (code == SQLITE_OK && has_changed) *changed = sqlite3_changes(db);
  if (code != SQLITE_OK && !said.count) add_text(&said, sqlite3_errcode(db) == code ? sqlite3_errmsg(db) : sqlite3_errstr(code));
  sqlite3_finalize(statement);
  if (!in_work && !sqlite3_get_autocommit(db)) {
    sqlite3_exec(db, "rollback", NULL, NULL, NULL);
    if (code == SQLITE_OK) add_text(&said, "`all_or_none` begins and ends transactions"), code = SQLITE_ERROR;
  }
  *id = sqlite3_last_insert_rowid(db);
  add(&list, "[", 1);
  for (int i = 0; code == SQLITE_OK && has_changed && i < d->written.count; i++) {
    if (i) add(&list, ",", 1);
    add_quoted(&list, d->written.names[i], strlen(d->written.names[i]));
  }
  add(&list, "]", 1);
  if (code == SQLITE_OK && (list.is_full || d->written.is_full)) code = SQLITE_NOMEM;
  *changed_tables = list.is_full ? no_memory : list.at;
  if (list.is_full) free(list.at);
  *outcome = outcome_of(code);
  text *result = code == SQLITE_OK ? &rows : &said, *other = result == &rows ? &said : &rows;
  free(other->at);
  if (!result->at || result->is_full) {
    free(result->at);
    *result = (text){.at = no_memory, .count = sizeof no_memory - 1};
  }
  *size = (int64_t)result->count;
  return result->at;
}
