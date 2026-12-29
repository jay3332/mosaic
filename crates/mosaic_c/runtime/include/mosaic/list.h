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
mos_list *mos_list_join(mos_list **lists, uint32_t n, const mos_type *type); // all items in one list; takes the owners
mos_list *mos_list_slice(mos_list *given, int32_t start, int32_t end, const mos_type *type);
mos_list *mos_list_repeat(const void *item, int32_t count, const mos_type *type); // borrows the item; empty when `count` is below 0
void *mos_list_open(mos_list **xs, int32_t index, const mos_type *type, mos_at at);          // makes a gap for one item
void mos_list_close(mos_list *xs, uint32_t index, uint32_t item_size); // closes the gap of an item that was moved out

// An index that all of a loop was checked for before it began: see `mos_span`.
MOS_INLINE ptrdiff_t mos_sure_index(int32_t index, uint32_t count, mos_at at) {
  (void)count, (void)at;
  return index;
}

// An index that was checked: `xs->at[mos_index(i, xs->head.count, at)]`.
MOS_INLINE uint32_t mos_index(int32_t index, uint32_t count, mos_at at) {
  if (MOS_UNLIKELY((uint32_t)index >= count)) mos_stop_index(index, count, at);
  return (uint32_t)index;
}

// A list written in the source with constant items: `static MOS_LIST_LITERAL(primes, int32_t, 3) = MOS_ITEMS(3, 2, 3, 5);`, and then
// `MOS_LIST_OF(Ints, primes)`.
#define MOS_LIST_LITERAL(name, T, n) \
  const struct { \
    mos_list head; \
    T at[n]; \
  } name
#define MOS_LIST_OF(Name, literal) ((Name) & (literal))
#define MOS_ITEMS(n, ...) {{MOS_STATIC, n, n, 0}, {__VA_ARGS__}}

// Name is a pointer to the block. `at` is a `mos_at` for the message when an index is out of range. Shared code gets the block as `(mos_list *)xs` and not
// as `&xs->head`, which would only be good for the header: GCC warns about what is done with the items then.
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
    if (mos_left(xs)) mos_list_free((mos_list *)xs, &Type); \
  } \
  MOS_INLINE void Name##_set(Name *slot, Name value) { \
    Name old = *slot; \
    *slot = value; \
    Name##_drop(old); \
  } \
  MOS_INLINE Name Name##_new(uint32_t room) { return (Name)mos_list_new(room, sizeof(T)); } \
  /* The items, after making the slot their only owner. */ \
  MOS_INLINE T *Name##_own(Name *slot) { \
    if (MOS_UNLIKELY(!mos_is_only(*slot))) *slot = (Name)mos_list_own((mos_list *)*slot, 0, &Type); \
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
    if (MOS_UNLIKELY(!mos_is_only(xs) || xs->head.count == xs->head.room)) *slot = xs = (Name)mos_list_own((mos_list *)xs, 1, &Type); \
    xs->at[xs->head.count++] = given; \
  } \
  MOS_INLINE void Name##_insert(Name *slot, T given, int32_t index, mos_at at) { \
    mos_list *xs = (mos_list *)*slot; \
    T *gap = (T *)mos_list_open(&xs, index, &Type, at); \
    *slot = (Name)xs; \
    *gap = given; \
  } \
  MOS_INLINE T Name##_remove(Name *slot, int32_t index, mos_at at) { \
    T item = *Name##_change(slot, index, at); \
    mos_list_close((mos_list *)*slot, (uint32_t)index, sizeof(T)); \
    return item; \
  } \
  /* After moving the items that stay to the front of an owned list, and dropping the others: how many stay. */ \
  MOS_INLINE void Name##_cut(Name xs, uint32_t count) { \
    if (xs->head.count != count) xs->head.count = count; \
  } \
  MOS_INLINE Name Name##_concat(Name given, Name other) { return (Name)mos_list_concat((mos_list *)given, (mos_list *)other, &Type); } \
  MOS_INLINE Name Name##_slice(Name given, int32_t start, int32_t end) { return (Name)mos_list_slice((mos_list *)given, start, end, &Type); }

// `for x in xs`, borrowing: `MOS_EACH(Todo, t, xs) { … *t … }`. When the body can change where `xs` came from, keep `xs` first.
#define MOS_EACH(T, item, xs) \
  for (const T *item = (xs)->at, *item##_end = item + (xs)->head.count; item < item##_end; item++)

// A part of a list that is only read, so nothing is copied. As with `slice`, it is what is there. Whatever has the list keeps it meanwhile.
typedef struct {
  uint32_t from, count;
} mos_cut;
MOS_INLINE mos_cut mos_cut_of(uint32_t count, int32_t start, int32_t end) {
  uint32_t from = start < 0 ? 0 : (uint32_t)start, to = end < 0 ? 0 : (uint32_t)end;
  if (to > count) to = count;
  if (from > to) from = to;
  mos_cut part = {from, to - from};
  return part;
}
// A part of a part.
MOS_INLINE mos_cut mos_cut_in(mos_cut whole, int32_t start, int32_t end) {
  mos_cut part = mos_cut_of(whole.count, start, end);
  part.from += whole.from;
  return part;
}
// `for x in xs.slice(…)`: `first` is the first item, and `count` how many there are.
#define MOS_EACH_OF(T, item, first, count) for (const T *item = (first), *item##_end = item + (count); item < item##_end; item++)

// `==`, with SAME(a, b) for two pointers to items, as Name_eq. When there is a `float` in the items it is MOS_LIST_EQ_FLOAT, because a list with NaN
// isn't equal to itself. MOS_LIST_COMPARE is for other comparisons, such as Name_same for whether a cell changed.
#define MOS_LIST_EQ(Name, SAME) MOS_LIST_COMPARE(Name##_eq, Name, SAME)
#define MOS_LIST_EQ_FLOAT(Name, SAME) MOS_LIST_COMPARE_WITH(Name##_eq, Name, SAME, false)
#define MOS_LIST_COMPARE(function, Name, SAME) MOS_LIST_COMPARE_WITH(function, Name, SAME, a == b)
#define MOS_LIST_COMPARE_WITH(function, Name, SAME, KNOWN) \
  MOS_LOCAL bool function(Name a, Name b) { \
    if (KNOWN) return true; \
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

// `sorted_with`: `Name_fn(given, cx)`. AFTER(cx, a, b) says that `a` must come after `b`, for two pointers to items. Merges runs of 1, 2, 4, … items, and
// compares the same items in the same order as the library's source does, which counts when the comparison isn't a pure function.
//
// A level merges the runs of `width` items from the item `start`, which begins two of them, to the item `end`, and puts them into `to`.
typedef void mos_sort_level(const void *cx, const void *from, void *to, uint32_t width, uint32_t start, uint32_t end);
mos_list *mos_list_sort(mos_list *given, const mos_type *type, mos_sort_level *level, const void *cx);
#define MOS_SORT_LEVEL(fn, T, Cx, AFTER) \
  static void fn(const void *cx_at, const void *from_at, void *to_at, uint32_t width, uint32_t start, uint32_t n) { \
    Cx cx = *(Cx const *)cx_at; \
    T const *from = (T const *)from_at; \
    MOS_UNUSED(cx); \
    while (start < n) { \
      uint32_t middle = n - start > width ? start + width : n, end = n - middle > width ? middle + width : n; \
      T const *a = from + start, *a_end = from + middle, *b = a_end, *b_end = from + end; \
      T *out = (T *)to_at + start; \
      while (a < a_end && b < b_end) { \
        bool second = AFTER(cx, a, b); \
        *out++ = *(second ? b : a); \
        a += !second, b += second; \
      } \
      memcpy(out, a, (size_t)(a_end - a) * sizeof(T)); \
      memcpy(out + (a_end - a), b, (size_t)(b_end - b) * sizeof(T)); \
      start = end; \
    } \
  }
#define MOS_LIST_SORT(Name, T, Type, fn, Cx, AFTER) \
  MOS_SORT_LEVEL(Name##_##fn##_level, T, Cx, AFTER) \
  MOS_INLINE Name Name##_##fn(Name given, Cx cx) { return (Name)mos_list_sort((mos_list *)given, &Type, Name##_##fn##_level, &cx); }

// Types of plain items, by size.
extern const mos_type mos_plain1, mos_plain2, mos_plain4, mos_plain8, mos_plain16, mos_strings;

#endif
