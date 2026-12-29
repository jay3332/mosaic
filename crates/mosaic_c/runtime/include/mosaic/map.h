// Maps and sets that keep the order in which keys were added.
//
// A block holds the entries in order, and behind them, for more than 8 entries, a table of positions that is searched by hash. A removed
// entry stays as a gap with hash 0 until the block is rebuilt. Order never depends on hashes.
#ifndef MOSAIC_MAP_H
#define MOSAIC_MAP_H

#include "num.h"

typedef struct mos_map {
  uint32_t owners;
  uint32_t count; // entries, without gaps
  uint32_t used;  // entries, with gaps
  uint32_t room;  // entries that fit
  uint32_t mask;  // size of the table less one, or 0 without a table
  uint32_t unused;
} mos_map; // entries follow, each starting with its hash

extern const mos_map mos_no_entries;

// `type` is that of whole entries; its functions skip gaps.
mos_map *mos_map_new(uint32_t room, const mos_type *type);
void mos_map_free(mos_map *m, const mos_type *type);
mos_map *mos_map_own(mos_map *given, uint32_t more, const mos_type *type);
void *mos_map_append(mos_map *m, uint32_t hash, uint32_t entry_size); // an only owner with room; gives the new entry
void mos_map_cut(mos_map *m, uint32_t index, uint32_t entry_size);    // takes an entry out whose key and value were dropped or moved

MOS_INLINE uint32_t *mos_map_table(const mos_map *m, uint32_t entry_size) {
  return (uint32_t *)(void *)((char *)(m + 1) + (size_t)m->room * entry_size);
}

// The common part of maps and sets. SAME(a, b) compares pointers to keys. For keys with a `float` in them that isn't `==`, because NaN is the same key as
// NaN: MOS_F64_SAME, and for structs, lists and so on a function of their own that uses it.
#define MOS_TABLE(Name, K, SAME, Type) \
  MOS_INLINE Name Name##_keep(Name m) { \
    mos_keep(m); \
    return m; \
  } \
  MOS_INLINE void Name##_drop(Name m) { \
    if (mos_left(m)) mos_map_free((mos_map *)m, &Type); \
  } \
  MOS_INLINE void Name##_set(Name *slot, Name value) { \
    Name old = *slot; \
    *slot = value; \
    Name##_drop(old); \
  } \
  MOS_INLINE Name Name##_new(uint32_t room) { return (Name)mos_map_new(room, &Type); } \
  /* Position of the entry with this key, or UINT32_MAX. */ \
  MOS_LOCAL uint32_t Name##_find(Name m, const K *key, uint32_t hash) { \
    uint32_t mask = m->head.mask; \
    if (mask == 0) { \
      for (uint32_t i = 0; i < m->head.used; i++) \
        if (m->at[i].hash == hash && SAME(&m->at[i].key, key)) return i; \
      return UINT32_MAX; \
    } \
    /* A slot has the position plus one in the bits of the mask, and bits of the hash above. */ \
    const uint32_t *table = mos_map_table((mos_map *)m, sizeof m->at[0]); \
    for (uint32_t i = hash & mask;; i = (i + 1) & mask) { \
      uint32_t slot = table[i]; \
      if (slot == 0) return UINT32_MAX; \
      if (((slot ^ hash) & ~mask) == 0) { \
        uint32_t position = (slot & mask) - 1; \
        if (m->at[position].hash == hash && SAME(&m->at[position].key, key)) return position; \
      } \
    } \
  } \
  MOS_INLINE void Name##_own(Name *slot) { \
    if (MOS_UNLIKELY(!mos_is_only(*slot))) *slot = (Name)mos_map_own((mos_map *)*slot, 0, &Type); \
  }

// `Map<K, V>`. HASH takes a pointer to a key. KEEP and DROP take a pointer to a key or value; MOS_NOTHING does nothing.
#define MOS_MAP(Name, K, V, HASH, SAME, KEEP_K, DROP_K, KEEP_V, DROP_V) \
  typedef struct Name##_entry { \
    uint32_t hash; \
    K key; \
    V value; \
  } Name##_entry; \
  typedef struct Name##_data { \
    mos_map head; \
    Name##_entry at[]; \
  } *Name; \
  MOS_LOCAL void Name##_keep_entries(const void *entries, uint32_t count) { \
    for (const Name##_entry *e = (const Name##_entry *)entries, *end = e + count; e < end; e++) \
      if (e->hash) { KEEP_K(&e->key); KEEP_V(&e->value); } \
  } \
  MOS_LOCAL void Name##_drop_entries(void *entries, uint32_t count) { \
    for (Name##_entry *e = (Name##_entry *)entries, *end = e + count; e < end; e++) \
      if (e->hash) { DROP_K(&e->key); DROP_V(&e->value); } \
  } \
  static const mos_type Name##_type = {sizeof(Name##_entry), Name##_keep_entries, Name##_drop_entries}; \
  MOS_TABLE(Name, K, SAME, Name##_type) \
  /* The value for a key, to look at, or null. */ \
  MOS_INLINE const V *Name##_get(Name m, K key) { \
    uint32_t i = m->head.count ? Name##_find(m, &key, HASH(&key)) : UINT32_MAX; \
    return i == UINT32_MAX ? NULL : &m->at[i].value; \
  } \
  /* The place of the value for a key, to change. When `*found` is false it is new, and the caller must fill it at once. */ \
  MOS_LOCAL V *Name##_open(Name *slot, K key, bool *found) { \
    uint32_t hash = HASH(&key), i = Name##_find(*slot, &key, hash); \
    if ((*found = i != UINT32_MAX)) { \
      Name##_own(slot); \
      return &(*slot)->at[i].value; \
    } \
    if (!mos_is_only(*slot) || (*slot)->head.used == (*slot)->head.room) *slot = (Name)mos_map_own((mos_map *)*slot, 1, &Name##_type); \
    Name##_entry *e = (Name##_entry *)mos_map_append((mos_map *)*slot, hash, sizeof(Name##_entry)); \
    KEEP_K(&key); \
    e->hash = hash, e->key = key; \
    return &e->value; \
  } \
  /* `m[key] = value`. The key is borrowed and the value given. */ \
  MOS_INLINE void Name##_put(Name *slot, K key, V given) { \
    bool found; \
    V *value = Name##_open(slot, key, &found); \
    if (found) { \
      V old = *value; \
      *value = given; \
      DROP_V(&old); \
    } else { \
      *value = given; \
    } \
  } \
  /* Moves the value of an entry to `out`, and `left` into its place. False when there was none. */ \
  MOS_LOCAL bool Name##_take(Name *slot, K key, V *out, V left) { \
    uint32_t i = (*slot)->head.count ? Name##_find(*slot, &key, HASH(&key)) : UINT32_MAX; \
    if (i == UINT32_MAX) return false; \
    Name##_own(slot); \
    *out = (*slot)->at[i].value; \
    (*slot)->at[i].value = left; \
    return true; \
  } \
  /* Takes an entry out and moves its value to `out`. False when there was none. */ \
  MOS_LOCAL bool Name##_remove(Name *slot, K key, V *out) { \
    uint32_t i = Name##_find(*slot, &key, HASH(&key)); \
    if (i == UINT32_MAX) return false; \
    Name##_own(slot); \
    Name##_entry *e = &(*slot)->at[i]; \
    K old = e->key; \
    *out = e->value; \
    mos_map_cut((mos_map *)*slot, i, sizeof(Name##_entry)); \
    DROP_K(&old); \
    MOS_UNUSED(old); \
    return true; \
  }

// `Set<T>`
#define MOS_SET(Name, K, HASH, SAME, KEEP_K, DROP_K) \
  typedef struct Name##_entry { \
    uint32_t hash; \
    K key; \
  } Name##_entry; \
  typedef struct Name##_data { \
    mos_map head; \
    Name##_entry at[]; \
  } *Name; \
  MOS_LOCAL void Name##_keep_entries(const void *entries, uint32_t count) { \
    for (const Name##_entry *e = (const Name##_entry *)entries, *end = e + count; e < end; e++) \
      if (e->hash) { KEEP_K(&e->key); } \
  } \
  MOS_LOCAL void Name##_drop_entries(void *entries, uint32_t count) { \
    for (Name##_entry *e = (Name##_entry *)entries, *end = e + count; e < end; e++) \
      if (e->hash) { DROP_K(&e->key); } \
  } \
  static const mos_type Name##_type = {sizeof(Name##_entry), Name##_keep_entries, Name##_drop_entries}; \
  MOS_TABLE(Name, K, SAME, Name##_type) \
  MOS_INLINE bool Name##_contains(Name m, K key) { return m->head.count && Name##_find(m, &key, HASH(&key)) != UINT32_MAX; } \
  /* True when it was not there. The key is borrowed. */ \
  MOS_LOCAL bool Name##_insert(Name *slot, K key) { \
    uint32_t hash = HASH(&key); \
    if (Name##_find(*slot, &key, hash) != UINT32_MAX) return false; \
    if (!mos_is_only(*slot) || (*slot)->head.used == (*slot)->head.room) *slot = (Name)mos_map_own((mos_map *)*slot, 1, &Name##_type); \
    Name##_entry *e = (Name##_entry *)mos_map_append((mos_map *)*slot, hash, sizeof(Name##_entry)); \
    KEEP_K(&key); \
    e->hash = hash, e->key = key; \
    return true; \
  } \
  /* True when it was there. */ \
  MOS_LOCAL bool Name##_remove(Name *slot, K key) { \
    uint32_t i = Name##_find(*slot, &key, HASH(&key)); \
    if (i == UINT32_MAX) return false; \
    Name##_own(slot); \
    K old = (*slot)->at[i].key; \
    mos_map_cut((mos_map *)*slot, i, sizeof(Name##_entry)); \
    DROP_K(&old); \
    MOS_UNUSED(old); \
    return true; \
  }

// `for (k, v) in m`: `MOS_ENTRIES(Name, e, m) { … e->key, e->value … }`
#define MOS_ENTRIES(Name, e, m) \
  for (const Name##_entry *e = (m)->at, *e##_end = e + (m)->head.used; e < e##_end; e++) \
    if (e->hash)

// `keys` and `values` (and `to_list` of a set), as a list type of theirs. FIELD is `key` or `value`.
#define MOS_MAP_LIST(Name, List, function, FIELD, KEEP) \
  MOS_LOCAL List Name##_##function(Name m) { \
    List out = List##_new(m->head.count); \
    MOS_ENTRIES(Name, e, m) { \
      KEEP(&e->FIELD); \
      out->at[out->head.count++] = e->FIELD; \
    } \
    return out; \
  }

// `==` compares keys and values without looking at the order. When there is a `float` in the values it is MOS_MAP_EQ_FLOAT, because a map with NaN isn't
// equal to itself. MOS_MAP_COMPARE gives it another name, for maps that are keys or parts of keys.
#define MOS_MAP_EQ(Name, SAME_V) MOS_MAP_COMPARE(Name##_eq, Name, SAME_V)
#define MOS_MAP_EQ_FLOAT(Name, SAME_V) MOS_MAP_COMPARE_WITH(Name##_eq, Name, SAME_V, false)
#define MOS_MAP_COMPARE(function, Name, SAME_V) MOS_MAP_COMPARE_WITH(function, Name, SAME_V, a == b)
#define MOS_MAP_COMPARE_WITH(function, Name, SAME_V, KNOWN) \
  MOS_LOCAL bool function(Name a, Name b) { \
    if (KNOWN) return true; \
    if (a->head.count != b->head.count) return false; \
    MOS_ENTRIES(Name, e, a) { \
      uint32_t i = Name##_find(b, &e->key, e->hash); \
      if (i == UINT32_MAX || !SAME_V(&e->value, &b->at[i].value)) return false; \
    } \
    return true; \
  }
#define MOS_SET_EQ(Name) \
  MOS_LOCAL bool Name##_eq(Name a, Name b) { \
    if (a == b) return true; \
    if (a->head.count != b->head.count) return false; \
    MOS_ENTRIES(Name, e, a) if (Name##_find(b, &e->key, e->hash) == UINT32_MAX) return false; \
    return true; \
  }

// Equal maps have the same hash, whatever their order. The hashes of keys are there already.
#define MOS_MAP_HASH(Name, HASH_V) \
  MOS_LOCAL uint32_t Name##_hash(Name m) { \
    uint32_t sum = m->head.count; \
    MOS_ENTRIES(Name, e, m) sum += mos_hash_and(e->hash, HASH_V(&e->value)); \
    return mos_hash_u32(sum); \
  }
#define MOS_SET_HASH(Name) \
  MOS_LOCAL uint32_t Name##_hash(Name m) { \
    uint32_t sum = m->head.count; \
    MOS_ENTRIES(Name, e, m) sum += mos_hash_u32(e->hash); \
    return mos_hash_u32(sum); \
  }

// Whether a cell has the same value as before: also in the same order. SAME_K and SAME_V are such comparisons.
#define MOS_MAP_SAME(Name, SAME_K, SAME_V) MOS_MAP_SAME_WITH(Name##_same, Name, SAME_K, SAME_V, a == b)
#define MOS_MAP_SAME_WITH(function, Name, SAME_K, SAME_V, KNOWN) \
  MOS_LOCAL bool function(Name a, Name b) { \
    if (KNOWN) return true; \
    if (a->head.count != b->head.count) return false; \
    const Name##_entry *y = b->at; \
    MOS_ENTRIES(Name, x, a) { \
      while (!y->hash) y++; \
      if (x->hash != y->hash || !SAME_K(&x->key, &y->key) || !SAME_V(&x->value, &y->value)) return false; \
      y++; \
    } \
    return true; \
  }
#define MOS_SET_SAME(Name, SAME_K) \
  MOS_LOCAL bool Name##_same(Name a, Name b) { \
    if (a == b) return true; \
    if (a->head.count != b->head.count) return false; \
    const Name##_entry *y = b->at; \
    MOS_ENTRIES(Name, x, a) { \
      while (!y->hash) y++; \
      if (x->hash != y->hash || !SAME_K(&x->key, &y->key)) return false; \
      y++; \
    } \
    return true; \
  }

// For the parameters above.
#define MOS_NOTHING(p) ((void)(p))
#define MOS_SAME(a, b) (*(a) == *(b))
#define MOS_NEVER_SAME(a, b) ((void)(a), (void)(b), false) // functions, as cells are compared
#define MOS_ALWAYS_SAME(a, b) ((void)(a), (void)(b), true) // the same, as an `async computed` compares what it depends on
#define MOS_HASH_INT(p) mos_hash_u64((uint64_t)*(p))
#define MOS_F64_SAME(a, b) mos_same_key_f64(*(a), *(b))
#define MOS_SAME_F64(a, b) mos_same_f64(*(a), *(b)) // for MOS_MAP_SAME
#define MOS_F64_HASH(p) mos_hash_f64(*(p))
#define MOS_KEEP(p) mos_keep(*(p))
#define MOS_KEEP_SOME(p) mos_keep_some(*(p)) // of `T?` that is a pointer
#define MOS_STR_SAME(a, b) mos_str_eq(*(a), *(b))
#define MOS_STR_HASH(p) mos_str_hash(*(p))
#define MOS_STR_DROP(p) mos_str_drop(*(p))

#endif
