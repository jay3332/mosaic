// Lists of views: `for`, also one in a Column with `lazy`.
#include "mosaic/inst.h"

// Lists of views ------------------------------------------------------------------------------------------------------

mos_node mos_each_at(const mos_each *each, uint32_t index) {
  uint32_t i = index;
  if (each->is_part)
    for (i = 0; i < each->count && (!each->items[i] || each->items[i]->index < index);) i++;
  for (; i < each->count; i++) {
    mos_node n = mos_node_first(each->items[i]);
    if (n) return n;
  }
  return 0;
}

void mos_each_nodes(const mos_each *each, void (*visit)(mos_node)) {
  for (uint32_t i = 0; i < each->count; i++) mos_frame_nodes(each->items[i], visit);
}

void mos_each_leave(const mos_each *each) {
  for (uint32_t i = 0; i < each->count; i++) mos_frame_leave(each->items[i]);
}

void mos_each_remove(mos_each *each, bool nodes) {
  for (uint32_t i = each->count; i-- > 0;) mos_frame_remove(each->items[i], nodes);
  if (each->items) mos_free(each->items, each->room * sizeof *each->items);
  *each = (mos_each){NULL, 0, 0, false, false};
}

static mos_node move_before;
static void move_node(mos_node n) { mos_node_move(n, move_before); }

static void move_item(mos_frame *f, mos_node before) {
  move_before = before;
  mos_frame_nodes(f, move_node);
}

// Marks the items that can stay where they are: a longest rising run of old positions. The others move.
static void mark_staying(const uint32_t *source, uint32_t n, bool *stays) {
  uint32_t *last = mos_alloc(n * 2 * sizeof *last), *before = last + n, length = 0; // item that ends the best run of each length
  uint32_t top = 0, end = UINT32_MAX;                                                // where the longest run ends, and its item
  for (uint32_t i = 0; i < n; i++) {
    uint32_t old = source[i];
    if (old == UINT32_MAX) continue;
    if (length == 0 || top < old) { // usual: nothing moved
      before[i] = end, last[length++] = i;
      top = old, end = i;
      continue;
    }
    uint32_t low = 0, high = length - 1;
    while (low < high) {
      uint32_t middle = (low + high) / 2;
      if (source[last[middle]] < old) low = middle + 1;
      else high = middle;
    }
    before[i] = low ? last[low - 1] : UINT32_MAX;
    last[low] = i;
    if (low == length - 1) top = old, end = i;
  }
  for (uint32_t i = end; i != UINT32_MAX; i = before[i]) stays[i] = true;
  mos_free(last, n * 2 * sizeof *last);
}

// Finds the old item for each new one from `start` up to `end`. When it is known that no key is there twice in the old items, most are found without a
// table: at the place after the last one that was found, or at the same place as before. Gives false when a key is there twice, and the items that were
// skipped at both ends, or found without the table, might not be the right ones.
typedef struct {
  const mos_each_kind *kind;
  void *cx;
  mos_frame **old;
  uint32_t old_count, start, end, old_start, old_end;
  uint32_t *source, *hashes; // hashes only of those that weren't found without the table
  bool *taken, *repeated, once;
} matching;

// The last step for a few that weren't found: looks through all old items once.
enum { FEW = 4 };
static bool match_few(const matching *m, uint32_t left) {
  uint32_t which[FEW], hashes[FEW];
  if (left == 0) return true;
  for (uint32_t i = 0, k = 0; k < left; i++)
    if (m->source[i] == UINT32_MAX) which[k] = i, hashes[k++] = m->hashes[i] = m->kind->hash(m->cx, m->start + i);
  for (uint32_t j = 0; j < m->old_count; j++) {
    uint32_t hash = m->old[j]->hash;
    for (uint32_t k = 0; k < left; k++) {
      if (MOS_LIKELY(hashes[k] != hash) || !m->kind->same(m->cx, m->start + which[k], m->old[j])) continue;
      if (m->taken[j] || j < m->old_start || j >= m->old_end) return false;
      m->source[which[k]] = j, m->taken[j] = true;
    }
  }
  for (uint32_t k = 1; k < left; k++)
    for (uint32_t l = 0; l < k; l++)
      if (hashes[k] == hashes[l] && m->source[which[k]] == UINT32_MAX) *m->repeated = true;
  return true;
}

static bool match_keys(const matching *m) {
  uint32_t many = m->end - m->start, left = many;
  bool right = true;
  if (m->once) {
    bool (*same)(void *, uint32_t, mos_frame *) = m->kind->same, *taken = m->taken;
    uint32_t *source = m->source, next = m->old_start, old_end = m->old_end;
    void *cx = m->cx;
    left = 0;
    for (uint32_t i = 0; i < many; i++) {
      uint32_t index = m->start + i, j = next, there = m->old_start + i;
      bool found = j < old_end && !taken[j] && same(cx, index, m->old[j]);
      if (!found && j != there) j = there, found = j < old_end && !taken[j] && same(cx, index, m->old[j]);
      if (found) source[i] = j, taken[j] = true, next = j + 1;
      else source[i] = UINT32_MAX, left++;
    }
    if (left <= FEW) return match_few(m, left);
  }
  uint32_t count = m->old_count + left, mask = 15;
  while (mask < count + count / 2) mask = mask * 2 + 1;
  size_t size = ((size_t)mask + 1) * sizeof(uint32_t);
  uint32_t *table = memset(mos_alloc(size), 0, size);
  // Equal keys are found in the order of the list, because each search goes the same way.
  for (uint32_t j = 0; j < m->old_count; j++) {
    uint32_t at = m->old[j]->hash & mask;
    while (table[at]) at = (at + 1) & mask;
    table[at] = j + 1;
  }
  for (uint32_t i = 0; i < many && right; i++) {
    if (m->once && m->source[i] != UINT32_MAX) continue;
    uint32_t index = m->start + i, hash = m->kind->hash(m->cx, index), at = hash & mask, found = UINT32_MAX;
    m->hashes[i] = hash;
    for (; table[at]; at = (at + 1) & mask) {
      uint32_t j = table[at] - 1;
      if (j >= m->old_count) { // a new item without an old one
        if (m->hashes[j - m->old_count] == hash) *m->repeated = true;
        continue;
      }
      if (m->old[j]->hash != hash || !m->kind->same(m->cx, index, m->old[j])) continue;
      if (m->taken[j] || j < m->old_start || j >= m->old_end) {
        *m->repeated = true;
        if (m->once) right = false;
        continue;
      }
      found = j;
      break;
    }
    m->source[i] = found;
    if (found != UINT32_MAX) m->taken[found] = true;
    else table[at] = m->old_count + i + 1;
  }
  mos_free(table, size);
  return right;
}

static void make_room(mos_each *each, uint32_t count) {
  if (count <= each->room) return;
  uint32_t room = each->room + each->room / 2;
  if (room < count) room = count;
  size_t size = room * sizeof *each->items;
  each->items = each->items ? mos_realloc(each->items, each->room * sizeof *each->items, size) : mos_alloc(size);
  each->room = room;
}

static void set_item(const mos_each *each, const mos_each_kind *kind, void *cx, uint32_t i, mos_frame *up, uint32_t pos) {
  mos_walk_item(up, pos, i);
  kind->set(cx, i, each->items[i]);
}

static void update_each(mos_each *each, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos) {
  uint32_t old_count = each->count, least = old_count < count ? old_count : count, start = 0, same_end = 0;
  if (!kind->hash) start = least;
  while (start < least && kind->same(cx, start, each->items[start])) start++;
  if (!each->repeated)
    while (same_end < least - start && kind->same(cx, count - 1 - same_end, each->items[old_count - 1 - same_end])) same_end++;
  uint32_t end = count - same_end, old_end = old_count - same_end;

  if (start == end) {
    // Nothing is new: only takes some away.
    if (start < old_end) {
      for (uint32_t j = start; j < old_end; j++) mos_frame_leave(each->items[j]);
      for (uint32_t j = old_end; j-- > start;) mos_frame_remove(each->items[j], true);
      memmove(each->items + start, each->items + old_end, same_end * sizeof *each->items);
      each->count = count;
      for (uint32_t i = start; i < count; i++) each->items[i]->index = i;
      if (count == 0) {
        mos_free(each->items, each->room * sizeof *each->items);
        each->items = NULL, each->room = 0;
      } else if (count < each->room / 4 && each->room > 16) {
        each->items = mos_realloc(each->items, each->room * sizeof *each->items, count * 2 * sizeof *each->items);
        each->room = count * 2;
      }
    }
    for (uint32_t i = 0; i < count; i++) set_item(each, kind, cx, i, up, pos);
    return;
  }

  if (old_count == 0 || (!kind->hash && start == old_count)) {
    // Only adds at the end.
    make_room(each, count);
    memset(each->items + start, 0, (count - start) * sizeof *each->items);
    each->count = count;
    mos_node before = mos_node_after(up, pos);
    for (uint32_t i = start; i < count; i++) {
      mos_frame *f = kind->make(cx, i, before);
      f->index = i;
      if (kind->hash) f->hash = kind->hash(cx, i);
      each->items[i] = f;
    }
    for (uint32_t i = 0; i < start; i++) set_item(each, kind, cx, i, up, pos);
    each->repeated = kind->hash != NULL; // nobody has looked
    return;
  }

  // A key can be there twice when that isn't known, which is looked for here, because then other items belong together.
  if (each->repeated) start = 0, end = count, old_end = old_count;
  bool repeated = false;
  mos_frame **old = each->items;
  size_t taken_size = old_count;
  bool *taken = memset(mos_alloc(taken_size), 0, taken_size);
  uint32_t middle = end - start, *source = mos_alloc(middle * 2 * sizeof *source);
  matching m = {kind, cx, old, old_count, start, end, start, old_end, source, source + middle, taken, &repeated, !each->repeated};
  if (!match_keys(&m)) {
    mos_free(source, middle * 2 * sizeof *source);
    start = 0, end = count, old_end = old_count, middle = count, same_end = 0;
    source = mos_alloc(middle * 2 * sizeof *source);
    memset(taken, 0, taken_size);
    m = (matching){kind, cx, old, old_count, 0, count, 0, old_count, source, source + middle, taken, &repeated, false};
    match_keys(&m);
  }

  for (uint32_t j = start; j < old_end; j++)
    if (!taken[j]) mos_frame_leave(old[j]);
  for (uint32_t j = old_end; j-- > start;)
    if (!taken[j]) mos_frame_remove(old[j], true), old[j] = NULL;
  mos_free(taken, taken_size);

  bool *stays = memset(mos_alloc(middle), 0, middle);
  mark_staying(source, middle, stays);
  // Items that aren't in their place yet are missing from the list, so that looking for the next node skips them.
  uint32_t old_room = each->room;
  *each = (mos_each){NULL, 0, 0, false, repeated};
  make_room(each, count);
  memset(each->items, 0, count * sizeof *each->items);
  each->count = count;
  for (uint32_t i = 0; i < start; i++) each->items[i] = old[i];
  for (uint32_t i = 0; i < middle; i++)
    if (stays[i]) (each->items[start + i] = old[source[i]])->index = start + i;
  for (uint32_t i = 0; i < same_end; i++) (each->items[end + i] = old[old_end + i])->index = end + i;

  for (uint32_t i = 0; i < middle;) {
    if (stays[i]) {
      i++;
      continue;
    }
    // Several in a row go before the same node.
    uint32_t stop = i + 1;
    while (stop < middle && !stays[stop]) stop++;
    mos_node before = mos_each_at(each, start + stop);
    if (!before) before = mos_node_after(up, pos);
    for (; i < stop; i++) {
      mos_frame *f;
      if (source[i] == UINT32_MAX) {
        f = kind->make(cx, start + i, before);
        f->hash = m.hashes[i];
      } else {
        f = old[source[i]];
        move_item(f, before);
      }
      f->index = start + i;
      each->items[start + i] = f;
    }
  }
  for (uint32_t i = 0; i < count; i++)
    if (i < start || i >= end || source[i - start] != UINT32_MAX) set_item(each, kind, cx, i, up, pos);
  mos_free(stays, middle);
  mos_free(source, middle * 2 * sizeof *source);
  mos_free(old, old_room * sizeof *old);
}

#if defined(MOS_DEVELOP)
static void say_repeated(mos_at at) {
  mos_warned("view.duplicate_key", "two items of a `for` have the same key", at ? mos_program->files[at >> 20] : NULL, at & 0xFFFFF);
}
static void find_repeated(const mos_each *each, const mos_each_kind *kind, void *cx) {
  uint32_t mask = 15;
  while (mask < each->count * 2) mask = mask * 2 + 1;
  size_t size = ((size_t)mask + 1) * sizeof(uint32_t);
  uint32_t *table = memset(mos_alloc(size), 0, size);
  for (uint32_t i = 0; i < each->count; i++) {
    uint32_t hash = each->items[i]->hash, at = hash & mask;
    for (; table[at]; at = (at + 1) & mask) {
      mos_frame *other = each->items[table[at] - 1];
      if (other->hash != hash || !kind->same(cx, each->items[i]->index, other)) continue;
      say_repeated(kind->at);
      mos_free(table, size);
      return;
    }
    table[at] = i + 1;
  }
  mos_free(table, size);
}
#endif

void mos_each_update(mos_each *each, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos) {
  update_each(each, kind, cx, count, up, pos);
#if defined(MOS_DEVELOP)
  if (kind->hash) find_repeated(each, kind, cx);
#endif
}

void mos_each_changed(mos_each *each, uint32_t dirty, mos_frame *up, uint32_t pos) {
  for (uint32_t i = 0; i < each->count; i++) {
    mos_walk_item(up, pos, each->items[i]->index);
    each->items[i]->dirty |= dirty;
    mos_frame_update(each->items[i]);
  }
}

// Lazy containers -----------------------------------------------------------------------------------------------------
//
// The items that exist are in `each`, in order, and know by their `index` which ones they are.

// Another array for the items, without any in it.
static void other_items(mos_each *each, uint32_t count) {
  if (each->items) mos_free(each->items, each->room * sizeof *each->items);
  *each = (mos_each){NULL, 0, 0, true, false};
  if (!count) return;
  make_room(each, count);
  memset(each->items, 0, count * sizeof *each->items);
  each->count = count;
}

void mos_lazy_ask(mos_lazy *lazy, const mos_each_kind *kind, void *cx, const mos_range *ranges, uint32_t range_count, mos_frame *up, uint32_t pos) {
  mos_each *each = &lazy->each;
  uint32_t many = 0, old_count = each->count, left = 0, end = lazy->count;
  for (uint32_t r = 0; r < range_count; r++)
    for (uint32_t i = ranges[r].from; i < ranges[r].to && i < end; i++) many++;
  for (uint32_t i = old_count, r = range_count; i-- > 0;) {
    uint32_t place = each->items[i]->index;
    while (r && ranges[r - 1].from > place) r--;
    if (r && place < ranges[r - 1].to) left++;
    else mos_frame_remove(each->items[i], true), each->items[i] = NULL;
  }
  if (left == many && left == old_count) return;

  size_t size = old_count * sizeof *each->items;
  mos_frame **old = size ? memcpy(mos_alloc(size), each->items, size) : NULL;
  other_items(each, many);
  uint32_t at = 0, next = 0;
  for (uint32_t r = 0; r < range_count; r++)
    for (uint32_t i = ranges[r].from; i < ranges[r].to && i < end; i++, at++) {
      while (next < old_count && !old[next]) next++;
      if (next < old_count && old[next]->index == i) each->items[at] = old[next++];
    }
  if (old) mos_free(old, size);

  at = 0;
  mos_node before = 0;
  bool is_known = false; // `before` is right for this one too
  for (uint32_t r = 0; r < range_count; r++)
    for (uint32_t i = ranges[r].from; i < ranges[r].to && i < end; i++, at++) {
      if (each->items[at]) {
        is_known = false;
        continue;
      }
      if (!is_known) {
        before = mos_each_at(each, i);
        if (!before) before = mos_node_after(up, pos);
        is_known = true;
      }
      mos_frame *f = kind->make(cx, i, before);
      f->index = i;
      if (kind->hash) f->hash = kind->hash(cx, i);
      each->items[at] = f;
    }
#if defined(MOS_DEVELOP)
  if (kind->hash) find_repeated(each, kind, cx);
#endif
}

// Where the items that exist are in the new list, from `from` up to `to`: UINT32_MAX for those that aren't there.
static void find_places(const mos_each *each, const mos_each_kind *kind, void *cx, const uint32_t *hashes, uint32_t from, uint32_t to, uint32_t *places) {
  uint32_t mask = 15, left = 0;
  while (mask < each->count * 2) mask = mask * 2 + 1;
  size_t size = ((size_t)mask + 1) * sizeof(uint32_t);
  uint32_t *table = memset(mos_alloc(size), 0, size);
  for (uint32_t j = 0; j < each->count; j++) {
    if (places[j] != UINT32_MAX) continue;
    uint32_t at = each->items[j]->hash & mask;
    while (table[at]) at = (at + 1) & mask;
    table[at] = j + 1, left++;
  }
  for (uint32_t i = from; i < to && left; i++)
    for (uint32_t at = hashes[i] & mask; table[at]; at = (at + 1) & mask) {
      uint32_t j = table[at] - 1;
      if (places[j] != UINT32_MAX || each->items[j]->hash != hashes[i] || !kind->same(cx, i, each->items[j])) continue;
      places[j] = i, left--;
      break;
    }
  mos_free(table, size);
}

// Tells the library what was put in or taken out in one place, so that it keeps its picture of the rest, and finds out where the items are now.
static void follow_keys(mos_lazy *lazy, const mos_each_kind *kind, void *cx, uint32_t count, mos_node node, uint32_t *places) {
  uint32_t *hashes = count ? mos_alloc(count * sizeof *hashes) : NULL, *old = lazy->hashes;
  uint32_t old_count = lazy->count, least = old_count < count ? old_count : count, start = 0, end = 0;
  // Hashes are enough for that.
  for (uint32_t i = 0; i < count; i++) hashes[i] = kind->hash(cx, i);
  while (start < least && old[start] == hashes[start]) start++;
  while (end < least - start && old[old_count - 1 - end] == hashes[count - 1 - end]) end++;
  if (old) mos_free(old, old_count * sizeof *old);
  lazy->hashes = hashes;
  uint32_t taken = old_count - start - end, put = count - start - end;
  if (taken || put) mos_node_splice(node, start, taken, put);

  const mos_each *each = &lazy->each;
  bool others = false, right = true;
  for (uint32_t j = 0; j < each->count && right; j++) {
    uint32_t place = each->items[j]->index;
    places[j] = place < start ? place : place >= old_count - end ? place - old_count + count : UINT32_MAX;
    others |= places[j] == UINT32_MAX;
    right = places[j] == UINT32_MAX || kind->same(cx, places[j], each->items[j]);
  }
  if (!right) memset(places, 0xFF, each->count * sizeof *places); // different keys with the same hash
  if (!right) find_places(each, kind, cx, hashes, 0, count, places);
  else if (others) find_places(each, kind, cx, hashes, start, count - end, places);
}

void mos_lazy_update(mos_lazy *lazy, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos, mos_node node) {
  mos_each *each = &lazy->each;
  each->is_part = true;
  uint32_t many = each->count, stay = 0, old_count = lazy->count;
  size_t size = many * 3 * sizeof(uint32_t);
  uint32_t *places = size ? mos_alloc(size) : NULL;
  if (kind->hash) {
    follow_keys(lazy, kind, cx, count, node, places);
  } else {
    // Without keys the items that exist are known by their numbers.
    uint32_t least = old_count < count ? old_count : count;
    if (count != old_count) mos_node_splice(node, least, old_count - least, count - least);
    for (uint32_t j = 0; j < many; j++) places[j] = each->items[j]->index < count ? each->items[j]->index : UINT32_MAX;
  }
  lazy->count = count;
  if (!many) return;
  uint32_t *order = places + many, *numbers = order + many;

  for (uint32_t j = 0; j < many; j++)
    if (places[j] == UINT32_MAX) mos_frame_leave(each->items[j]);
  for (uint32_t j = many; j-- > 0;)
    if (places[j] == UINT32_MAX) mos_frame_remove(each->items[j], true), each->items[j] = NULL;
  bool is_ordered = true;
  for (uint32_t j = 0; j < many; j++) {
    if (places[j] == UINT32_MAX) continue;
    uint32_t i = stay++;
    for (; i > 0 && places[order[i - 1]] > places[j]; i--) order[i] = order[i - 1], is_ordered = false;
    order[i] = j;
  }
  for (uint32_t i = 0; i < stay; i++) numbers[i] = places[order[i]];

  size_t items_size = many * sizeof *each->items;
  mos_frame **old = memcpy(mos_alloc(items_size), each->items, items_size);
  other_items(each, stay);
  bool *stays = stay ? memset(mos_alloc(stay), is_ordered, stay) : NULL;
  if (!is_ordered) mark_staying(order, stay, stays);
  for (uint32_t i = 0; i < stay; i++)
    if (stays[i]) (each->items[i] = old[order[i]])->index = numbers[i];
  for (uint32_t i = stay; !is_ordered && i-- > 0;) {
    if (stays[i]) continue;
    mos_frame *f = old[order[i]];
    mos_node before = mos_each_at(each, numbers[i]);
    move_item(f, before ? before : mos_node_after(up, pos));
    f->index = numbers[i], each->items[i] = f;
  }
  for (uint32_t i = 0; i < stay; i++) {
    mos_walk_item(up, pos, numbers[i]);
    kind->set(cx, numbers[i], each->items[i]);
  }
  mos_node_exist(node, numbers, stay); // one that has the focus is found by its number, and may have another place now
  if (stays) mos_free(stays, stay);
  mos_free(old, items_size);
  mos_free(places, size);
}

void mos_lazy_remove(mos_lazy *lazy, bool nodes) {
  mos_each_remove(&lazy->each, nodes);
  if (lazy->hashes) mos_free(lazy->hashes, lazy->count * sizeof *lazy->hashes);
  lazy->hashes = NULL, lazy->count = 0;
}
