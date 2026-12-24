// JSON. The code generator makes a function that writes and one that reads for each type, out of these parts; the macros at the end do it for
// collections. How values look is described in std/core/json.mos.
//
//   void T_write(mos_writer *w, const T *value);
//   bool T_read(mos_reader *r, T *out);    // false when there is something else, and then `out` holds nothing that has to be released
#ifndef MOSAIC_JSON_H
#define MOSAIC_JSON_H

#include "map.h"
#include "str.h"

// Writing -------------------------------------------------------------------------------------------------------------

typedef struct mos_writer {
  mos_str out;   // with room for more than its `bytes`
  uint32_t room; // for text
  uint32_t depth;
  bool pretty, first;
} mos_writer;

// `mos_writer w; mos_json_begin(&w, pretty); T_write(&w, &value); mos_str text = mos_json_text(&w);`
void mos_json_begin(mos_writer *w, bool pretty);
mos_str mos_json_text(mos_writer *w);
// An object: mos_json_open(w, '{'), then mos_json_key and a value for each field, then mos_json_close(w, '}'). A list: '[', mos_json_item
// before each value, ']'.
void mos_json_open(mos_writer *w, char bracket);
void mos_json_close(mos_writer *w, char bracket);
void mos_json_item(mos_writer *w);
void mos_json_name(mos_writer *w, const char *name, uint32_t bytes); // a key that needs no escapes
void mos_json_key(mos_writer *w, mos_str key);
void mos_json_raw(mos_writer *w, const char *text, uint32_t bytes);
#define MOS_JSON_NAME(w, name) mos_json_name(w, name, (uint32_t)sizeof(name) - 1)
#define MOS_JSON_RAW(w, text) mos_json_raw(w, text, (uint32_t)sizeof(text) - 1)
void mos_json_str(mos_writer *w, mos_str s);
void mos_json_name_value(mos_writer *w, const char *name); // a case of an enum
void mos_json_char(mos_writer *w, mos_char c);
void mos_json_f64(mos_writer *w, double x); // `null` when it isn't finite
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
} mos_reader;

// `mos_reader r; bool ok = mos_json_start(&r, text) && T_read(&r, &value); mos_json_stop(&r);`. Without `ok`, `r.error` is the caller's.
bool mos_json_start(mos_reader *r, mos_str text); // checks the whole text
void mos_json_stop(mos_reader *r);

// For errors: these give false. mos_json_in and the like put a name in front of the path of an error on the way out.
bool mos_json_bad(mos_reader *r, const char *message);
bool mos_json_in(mos_reader *r, const char *name);
bool mos_json_in_item(mos_reader *r, uint32_t index);
bool mos_json_in_key(mos_reader *r, mos_str given);
bool mos_json_no_field(mos_reader *r, const char *name);

// The value where the reader is. Where it is afterwards doesn't matter: whoever goes through several values remembers their places.
bool mos_json_null(mos_reader *r); // true when it is `null`
bool mos_json_read_bool(mos_reader *r, bool *out);
bool mos_json_read_i32(mos_reader *r, int32_t *out);
bool mos_json_read_i64(mos_reader *r, int64_t least, int64_t greatest, int64_t *out); // for all smaller ints too
bool mos_json_read_u64(mos_reader *r, uint64_t *out);
bool mos_json_read_f64(mos_reader *r, double *out);
bool mos_json_read_str(mos_reader *r, mos_str *out);
bool mos_json_read_char(mos_reader *r, mos_char *out);

// Struct: finds the fields first, and then reads each at its place, in the order of the struct:
//   mos_spot at[2];
//   if (!mos_json_fields(r, names, 2, at)) return false;
//   if (!mos_json_go(r, at[0])) return mos_json_no_field(r, "id");      // or the default value
//   if (!mos_json_read_i32(r, &out->id)) return mos_json_in(r, "id");
bool mos_json_fields(mos_reader *r, const char *const *names, uint32_t count, mos_spot *at); // MOS_MISSING where there is none
MOS_INLINE bool mos_json_go(mos_reader *r, mos_spot to) {
  if (to.at == MOS_MISSING) return false;
  r->now = to;
  return true;
}
// Enum without payloads.
bool mos_json_read_case(mos_reader *r, const char *const *names, uint32_t count, uint8_t *out);
// Enum with payloads: the number of the case, and whether it has one, where the reader is then.
bool mos_json_read_variant(mos_reader *r, const char *const *names, uint32_t count, uint8_t *out, bool *payload);
bool mos_json_no_payload(mos_reader *r, const char *name); // the case needs one
// List: how many items. The reader is at the first.
bool mos_json_list(mos_reader *r, uint32_t *count);
void mos_json_next(mos_reader *r, mos_spot after); // goes to what follows the value at this place
// Tuple: at least `count` items, and more are ignored.
bool mos_json_tuple(mos_reader *r, uint32_t count, mos_spot *at);
// Map with text keys: how many entries. mos_json_entry reads a key and goes to its value.
bool mos_json_dict(mos_reader *r, uint32_t *count);
mos_str mos_json_entry(mos_reader *r);
bool mos_json_again(mos_reader *r, mos_str key, mos_spot at, uint32_t left); // goes to the last of the entries after this value that have its key: it counts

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
    uint32_t count; \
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

// Map<string, V>
#define MOS_JSON_DICT(Name, V, WRITE_V, READ_V) \
  MOS_LOCAL void Name##_write(mos_writer *w, const Name *value) { \
    mos_json_open(w, '{'); \
    MOS_ENTRIES(Name, e, *value) { \
      mos_json_key(w, e->key); \
      WRITE_V(w, &e->value); \
    } \
    mos_json_close(w, '}'); \
  } \
  MOS_LOCAL bool Name##_read(mos_reader *r, Name *out) { \
    uint32_t count; \
    if (!mos_json_dict(r, &count)) return false; \
    Name m = Name##_new(count); \
    for (; count > 0; count--) { \
      mos_str key = mos_json_entry(r); \
      mos_spot at = r->now; \
      V value; \
      if (READ_V(r, &value) || (mos_json_again(r, key, at, count - 1) && READ_V(r, &value))) { \
        Name##_put(&m, key, value); \
      } else { \
        Name##_drop(m); \
        return mos_json_in_key(r, key); \
      } \
      mos_str_drop(key); \
      mos_json_next(r, at); \
    } \
    *out = m; \
    return true; \
  }

// Map with other keys: a list of pairs. DROP_K takes a pointer to a key.
#define MOS_JSON_PAIRS(Name, K, V, WRITE_K, WRITE_V, READ_K, READ_V, DROP_K) \
  MOS_LOCAL void Name##_write(mos_writer *w, const Name *value) { \
    mos_json_open(w, '['); \
    MOS_ENTRIES(Name, e, *value) { \
      mos_json_item(w); \
      mos_json_open(w, '['); \
      mos_json_item(w); \
      WRITE_K(w, &e->key); \
      mos_json_item(w); \
      WRITE_V(w, &e->value); \
      mos_json_close(w, ']'); \
    } \
    mos_json_close(w, ']'); \
  } \
  MOS_LOCAL bool Name##_read(mos_reader *r, Name *out) { \
    uint32_t count, part = 0; \
    if (!mos_json_list(r, &count)) return false; \
    Name m = Name##_new(count); \
    for (uint32_t i = 0; i < count; i++) { \
      mos_spot at[2], pair = r->now; \
      K key; \
      V value; \
      bool ok = mos_json_tuple(r, 2, at); \
      if (ok) { \
        part = 0, r->now = at[0]; \
        if ((ok = READ_K(r, &key))) { \
          part = 1, r->now = at[1]; \
          if ((ok = READ_V(r, &value))) Name##_put(&m, key, value); \
          DROP_K(&key); \
        } \
        if (!ok) mos_json_in_item(r, part); \
      } \
      if (!ok) { \
        Name##_drop(m); \
        return mos_json_in_item(r, i); \
      } \
      mos_json_next(r, pair); \
    } \
    *out = m; \
    return true; \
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
    uint32_t count; \
    if (!mos_json_list(r, &count)) return false; \
    Name m = Name##_new(count); \
    for (uint32_t i = 0; i < count; i++) { \
      mos_spot at = r->now; \
      K key; \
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
#define MOS_WRITE_F64(w, p) mos_json_f64(w, *(p))
#define MOS_WRITE_BOOL(w, p) mos_json_bool(w, *(p))

#endif
