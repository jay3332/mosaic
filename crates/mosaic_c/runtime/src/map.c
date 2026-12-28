// The parts of maps and sets that are the same for every kind of entry.
#include "mosaic/map.h"

_Alignas(double) const mos_map mos_no_entries = {MOS_STATIC, 0, 0, 0, 0, 0};

enum { SMALL = 8 }; // entries that are searched one after the other

static size_t block_size(uint32_t room, uint32_t mask, uint32_t entry_size) {
  return sizeof(mos_map) + (size_t)room * entry_size + (mask ? ((size_t)mask + 1) * 4 : 0);
}

static char *entry_at(const mos_map *m, uint32_t index, uint32_t entry_size) {
  return (char *)(uintptr_t)(m + 1) + (size_t)index * entry_size;
}

static uint32_t hash_at(const mos_map *m, uint32_t index, uint32_t entry_size) {
  return *(const uint32_t *)(const void *)entry_at(m, index, entry_size);
}

static mos_map *with_room(uint32_t room, const mos_type *type) {
  uint32_t mask = 0;
  if (room <= SMALL) {
    room = room <= SMALL / 2 ? SMALL / 2 : SMALL;
  } else {
    uint32_t slots = 32;
    while (slots / 4 * 3 < room) {
      if (slots >= UINT32_C(1) << 30) mos_stop_memory(); // positions need the bits of a hash
      slots *= 2;
    }
    room = slots / 4 * 3, mask = slots - 1;
  }
  if (room > (SIZE_MAX / 4 - sizeof(mos_map)) / (type->size + 8)) mos_stop_memory();
  mos_map *m = mos_alloc(block_size(room, mask, type->size));
  *m = (mos_map){1, 0, 0, room, mask, 0};
  if (mask) memset(mos_map_table(m, type->size), 0, ((size_t)mask + 1) * 4);
  return m;
}

mos_map *mos_map_new(uint32_t room, const mos_type *type) {
  return room ? with_room(room, type) : (mos_map *)(uintptr_t)&mos_no_entries;
}

static void free_entries(void *block, const void *how) {
  mos_map *m = block;
  const mos_type *type = how;
  type->drop(entry_at(m, 0, type->size), m->used);
  mos_free(m, block_size(m->room, m->mask, type->size));
}

void mos_map_free(mos_map *m, const mos_type *type) { mos_free_deep(m, type, free_entries); }

static void note_position(mos_map *m, uint32_t position, uint32_t hash, uint32_t entry_size) {
  uint32_t *table = mos_map_table(m, entry_size), mask = m->mask, i = hash & mask;
  while (table[i]) i = (i + 1) & mask;
  table[i] = (hash & ~mask) | (position + 1);
}

mos_map *mos_map_own(mos_map *m, uint32_t more, const mos_type *type) {
  uint32_t size = type->size;
  bool only = mos_is_only(m);
  if (only && m->used + more <= m->room) return m;
  if (m->count + more == 0) return m;
  uint32_t room = m->room;
  // Twice as large, unless much of it is gaps.
  if (more && m->count + more > room - room / 4) room = m->room * 2;
  if (room < m->count + more) room = m->count + more;
  mos_map *copy = with_room(room, type);
  char *to = entry_at(copy, 0, size);
  if (m->count == m->used || !more) { // without `more` every entry keeps its position
    memcpy(to, entry_at(m, 0, size), (size_t)m->used * size);
    copy->used = m->used;
  } else {
    for (uint32_t i = 0; i < m->used; i++) {
      if (!hash_at(m, i, size)) continue;
      memcpy(to, entry_at(m, i, size), size);
      to += size;
      copy->used++;
    }
  }
  copy->count = m->count;
  if (copy->mask)
    for (uint32_t i = 0; i < copy->used; i++)
      if (hash_at(copy, i, size)) note_position(copy, i, hash_at(copy, i, size), size);
  if (only) {
    mos_free(m, block_size(m->room, m->mask, size));
  } else {
    type->keep(entry_at(copy, 0, size), copy->used);
    mos_others_have(m, type, mos_map_free);
  }
  return copy;
}

void *mos_map_append(mos_map *m, uint32_t hash, uint32_t entry_size) {
  uint32_t position = m->used++;
  m->count++;
  if (m->mask) note_position(m, position, hash, entry_size);
  return entry_at(m, position, entry_size);
}

void mos_map_cut(mos_map *m, uint32_t index, uint32_t entry_size) {
  if (m->mask) {
    uint32_t *table = mos_map_table(m, entry_size), mask = m->mask, i = hash_at(m, index, entry_size) & mask;
    while ((table[i] & mask) != index + 1) i = (i + 1) & mask;
    // Moves later slots back so that no search stops too early.
    for (uint32_t j = i;;) {
      j = (j + 1) & mask;
      uint32_t slot = table[j];
      if (slot == 0) break;
      uint32_t home = hash_at(m, (slot & mask) - 1, entry_size) & mask;
      if (((j - home) & mask) >= ((j - i) & mask)) table[i] = slot, i = j;
    }
    table[i] = 0;
  }
  *(uint32_t *)(void *)entry_at(m, index, entry_size) = 0;
  m->count--;
  while (m->used && !hash_at(m, m->used - 1, entry_size)) m->used--;
}
