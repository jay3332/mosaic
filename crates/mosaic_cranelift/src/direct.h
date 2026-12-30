// What the files with functions for machine code share.
#ifndef MOSAIC_DIRECT_H
#define MOSAIC_DIRECT_H

#include "mosaic/map.h"

// Everything about one type of maps. A set has values without bytes.
typedef struct mosc_map_kind {
  mos_type entry;                                     // its functions skip gaps
  uint32_t key_at, value_at, value_size;              // where they are in an entry
  uint32_t (*hash)(const void *key);
  bool (*same)(const void *a, const void *b);         // two keys
  const mos_type *key, *value;
} mosc_map_kind;

// An entry starts with its hash, which is 0 in a gap.
MOS_INLINE char *mosc_entry(const mos_map *m, uint32_t i, const mosc_map_kind *kind) {
  return (char *)(uintptr_t)(m + 1) + (size_t)i * kind->entry.size;
}
mos_map *mosc_map_put(mos_map *given, const void *key, const void *value, const mosc_map_kind *kind);

void *mosc_box_new(int64_t size);

#endif
