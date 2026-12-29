// The parts of lists that are the same for every kind of item.
#include "mosaic/list.h"

// Aligned as a block is, because it stands for lists of every type, also those with a `double`.
_Alignas(double) const mos_list mos_no_items = {MOS_STATIC, 0, 0, 0};

static mos_list *no_items(void) { return (mos_list *)(uintptr_t)&mos_no_items; }

static size_t block_size(uint32_t room, uint32_t item_size) { return sizeof(mos_list) + (size_t)room * item_size; }

static char *items_of(const mos_list *xs) { return (char *)(uintptr_t)(xs + 1); }

static MOS_NORETURN MOS_COLD void too_long(void) { mos_stop_text("list.too_long", "a list has too many items", 0); }
static void check_room(uint32_t room, uint32_t item_size) {
  if (MOS_UNLIKELY(room > INT32_MAX)) too_long();
  if (MOS_UNLIKELY(room > (SIZE_MAX / 2 - sizeof(mos_list)) / item_size)) mos_stop_memory();
}

mos_list *mos_list_new(uint32_t room, uint32_t item_size) {
  if (room == 0) return no_items();
  check_room(room, item_size);
  mos_list *xs = mos_alloc(block_size(room, item_size));
  xs->owners = 1, xs->count = 0, xs->room = room, xs->unused = 0;
  return xs;
}

static void free_items(void *block, const void *how) {
  mos_list *xs = block;
  const mos_type *type = how;
  type->drop(items_of(xs), xs->count);
  mos_free(xs, block_size(xs->room, type->size));
}

void mos_list_free(mos_list *xs, const mos_type *type) {
  if (type->drop) mos_free_deep(xs, type, free_items);
  else mos_free(xs, block_size(xs->room, type->size));
}

// Room for `count` items and some to spare: half as much again, and at least 4 items or 48 bytes.
static uint32_t roomy(uint32_t room, uint32_t count, uint32_t item_size) {
  uint32_t more = room + room / 2, least = item_size < 12 ? 48 / item_size : 4;
  if (more < least) more = least;
  return more < count ? count : more > INT32_MAX ? INT32_MAX : more;
}

mos_list *mos_list_own(mos_list *xs, uint32_t more, const mos_type *type) {
  uint32_t count = xs->count + more;
  if (MOS_UNLIKELY(count > INT32_MAX)) too_long();
  if (mos_is_only(xs)) {
    if (count <= xs->room) return xs;
    uint32_t room = roomy(xs->room, count, type->size);
    check_room(room, type->size);
    xs = mos_realloc(xs, block_size(xs->room, type->size), block_size(room, type->size));
    xs->room = room;
    return xs;
  }
  mos_list *copy = mos_list_new(more ? roomy(xs->count, count, type->size) : count, type->size);
  if (copy->room == 0) return xs; // nothing to own: the empty list
  copy->count = xs->count;
  memcpy(items_of(copy), items_of(xs), (size_t)xs->count * type->size);
  if (type->keep) type->keep(items_of(xs), xs->count);
  mos_others_have(xs, type, mos_list_free);
  return copy;
}

static void leave(mos_list *xs, const mos_type *type) {
  if (mos_left(xs)) mos_list_free(xs, type);
}

mos_list *mos_list_sort(mos_list *given, const mos_type *type, mos_sort_level *level, const void *cx) {
  uint32_t n = given->count;
  if (n < 2) return given;
  given = mos_list_own(given, 0, type);
  size_t size = (size_t)n * type->size;
  void *spare = mos_alloc(size), *from = items_of(given), *to = spare;
  for (uint32_t width = 1; width < n; width *= 2) {
    MOS_LOOK();
    level(cx, from, to, width, 0, n);
    void *done = to;
    to = from, from = done;
  }
  if (from == spare) memcpy(items_of(given), spare, size);
  mos_free(spare, size);
  return given;
}

mos_list *mos_list_join(mos_list **lists, uint32_t n, const mos_type *type) {
  uint64_t count = 0;
  for (uint32_t i = 0; i < n; i++) count += lists[i]->count;
  if (MOS_UNLIKELY(count > INT32_MAX)) too_long();
  mos_list *all = mos_list_new((uint32_t)count, type->size);
  if (count) all->count = (uint32_t)count;
  char *to = items_of(all);
  for (uint32_t i = 0; i < n; i++) {
    mos_list *one = lists[i];
    if (!one->count) {
      leave(one, type);
      continue;
    }
    memcpy(to, items_of(one), (size_t)one->count * type->size);
    bool is_only = mos_is_only(one); // its items move then
    if (!is_only && type->keep) type->keep(to, one->count);
    to += (size_t)one->count * type->size;
    if (is_only) mos_free(one, block_size(one->room, type->size));
    else leave(one, type);
  }
  return all;
}

mos_list *mos_list_concat(mos_list *given, const mos_list *other, const mos_type *type) {
  if (other->count == 0) return given;
  if (given->count == 0 && given->room < other->count) {
    leave(given, type);
    mos_keep(other);
    return (mos_list *)(uintptr_t)other;
  }
  uint32_t count = other->count;
  bool twice = given == other;
  given = mos_list_own(given, count, type);
  if (twice) other = given; // it may have moved
  char *end = items_of(given) + (size_t)given->count * type->size;
  memcpy(end, items_of(other), (size_t)count * type->size);
  if (type->keep) type->keep(end, count);
  given->count += count;
  return given;
}

mos_list *mos_list_slice(mos_list *xs, int32_t start, int32_t end, const mos_type *type) {
  uint32_t count = xs->count, size = type->size;
  uint32_t from = start < 0 ? 0 : (uint32_t)start, to = end < 0 ? 0 : (uint32_t)end;
  if (from > count) from = count;
  if (to > count) to = count;
  if (from == 0 && to == count) return xs;
  if (to <= from) {
    leave(xs, type);
    return no_items();
  }
  char *items = items_of(xs) + (size_t)from * size;
  // Changes a list that nobody else has in place, unless that would keep much memory for little.
  if (mos_is_only(xs) && to - from >= xs->room / 4) {
    if (type->drop) {
      type->drop(items_of(xs), from);
      type->drop(items_of(xs) + (size_t)to * size, count - to);
    }
    memmove(items_of(xs), items, (size_t)(to - from) * size);
    xs->count = to - from;
    return xs;
  }
  mos_list *part = mos_list_new(to - from, size);
  part->count = to - from;
  memcpy(items_of(part), items, (size_t)part->count * size);
  if (type->keep) type->keep(items, part->count);
  leave(xs, type);
  return part;
}

mos_list *mos_list_repeat(const void *item, int32_t count, const mos_type *type) {
  mos_list *xs = mos_list_new(count < 0 ? 0 : (uint32_t)count, type->size);
  if (count <= 0) return xs;
  char *items = items_of(xs);
  size_t size = (size_t)count * type->size, done = type->size;
  memcpy(items, item, done);
  for (; done <= size / 2; done *= 2) memcpy(items + done, items, done);
  memcpy(items + done, items, size - done);
  if (type->keep) type->keep(items, (uint32_t)count);
  xs->count = (uint32_t)count;
  return xs;
}

void *mos_list_open(mos_list **slot, int32_t index, const mos_type *type, mos_at at) {
  mos_list *xs = *slot;
  if ((uint32_t)index > xs->count) mos_stop_index(index, xs->count, at);
  *slot = xs = mos_list_own(xs, 1, type);
  char *gap = items_of(xs) + (size_t)index * type->size;
  memmove(gap + type->size, gap, (size_t)(xs->count - (uint32_t)index) * type->size);
  xs->count++;
  return gap;
}

void mos_list_close(mos_list *xs, uint32_t index, uint32_t item_size) {
  char *gap = items_of(xs) + (size_t)index * item_size;
  xs->count--;
  memmove(gap, gap + item_size, (size_t)(xs->count - index) * item_size);
}
