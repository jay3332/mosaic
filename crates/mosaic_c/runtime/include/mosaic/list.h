// Lists: a block with a count of owners, shared until someone changes it, and changed in place by an only owner.
//
// MOS_LIST makes a type for one kind of item. What it defines is small and inline; growing, copying and moving items is
// shared code in src/list.c that gets the item's `mos_type`.
#ifndef MOSAIC_LIST_H
#define MOSAIC_LIST_H

#include "base.h"

typedef struct mos_list {
  uint32_t owners;
  uint32_t count;
  uint32_t room; // items that fit
  uint32_t unused;
} mos_list; // the items follow

extern const mos_list mos_no_items; // the empty list of every type

mos_list *mos_list_new(uint32_t room, uint32_t item_size);
void mos_list_free(mos_list *xs, const mos_type *type); // it has no owner any more
// Gives a list with the same items, this caller as only owner, and room for `more`. Takes the owner that was given.
mos_list *mos_list_own(mos_list *xs, uint32_t more, const mos_type *type);
mos_list *mos_list_concat(mos_list *given, const mos_list *other, const mos_type *type);
mos_list *mos_list_slice(mos_list *given, int32_t start, int32_t end, const mos_type *type);
mos_list *mos_list_repeat(const void *item, int32_t count, const mos_type *type, mos_at at); // borrows the item
void *mos_list_open(mos_list **xs, int32_t index, const mos_type *type, mos_at at);          // makes a gap for one item
void mos_list_close(mos_list *xs, uint32_t index, uint32_t item_size); // closes the gap of an item that was moved out

// A list written in the source with constant items: `static MOS_LIST_LITERAL(primes, int32_t, 3) = MOS_ITEMS(3, 2, 3, 5);`
#define MOS_LIST_LITERAL(name, T, n) \
  const struct { \
    mos_list head; \
    T at[n]; \
  } name
#define MOS_ITEMS(n, ...) {{MOS_STATIC, n, n, 0}, {__VA_ARGS__}}

// Name is a pointer to the block. `at` is a `mos_at` for the message when an index is out of range.
#define MOS_LIST(Name, T, Type) \
  typedef struct Name##_data { \
    mos_list head; \
    T at[]; \
  } *Name; \
  MOS_INLINE Name Name##_keep(Name xs) { \
    mos_keep(xs); \
    return xs; \
  } \
  MOS_INLINE void Name##_drop(Name xs) { \
    if (mos_left(xs)) mos_list_free(&xs->head, &Type); \
  } \
  MOS_INLINE void Name##_set(Name *slot, Name value) { \
    Name old = *slot; \
    *slot = value; \
    Name##_drop(old); \
  } \
  MOS_INLINE Name Name##_new(uint32_t room) { return (Name)mos_list_new(room, sizeof(T)); } \
  /* The items, after making the slot their only owner. */ \
  MOS_INLINE T *Name##_own(Name *slot) { \
    if (MOS_UNLIKELY((*slot)->head.owners != 1)) *slot = (Name)mos_list_own(&(*slot)->head, 0, &Type); \
    return (*slot)->at; \
  } \
  /* The item at an index, to look at. */ \
  MOS_INLINE const T *Name##_at(Name xs, int32_t index, mos_at at) { \
    if (MOS_UNLIKELY((uint32_t)index >= xs->head.count)) mos_stop_index(index, xs->head.count, at); \
    return &xs->at[index]; \
  } \
  /* The item at an index, to change. */ \
  MOS_INLINE T *Name##_change(Name *slot, int32_t index, mos_at at) { \
    if (MOS_UNLIKELY((uint32_t)index >= (*slot)->head.count)) mos_stop_index(index, (*slot)->head.count, at); \
    return &Name##_own(slot)[index]; \
  } \
  MOS_INLINE void Name##_push(Name *slot, T given) { \
    Name xs = *slot; \
    if (MOS_UNLIKELY(xs->head.owners != 1 || xs->head.count == xs->head.room)) *slot = xs = (Name)mos_list_own(&xs->head, 1, &Type); \
    xs->at[xs->head.count++] = given; \
  } \
  MOS_INLINE void Name##_insert(Name *slot, T given, int32_t index, mos_at at) { \
    mos_list *xs = &(*slot)->head; \
    T *gap = (T *)mos_list_open(&xs, index, &Type, at); \
    *slot = (Name)xs; \
    *gap = given; \
  } \
  MOS_INLINE T Name##_remove(Name *slot, int32_t index, mos_at at) { \
    T item = *Name##_change(slot, index, at); \
    mos_list_close(&(*slot)->head, (uint32_t)index, sizeof(T)); \
    return item; \
  } \
  MOS_INLINE Name Name##_concat(Name given, Name other) { return (Name)mos_list_concat(&given->head, &other->head, &Type); } \
  MOS_INLINE Name Name##_slice(Name given, int32_t start, int32_t end) { return (Name)mos_list_slice(&given->head, start, end, &Type); }

// `for x in xs`, borrowing: `MOS_EACH(Todo, t, xs) { … *t … }`. When the body can change where `xs` came from, keep `xs` first.
#define MOS_EACH(T, item, xs) \
  for (const T *item = (xs)->at, *item##_end = item + (xs)->head.count; item < item##_end; item++)

// `==`, with SAME(a, b) for two pointers to items.
#define MOS_LIST_EQ(Name, SAME) \
  MOS_LOCAL bool Name##_eq(Name a, Name b) { \
    if (a == b) return true; \
    if (a->head.count != b->head.count) return false; \
    for (uint32_t i = 0; i < a->head.count; i++) \
      if (!SAME(&a->at[i], &b->at[i])) return false; \
    return true; \
  }
#define MOS_LIST_HASH(Name, HASH) \
  MOS_LOCAL uint32_t Name##_hash(Name a) { \
    uint32_t h = mos_hash_u32(a->head.count); \
    for (uint32_t i = 0; i < a->head.count; i++) h = mos_hash_and(h, HASH(&a->at[i])); \
    return h; \
  }

// Types of plain items, by size.
extern const mos_type mos_plain1, mos_plain2, mos_plain4, mos_plain8, mos_plain16, mos_counted, mos_strings;

#endif
