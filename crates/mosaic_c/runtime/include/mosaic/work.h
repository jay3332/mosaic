// Work in the background. It runs on another thread if everything that goes in and comes out can cross, and if not in place: in a turn of its own, as
// a part of the task that waits for it.
#ifndef MOSAIC_WORK_H
#define MOSAIC_WORK_H

#include "foreign.h"
#include "inst.h"

// Pieces: a loop that only adds to a list runs on several threads, if it takes long and is in a work. There is one of these for each such loop.
typedef struct mos_pieces {
  mos_list *(*call)(mos_fn *fn, int32_t first, int32_t last); // what a part of the loop adds
  bool (*mark)(const void *fn);                               // marks what the function value has captured, if that can be; or null
  const mos_type *type;                                       // of the items that it adds
  uint32_t each; // how long an item took the last time, in ns and 1 more. 0 when nobody knows
  uint32_t skip; // so many times it isn't worth asking, because the last time was short
} mos_pieces;

// `in_background(work)`: `kind` is that of the result, and `run` calls the function value.
typedef struct mos_work_kind {
  mos_task_kind task;
  void (*run)(mos_fn *work, void *result);
#if defined(MOS_THREADS)
  mos_task_kind apart; // the same for one on another thread
#endif
} mos_work_kind;
typedef struct mos_work_task {
  mos_task task;
  mos_fn *work;
} mos_work_task; // the result follows
bool mos_work_run(mos_task *task);
void mos_work_cancel(mos_task *task);
#if defined(MOS_THREADS)
typedef struct mos_apart mos_apart;
typedef struct mos_apart_task {
  mos_task task;
  mos_apart *apart;
} mos_apart_task; // the result follows
void mos_apart_cancel(mos_task *task);
#define MOS_APART(...) , __VA_ARGS__
#else
#define MOS_APART(...)
#endif
#define MOS_WORK_KIND(T, drop_result, run) \
  { {sizeof(mos_work_task) + sizeof(T), sizeof(mos_work_task), sizeof(T), mos_work_run, mos_work_cancel, drop_result}, run \
    MOS_APART({sizeof(mos_apart_task) + sizeof(T), sizeof(mos_apart_task), sizeof(T), NULL, mos_apart_cancel, drop_result}) }
#define MOS_WORK_KIND_VOID(run) \
  { {sizeof(mos_work_task), 0, 0, mos_work_run, mos_work_cancel, NULL}, run MOS_APART({sizeof(mos_apart_task), 0, 0, NULL, mos_apart_cancel, NULL}) }

// Gives what every async function gives. The function value is taken over, and has everything that it reads. What it prints and its stop belong to the
// turn in which it arrives, and of one that is cancelled before, nothing has happened.
mos_task *mos_background(const mos_work_kind *kind, mos_fn *given);

// `until(holds)` of `std.tasks`, when it doesn't hold yet. `kind` calls the function value, which gives a `bool` and is taken over. Of several that
// wait, only one goes on at a time, the one that has waited longest, once no other task is ready.
mos_task *mos_until(const mos_work_kind *kind, mos_fn *given);
#if defined(MOS_THREADS)
// The same on another thread. `mark` marks what the function has captured, or is null if that is nothing. The function itself goes along. What the
// work gives needs no marks: nobody else has it when the work has ended.
mos_task *mos_background_apart(const mos_work_kind *kind, mos_fn *given, bool (*mark)(const void *fn));

// For such functions: marks a block, if there is one, and remembers that what is in it has to be marked with `inside` too. That happens one after the
// other and not inside of each other, so values can be as deep as they like. Null if there is nothing in it.
void mos_mark_all(const void *block, void (*inside)(const void *block));
MOS_INLINE void mos_mark_text(mos_str s) {
  if (s) mos_str_mark(s);
}

// The same for a function value that one of them has captured. False if other threads can't call it.
bool mos_mark_fn(const void *fn);

// Also for them: this work can call foreign functions, and gets this handle, which can be null.
void mos_mark_calls(void);
void mos_mark_foreign(mos_foreign f);

// See `mos_pieces`.
bool mos_may_split(mos_pieces *p, int64_t count);
// What `call` gives for all from `first` to `last`. Takes the function value over. What it prints, and how it stops, is the same as without pieces.
mos_list *mos_in_pieces(mos_pieces *p, int64_t first, int64_t last, mos_fn *given);

// A kernel for many items: `part` does `count` of them from `from`, and needs nothing whose owners are counted. In a work that is cut like a loop, if it
// takes long. `p` only remembers the time.
typedef void mos_run_part(const void *cx, uint32_t from, uint32_t count);
void mos_run_apart(mos_pieces *p, mos_run_part *part, const void *cx, uint32_t count);
// Whether this thread does a work, and not a turn.
bool mos_is_apart(void);

// Lists of a work that a graphics card has too, so they needn't be sent again. Each has one more owner, so whoever changes one gets a copy. See card.h.
typedef struct mos_held {
  mos_list *list; // its items are words, and need no `drop`
  uint64_t id;
  size_t size; // of the block
  bool is_result, was_used, is_needed; // the last one: by the call that is being made
} mos_held;
typedef struct mos_holds {
  mos_held at[8];
  uint32_t count;
  uint32_t wasted[2]; // how many weren't used again, one after the other: of those that were sent, and of results
  size_t size;        // of all
  void (*forget)(uint64_t id);
} mos_holds;
extern MOS_PER_THREAD mos_holds *mos_on_card; // null in a turn, and in a piece of a loop

// `sorted_with` in a work: like `mos_list_sort`, on several threads if it takes long. `mark` marks the items, or is null if they need none. Sorting must do
// nothing but give the order. If it stops, it does so where `mos_list_sort` would.
mos_list *mos_sort_apart(mos_list *given, const mos_type *type, mos_sort_level *level, const void *cx, mos_fn *order, void (*mark)(const void *list));

// `print`: on another thread the line is kept until the work arrives.
void mos_say(mos_str line);
#else
// For compilers without what threads need: in place.
MOS_INLINE mos_task *mos_background_apart(const mos_work_kind *kind, mos_fn *given, bool (*mark)(const void *fn)) {
  MOS_UNUSED(mark);
  return mos_background(kind, given);
}
MOS_INLINE void mos_mark_all(const void *block, void (*inside)(const void *block)) { MOS_UNUSED(block), MOS_UNUSED(inside); }
MOS_INLINE void mos_mark_text(mos_str s) { MOS_UNUSED(s); }
MOS_INLINE bool mos_mark_fn(const void *fn) {
  MOS_UNUSED(fn);
  return true;
}
MOS_INLINE void mos_mark_calls(void) {}
MOS_INLINE void mos_mark_foreign(mos_foreign f) { MOS_UNUSED(f); }
MOS_INLINE void mos_say(mos_str line) { mos_print(line); }
MOS_INLINE mos_list *mos_sort_apart(mos_list *given, const mos_type *type, mos_sort_level *level, const void *cx, mos_fn *order, void (*mark)(const void *list)) {
  MOS_UNUSED(order), MOS_UNUSED(mark);
  return mos_list_sort(given, type, level, cx);
}
MOS_INLINE bool mos_may_split(mos_pieces *p, int64_t count) {
  MOS_UNUSED(p), MOS_UNUSED(count);
  return false;
}
typedef void mos_run_part(const void *cx, uint32_t from, uint32_t count);
MOS_INLINE void mos_run_apart(mos_pieces *p, mos_run_part *part, const void *cx, uint32_t count) {
  MOS_UNUSED(p);
  part(cx, 0, count);
}
MOS_INLINE mos_list *mos_in_pieces(mos_pieces *p, int64_t first, int64_t last, mos_fn *given) {
  mos_list *all = p->call(given, (int32_t)first, (int32_t)last);
  if (mos_left(given)) mos_fn_free(given);
  return all;
}
#endif

// An `async computed` that only computes: a run that is outdated may still arrive, but only for a while.
typedef struct mos_late {
  mos_run run; // the time that it has
  mos_inst *owner;
  bool is_over;
} mos_late;
// Its inputs have changed. Whether `run`, which is on its way, goes on: for `ms` from the first time that this says so.
bool mos_may_go_on(mos_late *late, mos_inst *owner, const mos_run *run, double ms);
// The run isn't outdated, or there is none any more.
void mos_is_current(mos_late *late);

#endif
