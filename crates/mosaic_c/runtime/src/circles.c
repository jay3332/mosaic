// Frees removed frames that are owned only by each other. See "Circles" in inst.h.
#include "mosaic/inst.h"

typedef struct {
  const void *block;
  mos_visit *contents;
  uint32_t seen; // owners that were found
  bool live;     // something that wasn't looked at owns it, or owns something that leads to it
} found;
struct mos_visitor {
  found *all;
  uint32_t count, room;
  uint32_t *table, mask; // number in `all` plus one
  uint32_t *next, waiting; // live ones to go on from
  bool marking;
};

static mos_frame **maybe; // each has an owner here
static uint32_t maybe_count, maybe_room, maybe_most = 64;

void mos_circle_maybe(mos_frame *f) {
  if (maybe_count == maybe_room) {
    uint32_t room = maybe_room ? maybe_room * 2 : 16;
    maybe = maybe ? mos_realloc(maybe, maybe_room * sizeof *maybe, room * sizeof *maybe) : mos_alloc(room * sizeof *maybe);
    maybe_room = room;
  }
  mos_keep(f);
  maybe[maybe_count++] = f;
}

static uint32_t place_of(const mos_visitor *v, const void *block) {
  uint32_t at = mos_hash_u64((uint64_t)(uintptr_t)block) & v->mask;
  while (v->table[at] && v->all[v->table[at] - 1].block != block) at = (at + 1) & v->mask;
  return at;
}

static void grow(mos_visitor *v) {
  uint32_t room = v->room ? v->room * 2 : 64;
  if (v->room) mos_free(v->table, (size_t)(v->mask + 1) * sizeof *v->table);
  v->all = v->room ? mos_realloc(v->all, v->room * sizeof *v->all, room * sizeof *v->all) : mos_alloc(room * sizeof *v->all);
  v->room = room, v->mask = room * 2 - 1;
  size_t size = (size_t)(v->mask + 1) * sizeof *v->table;
  v->table = memset(mos_alloc(size), 0, size);
  for (uint32_t i = 0; i < v->count; i++) v->table[place_of(v, v->all[i].block)] = i + 1;
}

void mos_see(mos_visitor *v, const void *block, mos_visit *contents) {
  if (!block || *(const uint32_t *)block >= MOS_STATIC) return;
  uint32_t at = place_of(v, block);
  if (v->marking) {
    found *f = &v->all[v->table[at] - 1];
    if (!f->live) f->live = true, v->next[v->waiting++] = v->table[at] - 1;
    return;
  }
  if (!v->table[at]) {
    if (v->count == v->room) grow(v), at = place_of(v, block);
    v->all[v->count++] = (found){block, contents, 0, false};
    v->table[at] = v->count;
  }
  v->all[v->table[at] - 1].seen++;
}

void mos_frame_visit(const void *frame, mos_visitor *v) {
  const mos_frame *f = frame;
  if (f->kind->visit && !(f->flags & MOS_FRAME_EMPTY)) f->kind->visit(f, v);
  if (f->keeps & MOS_KEEPS_SELF) mos_see(v, ((const mos_block *)f)->self, mos_frame_visit);
  if (f->keeps & MOS_KEEPS_UP) mos_see(v, f->up, mos_frame_visit);
}

// Whether it has freed something.
static bool free_dead(void) {
  mos_visitor v = {.count = 0};
  grow(&v);
  for (uint32_t i = 0; i < maybe_count; i++) mos_see(&v, maybe[i], mos_frame_visit);
  for (uint32_t i = 0; i < v.count; i++)
    if (v.all[i].contents) v.all[i].contents(v.all[i].block, &v);

  v.marking = true;
  v.next = mos_alloc(v.count * sizeof *v.next);
  for (uint32_t i = 0; i < v.count; i++) {
    if (*(const uint32_t *)v.all[i].block > v.all[i].seen) mos_see(&v, v.all[i].block, NULL);
    while (v.waiting) {
      const found *f = &v.all[v.next[--v.waiting]];
      if (f->contents) f->contents(f->block, &v);
    }
  }

  // Every circle goes through a frame, so releasing the cells of all of them opens each one.
  uint32_t dead = 0, kept = 0;
  for (uint32_t i = 0; i < v.count; i++)
    if (!v.all[i].live && v.all[i].contents == mos_frame_visit) {
      v.next[dead++] = i;
      mos_keep((void *)(uintptr_t)v.all[i].block);
    }
  for (uint32_t i = 0; i < maybe_count; i++) {
    if (v.all[v.table[place_of(&v, maybe[i])] - 1].live) maybe[kept++] = maybe[i];
    else mos_frame_drop(maybe[i]);
  }
  for (uint32_t i = 0; i < dead; i++) {
    mos_frame *f = (mos_frame *)(uintptr_t)v.all[v.next[i]].block;
    bool full = !(f->flags & MOS_FRAME_EMPTY);
    f->flags |= MOS_FRAME_EMPTY;
    if (full && f->kind->drop) f->kind->drop(f);
  }
  for (uint32_t i = 0; i < dead; i++) mos_frame_drop((mos_frame *)(uintptr_t)v.all[v.next[i]].block);

  mos_free(v.next, v.count * sizeof *v.next);
  mos_free(v.table, (size_t)(v.mask + 1) * sizeof *v.table);
  mos_free(v.all, v.room * sizeof *v.all);
  maybe_count = kept;
  return dead > 0;
}

void mos_circles_free(bool all) {
  if (!maybe_count || (!all && maybe_count < maybe_most)) return;
  // What was freed may have been the last that led to another circle, through something without a `visit`. While the program runs, the next time finds it.
  while (free_dead() && all && maybe_count) {}
  maybe_most = maybe_count < 32 ? 64 : maybe_count * 2;
  if (all) {
    for (uint32_t i = 0; i < maybe_count; i++) mos_frame_drop(maybe[i]);
    mos_free(maybe, maybe_room * sizeof *maybe);
    maybe = NULL, maybe_count = maybe_room = 0, maybe_most = 64;
  }
}
