// JSON. The code generator makes a function that writes and one that reads for each type, out of these parts; the macros at the end do it for
// collections. How values look is described in chapter 4 of the specification.
//
//   void T_write(mos_writer *w, const T *value);
//   bool T_read(mos_reader *r, T *out);    // false when there is something else, and then `out` holds nothing that has to be released
#ifndef MOSAIC_JSON_H
#define MOSAIC_JSON_H

#include "map.h"
#include "str.h"

// How names of fields and cases are written, in the order of `Names`: as they are given here, tagList, tag-list or TagList.
enum { MOS_NAMES_SAME, MOS_NAMES_CAMEL, MOS_NAMES_KEBAB, MOS_NAMES_PASCAL };

// Writing -------------------------------------------------------------------------------------------------------------

typedef struct mos_writer {
  mos_str out;   // with room for more than its `bytes`
  uint32_t room; // for text
  uint32_t depth;
  bool pretty, first;
  uint8_t names; // MOS_NAMES_…, which may be changed after mos_json_begin
} mos_writer;

// `mos_writer w; mos_json_begin(&w, pretty); T_write(&w, &value); mos_str text = mos_json_text(&w);`
void mos_json_begin(mos_writer *w, bool pretty);
mos_str mos_json_text(mos_writer *w);
// An object: mos_json_open(w, '{'), then mos_json_key and a value for each field, then mos_json_close(w, '}'). A list: '[', mos_json_item
// before each value, ']'. Fields that are `none` are left out. Stops the program when more than 1000 are inside each other, which can't be read either.
void mos_json_open(mos_writer *w, char bracket);
void mos_json_close(mos_writer *w, char bracket);
void mos_json_item(mos_writer *w);
void mos_json_name(mos_writer *w, const char *name, uint32_t bytes); // a key that needs no escapes
void mos_json_key(mos_writer *w, mos_str key); // keys of maps
void mos_json_key_i64(mos_writer *w, int64_t key);
void mos_json_key_u64(mos_writer *w, uint64_t key);
void mos_json_key_case(mos_writer *w, const char *name);
void mos_json_raw(mos_writer *w, const char *text, uint32_t bytes);
#define MOS_JSON_NAME(w, name) mos_json_name(w, name, (uint32_t)sizeof(name) - 1)
#define MOS_JSON_RAW(w, text) mos_json_raw(w, text, (uint32_t)sizeof(text) - 1)
void mos_json_str(mos_writer *w, mos_str s);
void mos_json_name_value(mos_writer *w, const char *name); // a case of an enum
void mos_json_char(mos_writer *w, mos_char c);
void mos_json_color(mos_writer *w, uint32_t color);
// `Instant`, `Date` and `Time`, which are texts.
void mos_json_instant(mos_writer *w, double ms);
void mos_json_date(mos_writer *w, int32_t year, int32_t month, int32_t day);
void mos_json_time(mos_writer *w, int32_t hour, int32_t minute, int32_t second);
void mos_json_f64(mos_writer *w, double x); // `null` when it isn't finite
void mos_json_f32(mos_writer *w, float x);
void mos_json_i64(mos_writer *w, int64_t x);
void mos_json_u64(mos_writer *w, uint64_t x);
MOS_INLINE void mos_json_bool(mos_writer *w, bool x) { mos_json_raw(w, x ? "true" : "false", x ? 4 : 5); }

// Reading -------------------------------------------------------------------------------------------------------------

typedef struct mos_json_error { mos_str message, path; } mos_json_error; // `JsonError`

typedef struct mos_json_box { uint32_t end, next, count; } mos_json_box; // where an object or list ends, the number of the box after it, and how much is in it
// A place in the text, and the number of the next box from there.
typedef struct mos_spot { uint32_t at, box; } mos_spot;
#define MOS_MISSING UINT32_MAX
typedef struct mos_reader {
  const char *text;
  mos_spot now; // at a value
  mos_json_box *boxes;
  uint32_t box_count, box_room, bytes;
  mos_json_error error;
  uint8_t names; // MOS_NAMES_…, which may be changed after mos_json_start
} mos_reader;

// `mos_reader r; bool ok = mos_json_start(&r, text) && T_read(&r, &value); mos_json_stop(&r);`. Without `ok`, `r.error` is the caller's.
bool mos_json_start(mos_reader *r, mos_str text); // checks the whole text
void mos_json_stop(mos_reader *r);

// For errors: these give false. mos_json_in and the like put a name in front of the path of an error on the way out. The first error in the order of the
// text is the one to give, so everything is read in that order.
bool mos_json_bad(mos_reader *r, const char *message);
bool mos_json_refused(mos_reader *r, const char *type); // a value outside of a refinement type
bool mos_json_in(mos_reader *r, const char *name);
bool mos_json_in_item(mos_reader *r, uint32_t index);
bool mos_json_in_entry(mos_reader *r, mos_spot entry); // of a map
bool mos_json_no_field(mos_reader *r, const char *name);
bool mos_json_no_item(mos_reader *r, uint32_t index);

// The value where the reader is. Where it is afterwards doesn't matter: whoever goes through several values remembers their places.
bool mos_json_null(mos_reader *r); // true when it is `null`
char mos_json_kind(const mos_reader *r); // for a value of any type: 'n' for null, 'b' for a boolean, '0' for a number, '"', '[' or '{'
bool mos_json_read_bool(mos_reader *r, bool *out);
bool mos_json_read_int_in(mos_reader *r, int64_t least, int64_t greatest, int64_t *out); // however it is written: `1e3`, `5.0`
bool mos_json_read_u64(mos_reader *r, uint64_t *out);
bool mos_json_read_f64(mos_reader *r, double *out); // `null` is NaN
bool mos_json_read_f32(mos_reader *r, float *out);
bool mos_json_read_str(mos_reader *r, mos_str *out);
bool mos_json_read_char(mos_reader *r, mos_char *out);
bool mos_json_read_color(mos_reader *r, uint32_t *out);
bool mos_json_read_instant(mos_reader *r, double *ms);
bool mos_json_read_date(mos_reader *r, int32_t *year, int32_t *month, int32_t *day);
bool mos_json_read_time(mos_reader *r, int32_t *hour, int32_t *minute, int32_t *second);
// Keys of maps, which are texts.
bool mos_json_read_key_in(mos_reader *r, int64_t least, int64_t greatest, int64_t *out);
bool mos_json_read_key_u64(mos_reader *r, uint64_t *out);
#define MOS_JSON_INT(S, T, Least, Greatest) \
  MOS_INLINE bool mos_json_read_##S(mos_reader *r, T *out) { \
    int64_t x; \
    if (!mos_json_read_int_in(r, Least, Greatest, &x)) return false; \
    *out = (T)x; \
    return true; \
  } \
  MOS_INLINE bool mos_json_read_key_##S(mos_reader *r, T *out) { \
    int64_t x; \
    if (!mos_json_read_key_in(r, Least, Greatest, &x)) return false; \
    *out = (T)x; \
    return true; \
  }
MOS_JSON_INT(i8, int8_t, INT8_MIN, INT8_MAX)
MOS_JSON_INT(i16, int16_t, INT16_MIN, INT16_MAX)
MOS_JSON_INT(i32, int32_t, INT32_MIN, INT32_MAX)
MOS_JSON_INT(i64, int64_t, INT64_MIN, INT64_MAX)
MOS_JSON_INT(u8, uint8_t, 0, UINT8_MAX)
MOS_JSON_INT(u16, uint16_t, 0, UINT16_MAX)
MOS_JSON_INT(u32, uint32_t, 0, UINT32_MAX)

// Struct: finds the fields, reads them in the order of the text, and then looks for those that aren't there.
//
//   static const char *const names[] = {"id", "text", "done", "due"};
//   mos_spot at[4 + 1];                                                        // one more than fields
//   if (!mos_json_fields(r, names, 4, at)) return false;
//   for (uint32_t i; (i = mos_json_field(r, at, 4)) < 4;) {
//     bool ok = true;
//     switch (i) {
//       case 0: ok = mos_json_read_str(r, &out->id); break;
//       case 1: ok = mos_json_read_str(r, &out->text); break;
//       case 2: ok = mos_json_read_bool(r, &out->done); break;
//       case 3: ok = !(out->due.has = !mos_json_null(r)) || mos_json_read_f64(r, &out->due.value); break;
//     }
//     if (!ok) {
//       mos_json_in_field(r, names, at, i);
//       goto fail;
//     }
//   }
//   if (!mos_json_has(at[0])) { mos_json_no_field(r, "id"); goto fail; }       // all that must be there first,
//   if (!mos_json_has(at[1])) { mos_json_no_field(r, "text"); goto fail; }
//   if (!mos_json_has(at[2])) out->done = false;                               // and then defaults, and `none`
//   if (!mos_json_has(at[3])) out->due.has = false;
//   return true;
// fail:
//   if (mos_json_has(at[1])) mos_str_drop(out->text);                          // what was read and owns something
//   if (mos_json_has(at[0])) mos_str_drop(out->id);
//   return false;
bool mos_json_fields(mos_reader *r, const char *const *names, uint32_t count, mos_spot *at);
uint32_t mos_json_field(mos_reader *r, mos_spot *at, uint32_t count); // the next one, where the reader is then, or `count`
#define MOS_JSON_READ (UINT32_C(1) << 31)
MOS_INLINE bool mos_json_has(mos_spot at) { return at.box >= MOS_JSON_READ; } // whether it was read
bool mos_json_in_field(mos_reader *r, const char *const *names, mos_spot *at, uint32_t i); // this one couldn't be read

// Struct with a `Rest`: a map from texts to `Json`, which gets every name that no field has. MOS_JSON_REST makes its functions. `names` and `at` are those of
// the other fields. The loop goes through all entries that count, and mos_json_entry gives `count` for one of the rest, and more than that at the end:
//
//   mos_json_rest rest;
//   if (!mos_json_fields_and_rest(r, names, 4, at, &rest)) return false;
//   out->rest.values = Map_new(0);
//   for (uint32_t i; (i = mos_json_entry(r, names, at, 4, &rest)) <= 4;) {
//     bool ok = false;
//     switch (i) {
//       …
//       case 4:
//         if (!Map_read_rest(r, &rest, &out->rest.values)) goto fail;
//         continue;
//     }
//     …
//   }
//   mos_json_entries_drop(rest.entries);                                       // here, and behind `fail`
typedef struct mos_json_entries mos_json_entries;
typedef struct mos_json_rest {
  mos_spot entry, next; // the one that is read, and the one after it
  uint32_t left;        // how many come after it
  mos_json_entries *entries;
} mos_json_rest;
bool mos_json_fields_and_rest(mos_reader *r, const char *const *names, uint32_t count, mos_spot *at, mos_json_rest *rest);
uint32_t mos_json_entry(mos_reader *r, const char *const *names, mos_spot *at, uint32_t count, mos_json_rest *rest); // the reader is at the value, or the key for the rest
bool mos_json_is_field(const mos_writer *w, const char *const *names, uint32_t count, mos_str key); // then the rest doesn't write it

// Enum without payloads, as a value or as a key.
bool mos_json_read_case(mos_reader *r, const char *const *names, uint32_t count, uint8_t *out);
// Enum with payloads: the number of the case. When it has one, the reader is where that is: a value, or an object with the names of the parts, or with
// their positions "0", "1" …. For errors in it: mos_json_in(r, cases[tag].name).
typedef struct mos_json_case { const char *name; bool payload; } mos_json_case;
bool mos_json_read_variant(mos_reader *r, const mos_json_case *cases, uint32_t count, uint8_t *out);
// List: how many items. The reader is at the first.
bool mos_json_list(mos_reader *r, uint32_t *count);
void mos_json_next(mos_reader *r, mos_spot after); // goes to what follows the value at this place
// Tuple: the places of `count` items. More are ignored. Read them one after the other: `r->now = at[0]`, or mos_json_no_item when that is MOS_MISSING.
bool mos_json_tuple(mos_reader *r, uint32_t count, mos_spot *at);
// Map: how many entries. The reader is at the first key; mos_json_value goes from a key to its value. MOS_JSON_MAP shows the rest: of entries with the same
// key only the last one counts, so a value that can't be read may be excused, and then the reader has to look at the one that counts.
bool mos_json_dict(mos_reader *r, uint32_t *count);
void mos_json_value(mos_reader *r, mos_spot entry);
bool mos_json_counts(mos_reader *r, mos_json_entries *entries, mos_spot entry); // goes to the value to read, if any
bool mos_json_excused(mos_reader *r, mos_json_entries **entries, mos_spot entry, uint32_t left, bool numbers);
void mos_json_entries_drop(mos_json_entries *entries);

// Collections ---------------------------------------------------------------------------------------------------------

#define MOS_JSON_LIST(Name, T, WRITE, READ) \
  MOS_LOCAL void Name##_write(mos_writer *w, const Name *value) { \
    mos_json_open(w, '['); \
    MOS_EACH(T, x, *value) { \
      mos_json_item(w); \
      WRITE(w, x); \
    } \
    mos_json_close(w, ']'); \
  } \
  MOS_LOCAL bool Name##_read(mos_reader *r, Name *out) { \
    uint32_t count = 0; \
    if (!mos_json_list(r, &count)) return false; \
    Name xs = Name##_new(count); \
    for (uint32_t i = 0; i < count; i++) { \
      mos_spot at = r->now; \
      if (!READ(r, &xs->at[i])) { \
        Name##_drop(xs); \
        return mos_json_in_item(r, i); \
      } \
      xs->head.count++; \
      mos_json_next(r, at); \
    } \
    *out = xs; \
    return true; \
  }

// Map: an object. WRITE_K(w, key) and READ_K are those for keys, and DROP_K that of the map.
#define MOS_JSON_MAP(Name, K, V, WRITE_K, WRITE_V, READ_K, READ_V, DROP_K) \
  MOS_LOCAL void Name##_write(mos_writer *w, const Name *value) { \
    mos_json_open(w, '{'); \
    MOS_ENTRIES(Name, e, *value) { \
      WRITE_K(w, &e->key); \
      WRITE_V(w, &e->value); \
    } \
    mos_json_close(w, '}'); \
  } \
  MOS_LOCAL bool Name##_read(mos_reader *r, Name *out) { \
    uint32_t left = 0; \
    if (!mos_json_dict(r, &left)) return false; \
    Name m = Name##_new(left); \
    mos_json_entries *entries = NULL; \
    bool ok = true; \
    while (ok && left-- > 0) { \
      mos_spot entry = r->now; \
      K key = {0}; \
      ok = READ_K(r, &key); \
      if (ok) { \
        while (ok && mos_json_counts(r, entries, entry)) { \
          V value = {0}; \
          if ((ok = READ_V(r, &value))) { \
            Name##_put(&m, key, value); \
            break; \
          } \
          ok = mos_json_excused(r, &entries, entry, left, _Generic(key, mos_str: false, default: true)); \
        } \
        DROP_K(&key); \
      } \
      if (!ok) { \
        mos_json_in_entry(r, entry); \
        break; \
      } \
      mos_json_value(r, entry); \
      mos_json_next(r, r->now); \
    } \
    mos_json_entries_drop(entries); \
    if (ok) *out = m; \
    else Name##_drop(m); \
    return ok; \
  }

// The entries of a `Rest`, between or behind those of a struct. Name is the map.
#define MOS_JSON_REST(Name, V, WRITE_V, READ_V) \
  MOS_LOCAL void Name##_write_rest(mos_writer *w, const Name *value, const char *const *names, uint32_t count) { \
    MOS_ENTRIES(Name, e, *value) { \
      if (mos_json_is_field(w, names, count, e->key)) continue; \
      mos_json_key(w, e->key); \
      WRITE_V(w, &e->value); \
    } \
  } \
  MOS_LOCAL bool Name##_read_rest(mos_reader *r, mos_json_rest *rest, Name *out) { \
    mos_str key = NULL; \
    bool ok = mos_json_read_str(r, &key); \
    if (ok) { \
      while (ok && mos_json_counts(r, rest->entries, rest->entry)) { \
        V value = {0}; \
        if ((ok = READ_V(r, &value))) { \
          Name##_put(out, key, value); \
          break; \
        } \
        ok = mos_json_excused(r, &rest->entries, rest->entry, rest->left, false); \
      } \
      mos_str_drop(key); \
    } \
    return ok || mos_json_in_entry(r, rest->entry); \
  }

#define MOS_JSON_SET(Name, K, WRITE, READ, DROP) \
  MOS_LOCAL void Name##_write(mos_writer *w, const Name *value) { \
    mos_json_open(w, '['); \
    MOS_ENTRIES(Name, e, *value) { \
      mos_json_item(w); \
      WRITE(w, &e->key); \
    } \
    mos_json_close(w, ']'); \
  } \
  MOS_LOCAL bool Name##_read(mos_reader *r, Name *out) { \
    uint32_t count = 0; \
    if (!mos_json_list(r, &count)) return false; \
    Name m = Name##_new(count); \
    for (uint32_t i = 0; i < count; i++) { \
      mos_spot at = r->now; \
      K key = {0}; \
      if (!READ(r, &key)) { \
        Name##_drop(m); \
        return mos_json_in_item(r, i); \
      } \
      Name##_insert(&m, key); \
      DROP(&key); \
      mos_json_next(r, at); \
    } \
    *out = m; \
    return true; \
  }

// Writing and reading through pointers, for the parameters above.
#define MOS_WRITE_STR(w, p) mos_json_str(w, *(p))
#define MOS_WRITE_INT(w, p) mos_json_i64(w, *(p))
#define MOS_WRITE_U64(w, p) mos_json_u64(w, *(p))
#define MOS_WRITE_F64(w, p) mos_json_f64(w, *(p))
#define MOS_WRITE_F32(w, p) mos_json_f32(w, *(p))
#define MOS_WRITE_BOOL(w, p) mos_json_bool(w, *(p))
#define MOS_WRITE_CHAR(w, p) mos_json_char(w, *(p))
#define MOS_WRITE_COLOR(w, p) mos_json_color(w, *(p))
#define MOS_WRITE_STR_KEY(w, p) mos_json_key(w, *(p))
#define MOS_WRITE_INT_KEY(w, p) mos_json_key_i64(w, *(p))
#define MOS_WRITE_U64_KEY(w, p) mos_json_key_u64(w, *(p))

#endif
