// JSON for machine code: every type is described as data, instead of having two functions of its own as in C. What is read and written, and
// what an error says, is all in mosaic/json.h; this only walks through the types. mosaic_low/src/lower/json.rs makes the data.
#include "direct.h"
#include "mosaic/json.h"

enum {
  BOOL, INT, F32, F64, STR, CHAR, COLOR, CASE,
  NO_NUMBER, NO_POINTER, NO_BOX, NO_VALUE, // optionals: `none` is a number, null, null instead of a box, or a `bool` that is false
  LIST, SET, MAP, STRUCT, TUPLE, ENUM, REFINED,
  ANY, INSTANT, DATE, TIME // `Json`, and structs that are texts
};
enum { I8, I16, I32, I64, U8, U16, U32, U64 };

typedef struct mosc_json mosc_json;
typedef struct {
  const mosc_json *type;
  void (*otherwise)(void *place); // writes the default, if it has one
  uint32_t at, box_size, box_at;  // with a size, it is in a box
  uint32_t leaves_out;            // it isn't written when it is `none`
} part;
typedef struct {
  const char *const *names;
  const part *parts;
  uint32_t count;
  bool is_alone; // a payload without a name
} object;
struct mosc_json {
  uint32_t what, count; // the kind of an integer, or how many cases
  uint32_t at, size;    // of an optional: `none`, or where the value or the `bool` is, and the size of a box. The size of an item
  const mosc_json *of, *value;
  void (*drop)(void *value); // null when nothing in it is counted
  bool (*holds)(const void *value);
  const void *names;   // of cases, or `mos_json_case` with payloads. Of a refinement type, its name
  const object *parts; // of an enum, one for each case
  const void *kind;    // `mos_type` of items, or `mosc_map_kind`
};

static bool is_optional(const mosc_json *t) { return t->what >= NO_NUMBER && t->what <= NO_VALUE; }
static const mosc_json *base(const mosc_json *t) {
  while (t->what == REFINED) t = t->of;
  return t;
}
static bool is_none(const mosc_json *t, const char *x) {
  switch (t->what) {
    case NO_NUMBER: return *(const uint8_t *)x == t->at;
    case NO_VALUE: return !x[t->at];
    default: return !*(const void *const *)(const void *)x;
  }
}
// Whether the reader is at `null`, and then writes `none`.
static bool set_none(const mosc_json *t, char *out) {
  switch (t->what) {
    case NO_NUMBER: *out = (char)t->at; break;
    case NO_VALUE: out[t->at] = 0; break;
    default: *(void **)(void *)out = NULL;
  }
  return true;
}

// Writing ------------------------------------------------------------------------------------------------------------

static int64_t int_at(const mosc_json *t, const void *x) {
  switch (t->count) {
    case I8: return *(const int8_t *)x;
    case I16: return *(const int16_t *)x;
    case I32: return *(const int32_t *)x;
    case U8: return *(const uint8_t *)x;
    case U16: return *(const uint16_t *)x;
    case U32: return *(const uint32_t *)x;
    default: return *(const int64_t *)x;
  }
}
static void put_key(mos_writer *w, const mosc_json *t, const void *x) {
  t = base(t);
  if (t->what == STR) mos_json_key(w, *(const mos_str *)x);
  else if (t->what == CASE) mos_json_key_case(w, ((const char *const *)t->names)[*(const uint8_t *)x]);
  else if (t->count == U64) mos_json_key_u64(w, *(const uint64_t *)x);
  else mos_json_key_i64(w, int_at(t, x));
}
static void put(mos_writer *w, const mosc_json *t, const char *place);
static void put_part(mos_writer *w, const part *p, const char *x) {
  x += p->at;
  put(w, p->type, p->box_size ? *(const char *const *)(const void *)x + p->box_at : x);
}
static void put_object(mos_writer *w, const object *o, const char *x) {
  mos_json_open(w, '{');
  for (uint32_t i = 0; i < o->count; i++) {
    const mosc_json *t = base(o->parts[i].type);
    if (o->parts[i].leaves_out && is_optional(t) && is_none(t, x + o->parts[i].at)) continue;
    mos_json_name(w, o->names[i], (uint32_t)strlen(o->names[i]));
    put_part(w, &o->parts[i], x);
  }
  mos_json_close(w, '}');
}
static void put_variant(mos_writer *w, const mosc_json *t, const char *x) {
  uint8_t tag = *(const uint8_t *)x;
  const char *name = ((const mos_json_case *)t->names)[tag].name;
  const object *o = &t->parts[tag];
  if (!o->count) {
    mos_json_name_value(w, name);
    return;
  }
  mos_json_open(w, '{');
  mos_json_name(w, name, (uint32_t)strlen(name));
  if (o->is_alone) put_part(w, o->parts, x);
  else put_object(w, o, x);
  mos_json_close(w, '}');
}
static void put_items(mos_writer *w, const mosc_json *t, const char *item, uint32_t count) {
  mos_json_open(w, '[');
  for (uint32_t i = 0; i < count; i++, item += t->size) mos_json_item(w), put(w, t->of, item);
  mos_json_close(w, ']');
}
static void put_entries(mos_writer *w, const mosc_json *t, const mos_map *m) {
  const mosc_map_kind *kind = t->kind;
  char open = t->what == MAP ? '{' : '[';
  mos_json_open(w, open);
  for (uint32_t i = 0; i < m->used; i++) {
    const char *entry = mosc_entry(m, i, kind);
    if (!*(const uint32_t *)(const void *)entry) continue;
    if (t->what == MAP) put_key(w, t->of, entry + kind->key_at), put(w, t->value, entry + kind->value_at);
    else mos_json_item(w), put(w, t->of, entry + kind->key_at);
  }
  mos_json_close(w, t->what == MAP ? '}' : ']');
}
// A `Json`: what is in the case, and `null` for the one with nothing.
static void put_any(mos_writer *w, const mosc_json *t, const char *x) {
  const object *o = &t->parts[*(const uint8_t *)x];
  if (o->count) put_part(w, o->parts, x);
  else MOS_JSON_RAW(w, "null");
}
static double f64_in(const mosc_json *t, const char *x) { return *(const double *)(const void *)(x + t->parts->parts[0].at); }
static int32_t i32_in(const mosc_json *t, const char *x, uint32_t i) { return *(const int32_t *)(const void *)(x + t->parts->parts[i].at); }
static void put(mos_writer *w, const mosc_json *t, const char *place) {
  t = base(t);
  const void *x = place;
  if (is_optional(t)) {
    if (is_none(t, place)) MOS_JSON_RAW(w, "null");
    else put(w, t->of, t->what == NO_BOX ? *(const char *const *)x + t->at : place);
    return;
  }
  switch (t->what) {
    case BOOL: mos_json_bool(w, *(const bool *)x); break;
    case INT:
      if (t->count == U64) mos_json_u64(w, *(const uint64_t *)x);
      else mos_json_i64(w, int_at(t, x));
      break;
    case F32: mos_json_f32(w, *(const float *)x); break;
    case F64: mos_json_f64(w, *(const double *)x); break;
    case STR: mos_json_str(w, *(const mos_str *)x); break;
    case CHAR: mos_json_char(w, *(const mos_char *)x); break;
    case COLOR: mos_json_color(w, *(const uint32_t *)x); break;
    case CASE: mos_json_name_value(w, ((const char *const *)t->names)[*(const uint8_t *)x]); break;
    case LIST: put_items(w, t, (const char *)(*(const mos_list *const *)x + 1), (*(const mos_list *const *)x)->count); break;
    case STRUCT: put_object(w, t->parts, place); break;
    case TUPLE:
      mos_json_open(w, '[');
      for (uint32_t i = 0; i < t->parts->count; i++) mos_json_item(w), put_part(w, &t->parts->parts[i], place);
      mos_json_close(w, ']');
      break;
    case ENUM: put_variant(w, t, place); break;
    case ANY: put_any(w, t, place); break;
    case INSTANT: mos_json_instant(w, f64_in(t, place)); break;
    case DATE: mos_json_date(w, i32_in(t, place, 0), i32_in(t, place, 1), i32_in(t, place, 2)); break;
    case TIME: mos_json_time(w, i32_in(t, place, 0), i32_in(t, place, 1), i32_in(t, place, 2)); break;
    default: put_entries(w, t, *(const mos_map *const *)x);
  }
}
mos_str mosc_json_encode(const void *value, const mosc_json *type, bool pretty, uint8_t names) {
  mos_writer w;
  mos_json_begin(&w, pretty), w.names = names;
  put(&w, type, value);
  return mos_json_text(&w);
}

// Reading ------------------------------------------------------------------------------------------------------------
// As in mosaic/json.h: when something can't be read, `out` holds nothing that has to be released.

static bool get(mos_reader *r, const mosc_json *t, char *out);
static void drop(const mosc_json *t, void *x) {
  if (t->drop) t->drop(x);
}
// Whether a condition holds. When it stops the program, it doesn't, and the program goes on.
bool mosc_holds(bool (*condition)(const void *value), const void *value) {
  jmp_buf here, *outer = mos_trying;
  volatile bool is_true = false;
  mos_trying = &here;
  if (setjmp(here) == 0) is_true = condition(value);
  mos_trying = outer;
  return is_true;
}
static bool accept(mos_reader *r, const mosc_json *t, char *out) {
  if (mosc_holds(t->holds, out)) return true;
  drop(t, out);
  return mos_json_refused(r, t->names);
}
static bool get_int(mos_reader *r, const mosc_json *t, void *out) {
  switch (t->count) {
    case I8: return mos_json_read_i8(r, out);
    case I16: return mos_json_read_i16(r, out);
    case I32: return mos_json_read_i32(r, out);
    case I64: return mos_json_read_i64(r, out);
    case U8: return mos_json_read_u8(r, out);
    case U16: return mos_json_read_u16(r, out);
    case U32: return mos_json_read_u32(r, out);
    default: return mos_json_read_u64(r, out);
  }
}
static bool get_key(mos_reader *r, const mosc_json *t, char *place) {
  void *out = place;
  if (t->what == REFINED) return get_key(r, t->of, place) && accept(r, t, place);
  if (t->what != INT) return get(r, t, place);
  switch (t->count) {
    case I8: return mos_json_read_key_i8(r, out);
    case I16: return mos_json_read_key_i16(r, out);
    case I32: return mos_json_read_key_i32(r, out);
    case I64: return mos_json_read_key_i64(r, out);
    case U8: return mos_json_read_key_u8(r, out);
    case U16: return mos_json_read_key_u16(r, out);
    case U32: return mos_json_read_key_u32(r, out);
    default: return mos_json_read_key_u64(r, out);
  }
}
// Where a part goes. One in a box gets it now.
static char *open_part(const part *p, char *out) {
  out += p->at;
  if (!p->box_size) return out;
  char *box = mosc_box_new(p->box_size);
  *(char **)(void *)out = box;
  return box + p->box_at;
}
static void close_part(const part *p, char *out) { // what is in it holds nothing any more
  if (p->box_size) mos_free(*(void **)(void *)(out + p->at), p->box_size);
}
static bool get_part(mos_reader *r, const part *p, char *out) {
  if (get(r, p->type, open_part(p, out))) return true;
  close_part(p, out);
  return false;
}
static void drop_part(const part *p, char *out) {
  drop(p->type, p->box_size ? *(char **)(void *)(out + p->at) + p->box_at : out + p->at);
  close_part(p, out);
}
// Fills what isn't there, if everything else is.
static bool complete(mos_reader *r, const object *o, const mos_spot *at, char *out) {
  for (uint32_t i = 0; i < o->count; i++) {
    const part *p = &o->parts[i];
    if (!mos_json_has(at[i]) && !p->otherwise && !is_optional(base(p->type))) return mos_json_no_field(r, o->names[i]);
  }
  for (uint32_t i = 0; i < o->count; i++) {
    const part *p = &o->parts[i];
    if (mos_json_has(at[i])) continue;
    char *place = open_part(p, out);
    if (p->otherwise) p->otherwise(place);
    else set_none(base(p->type), place);
  }
  return true;
}
static bool get_object(mos_reader *r, const object *o, char *out) {
  size_t bytes = (o->count + 1) * sizeof(mos_spot);
  mos_spot *at = mos_alloc(bytes);
  bool ok = mos_json_fields(r, o->names, o->count, at);
  if (ok) {
    for (uint32_t i; ok && (i = mos_json_field(r, at, o->count)) < o->count;) {
      ok = get_part(r, &o->parts[i], out);
      if (!ok) mos_json_in_field(r, o->names, at, i);
    }
    ok = ok && complete(r, o, at, out);
    for (uint32_t i = o->count; !ok && i-- > 0;)
      if (mos_json_has(at[i])) drop_part(&o->parts[i], out);
  }
  mos_free(at, bytes);
  return ok;
}
static bool get_tuple(mos_reader *r, const object *o, char *out) {
  size_t bytes = o->count * sizeof(mos_spot);
  mos_spot *at = mos_alloc(bytes);
  bool ok = mos_json_tuple(r, o->count, at);
  for (uint32_t i = 0; ok && i < o->count; i++) {
    if (at[i].at == MOS_MISSING) ok = mos_json_no_item(r, i);
    else {
      r->now = at[i];
      ok = get_part(r, &o->parts[i], out) || mos_json_in_item(r, i);
    }
    while (!ok && i-- > 0) drop_part(&o->parts[i], out);
  }
  mos_free(at, bytes);
  return ok;
}
static bool get_variant(mos_reader *r, const mosc_json *t, char *out) {
  const mos_json_case *cases = t->names;
  uint8_t tag;
  if (!mos_json_read_variant(r, cases, t->count, &tag)) return false;
  *(uint8_t *)out = tag;
  const object *o = &t->parts[tag];
  return !o->count || (o->is_alone ? get_part(r, o->parts, out) : get_object(r, o, out)) || mos_json_in(r, cases[tag].name);
}
static bool get_list(mos_reader *r, const mosc_json *t, mos_list **out) {
  uint32_t count = 0;
  if (!mos_json_list(r, &count)) return false;
  mos_list *xs = mos_list_new(count, t->size);
  for (uint32_t i = 0; i < count; i++) {
    mos_spot at = r->now;
    if (!get(r, t->of, (char *)(xs + 1) + (size_t)i * t->size)) {
      mos_list_free(xs, t->kind);
      return mos_json_in_item(r, i);
    }
    xs->count++;
    mos_json_next(r, at);
  }
  *out = xs;
  return true;
}
static bool get_set(mos_reader *r, const mosc_json *t, mos_map **out) {
  uint32_t count = 0;
  if (!mos_json_list(r, &count)) return false;
  const mosc_map_kind *kind = t->kind;
  mos_map *m = mos_map_new(count, &kind->entry);
  char *key = mos_alloc(kind->key->size);
  bool ok = true;
  for (uint32_t i = 0; ok && i < count; i++) {
    mos_spot at = r->now;
    ok = get(r, t->of, key) || mos_json_in_item(r, i);
    if (!ok) break;
    m = mosc_map_put(m, key, NULL, kind);
    drop(t->of, key);
    mos_json_next(r, at);
  }
  mos_free(key, kind->key->size);
  if (ok) *out = m;
  else if (mos_left(m)) mos_map_free(m, &kind->entry);
  return ok;
}
// Of entries with the same key only the last one counts, so a value that can't be read may be excused: see MOS_JSON_MAP.
static bool get_map(mos_reader *r, const mosc_json *t, mos_map **out) {
  uint32_t left = 0;
  if (!mos_json_dict(r, &left)) return false;
  const mosc_map_kind *kind = t->kind;
  mos_map *m = mos_map_new(left, &kind->entry);
  mos_json_entries *entries = NULL;
  char *key = mos_alloc(kind->key->size), *value = mos_alloc(kind->value_size);
  bool ok = true;
  while (left-- > 0) {
    mos_spot entry = r->now;
    ok = get_key(r, t->of, key);
    if (ok) {
      while (ok && mos_json_counts(r, entries, entry)) {
        if ((ok = get(r, t->value, value))) {
          m = mosc_map_put(m, key, value, kind);
          break;
        }
        ok = mos_json_excused(r, &entries, entry, left, base(t->of)->what != STR);
      }
      drop(t->of, key);
    }
    if (!ok) {
      mos_json_in_entry(r, entry);
      break;
    }
    mos_json_value(r, entry);
    mos_json_next(r, r->now);
  }
  mos_json_entries_drop(entries);
  mos_free(key, kind->key->size), mos_free(value, kind->value_size);
  if (ok) *out = m;
  else if (mos_left(m)) mos_map_free(m, &kind->entry);
  return ok;
}
// A `Json`: the case is the one for the kind of value that is there.
static bool get_any(mos_reader *r, const mosc_json *t, char *out) {
  static const char kinds[] = "nb0\"[{"; // in the order of `JsonCase`
  uint8_t tag = (uint8_t)(strchr(kinds, mos_json_kind(r)) - kinds);
  *(uint8_t *)out = tag;
  const object *o = &t->parts[tag];
  return !o->count || get_part(r, o->parts, out);
}
static double *f64_of(const mosc_json *t, char *x) { return (double *)(void *)(x + t->parts->parts[0].at); }
static int32_t *i32_of(const mosc_json *t, char *x, uint32_t i) { return (int32_t *)(void *)(x + t->parts->parts[i].at); }
static bool get(mos_reader *r, const mosc_json *t, char *place) {
  void *out = place;
  // A `Json` can be `null` itself.
  if (is_optional(t) && base(t->of)->what != ANY && mos_json_null(r)) return set_none(t, place);
  switch (t->what) {
    case BOOL: return mos_json_read_bool(r, out);
    case INT: return get_int(r, t, out);
    case F32: return mos_json_read_f32(r, out);
    case F64: return mos_json_read_f64(r, out);
    case STR: return mos_json_read_str(r, out);
    case CHAR: return mos_json_read_char(r, out);
    case COLOR: return mos_json_read_color(r, out);
    case CASE: return mos_json_read_case(r, t->names, t->count, out);
    case NO_NUMBER:
    case NO_POINTER: return get(r, t->of, place);
    case NO_BOX: return get_part(r, &(part){t->of, NULL, 0, t->size, t->at, 0}, place);
    case NO_VALUE: return place[t->at] = 1, get(r, t->of, place);
    case LIST: return get_list(r, t, out);
    case SET: return get_set(r, t, out);
    case MAP: return get_map(r, t, out);
    case STRUCT: return get_object(r, t->parts, place);
    case TUPLE: return get_tuple(r, t->parts, place);
    case ENUM: return get_variant(r, t, place);
    case ANY: return get_any(r, t, place);
    case INSTANT: return mos_json_read_instant(r, f64_of(t, place));
    case DATE: return mos_json_read_date(r, i32_of(t, place, 0), i32_of(t, place, 1), i32_of(t, place, 2));
    case TIME: return mos_json_read_time(r, i32_of(t, place, 0), i32_of(t, place, 1), i32_of(t, place, 2));
    default: return get(r, t->of, place) && accept(r, t, place);
  }
}
bool mosc_json_decode(mos_str text, const mosc_json *type, uint8_t names, void *value, mos_json_error *error) {
  mos_reader r;
  bool ok = mos_json_start(&r, text) && (r.names = names, get(&r, type, value));
  mos_json_stop(&r);
  if (!ok) *error = r.error;
  return ok;
}
