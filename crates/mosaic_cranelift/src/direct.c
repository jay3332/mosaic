// Functions that machine code calls and the core has only in headers: written out as macros or inline, or with a struct as a parameter or result.
// `out` is where a result goes that doesn't fit into a register. The list of all of them is in mosaic_low/src/core.rs.
#include "direct.h"
#include "mosaic/fn.h"
#include "mosaic/str.h"

void *mosc_box_new(int64_t size) {
  uint32_t *block = (uint32_t *)mos_alloc((size_t)size);
  *block = 1;
  return block;
}
void *mosc_fn_new(const mos_fn *closure) { return mos_fn_new(closure); }

// Text ---------------------------------------------------------------------------------------------------------------

void mosc_str_free(mos_str s) { mos_free(s, mos_str_size(s->bytes)); }
mos_str mosc_str_extend(mos_str given, const mos_part *parts, uint32_t count) {
  mos_str_extend(&given, parts, count);
  return given;
}
bool mosc_str_eq(mos_str a, mos_str b) { return mos_str_eq(a, b); }
bool mosc_str_eq_some(mos_str a, mos_str b) { return mos_str_eq_some(a, b); }
int32_t mosc_str_order(mos_str a, mos_str b) { return mos_str_order(a, b); }
uint32_t mosc_str_hash_some(mos_str s) { return mos_str_hash_some(s); }
void mosc_str_index_of(mos_opt_i32 *out, mos_str s, mos_str part, int32_t from) { *out = mos_str_index_of(s, part, from); }
void mosc_i32_parse(mos_opt_i32 *out, mos_str text) { *out = mos_i32_parse(text); }
void mosc_i64_parse(mos_opt_i64 *out, mos_str text) { *out = mos_i64_parse(text); }
void mosc_f64_parse(mos_opt_f64 *out, mos_str text) { *out = mos_f64_parse(text); }
uint32_t mosc_char_next(const char **at) { return mos_char_next(at); }
void mosc_char_from_code(mos_opt_u32 *out, int32_t code) { *out = mos_char_from_code(code); }

// Numbers ------------------------------------------------------------------------------------------------------------

int32_t mosc_truncate(double x, mos_at at) { return mos_truncate(x, at); }
int32_t mosc_round(double x, mos_at at) { return mos_round(x, at); }
int32_t mosc_floor_i32(double x, mos_at at) { return mos_floor_i32(x, at); }
int32_t mosc_ceil(double x, mos_at at) { return mos_ceil(x, at); }
double mosc_fmod(double a, double b) { return mos_fmod(a, b); }
void mosc_i32_from(mos_opt_i32 *out, double x) { *out = mos_i32_from(x); }
void mosc_i64_from(mos_opt_i64 *out, double x) { *out = mos_i64_from(x); }
uint32_t mosc_hash_u64(uint64_t x) { return mos_hash_u64(x); }
uint32_t mosc_hash_f64(double x) { return mos_hash_f64(x); }
void mosc_color_parse(mos_opt_u32 *out, mos_str text) { *out = mos_color_parse(text); }
uint32_t mosc_color_from_channels(int32_t r, int32_t g, int32_t b, int32_t a) { return mos_color_from_channels(r, g, b, a); }

int64_t mosc_saturating_add_i64(int64_t a, int64_t b) { return mos_saturating_add_i64(a, b); }
int64_t mosc_saturating_sub_i64(int64_t a, int64_t b) { return mos_saturating_sub_i64(a, b); }
uint64_t mosc_saturating_add_u64(uint64_t a, uint64_t b) { return mos_saturating_add_u64(a, b); }
uint64_t mosc_saturating_sub_u64(uint64_t a, uint64_t b) { return mos_saturating_sub_u64(a, b); }
uint64_t mosc_f64_bits(double x) { return mos_f64_bits(x); }
double mosc_f64_of_bits(uint64_t bits) { return mos_f64_of_bits(bits); }
uint32_t mosc_f32_bits(float x) { return mos_f32_bits(x); }
float mosc_f32_of_bits(uint32_t bits) { return mos_f32_of_bits(bits); }
double mosc_fma(double a, double b, double c) { return mos_fma(a, b, c); }
float mosc_fmaf(float a, float b, float c) { return mos_fmaf(a, b, c); }

// Dates --------------------------------------------------------------------------------------------------------------

void mosc_instant_parse(mos_opt_f64 *out, mos_str text) { *out = mos_instant_parse(text); }
void mosc_date_parse(mos_opt_i32 *out, mos_str text) { *out = mos_date_parse(text); }
void mosc_time_parse(mos_opt_i32 *out, mos_str text) { *out = mos_time_parse(text); }

// Maps and sets ------------------------------------------------------------------------------------------------------

static uint32_t find(const mos_map *m, const void *key, uint32_t hash, const mosc_map_kind *kind) {
  uint32_t mask = m->mask;
  if (mask == 0) {
    for (uint32_t i = 0; i < m->used; i++) {
      const char *entry = mosc_entry(m, i, kind);
      if (*(const uint32_t *)(const void *)entry == hash && kind->same(entry + kind->key_at, key)) return i;
    }
    return UINT32_MAX;
  }
  const uint32_t *table = mos_map_table(m, kind->entry.size);
  for (uint32_t i = hash & mask;; i = (i + 1) & mask) {
    uint32_t slot = table[i];
    if (slot == 0) return UINT32_MAX;
    if (((slot ^ hash) & ~mask) == 0) {
      uint32_t position = (slot & mask) - 1;
      const char *entry = mosc_entry(m, position, kind);
      if (*(const uint32_t *)(const void *)entry == hash && kind->same(entry + kind->key_at, key)) return position;
    }
  }
}
// The value for a key, or null. Of a set, some address.
const void *mosc_map_get(const mos_map *m, const void *key, const mosc_map_kind *kind) {
  uint32_t i = m->count ? find(m, key, kind->hash(key), kind) : UINT32_MAX;
  return i == UINT32_MAX ? NULL : mosc_entry(m, i, kind) + kind->value_at;
}
// The place of the value for a key, to change. If `*found` is false, it is new, and the caller must fill it at once.
void *mosc_map_open(mos_map **slot, const void *key, bool *found, const mosc_map_kind *kind) {
  uint32_t hash = kind->hash(key), i = find(*slot, key, hash, kind);
  if ((*found = i != UINT32_MAX)) {
    if ((*slot)->owners != 1) *slot = mos_map_own(*slot, 0, &kind->entry);
    return mosc_entry(*slot, i, kind) + kind->value_at;
  }
  if ((*slot)->owners != 1 || (*slot)->used == (*slot)->room) *slot = mos_map_own(*slot, 1, &kind->entry);
  char *entry = (char *)mos_map_append(*slot, hash, kind->entry.size);
  if (kind->key->keep) kind->key->keep(key, 1);
  memcpy(entry, &hash, sizeof hash);
  memcpy(entry + kind->key_at, key, kind->key->size);
  return entry + kind->value_at;
}
// `m[key] = value`. The value is given, the key is lent.
mos_map *mosc_map_put(mos_map *given, const void *key, const void *value, const mosc_map_kind *kind) {
  bool found;
  char *place = (char *)mosc_map_open(&given, key, &found, kind);
  if (found && kind->value && kind->value->drop) kind->value->drop(place, 1);
  if (kind->value_size) memcpy(place, value, kind->value_size);
  return given;
}
// Takes an entry out and moves its value to `out`. False when there was none.
bool mosc_map_remove(mos_map **slot, const void *key, void *out, const mosc_map_kind *kind) {
  uint32_t i = find(*slot, key, kind->hash(key), kind);
  if (i == UINT32_MAX) return false;
  if ((*slot)->owners != 1) *slot = mos_map_own(*slot, 0, &kind->entry);
  char *entry = mosc_entry(*slot, i, kind);
  if (kind->key->drop) kind->key->drop(entry + kind->key_at, 1);
  if (kind->value_size) memcpy(out, entry + kind->value_at, kind->value_size);
  mos_map_cut(*slot, i, kind->entry.size);
  return true;
}
// The keys or the values as a list.
mos_list *mosc_map_list(const mos_map *m, bool values, const mosc_map_kind *kind) {
  const mos_type *type = values ? kind->value : kind->key;
  uint32_t at = values ? kind->value_at : kind->key_at;
  mos_list *out = mos_list_new(m->count, type->size);
  for (uint32_t i = 0; i < m->used; i++) {
    const char *entry = mosc_entry(m, i, kind);
    if (!*(const uint32_t *)(const void *)entry) continue;
    if (type->keep) type->keep(entry + at, 1);
    memcpy((char *)(out + 1) + (size_t)out->count++ * type->size, entry + at, type->size);
  }
  return out;
}
// `==`. `same` compares two values, and is null for sets.
bool mosc_map_eq(const mos_map *a, const mos_map *b, bool (*same)(const void *a, const void *b), const mosc_map_kind *kind) {
  if (a->count != b->count) return false;
  for (uint32_t i = 0; i < a->used; i++) {
    const char *entry = mosc_entry(a, i, kind);
    uint32_t hash = *(const uint32_t *)(const void *)entry;
    if (!hash) continue;
    uint32_t other = find(b, entry + kind->key_at, hash, kind);
    if (other == UINT32_MAX || (same && !same(entry + kind->value_at, mosc_entry(b, other, kind) + kind->value_at))) return false;
  }
  return true;
}
// `hash` is that of a value, and null for sets.
uint32_t mosc_map_hash(const mos_map *m, uint32_t (*hash)(const void *value), const mosc_map_kind *kind) {
  uint32_t sum = m->count;
  for (uint32_t i = 0; i < m->used; i++) {
    const char *entry = mosc_entry(m, i, kind);
    uint32_t own = *(const uint32_t *)(const void *)entry;
    if (own) sum += hash ? mos_hash_and(own, hash(entry + kind->value_at)) : mos_hash_u32(own);
  }
  return mos_hash_u32(sum);
}
