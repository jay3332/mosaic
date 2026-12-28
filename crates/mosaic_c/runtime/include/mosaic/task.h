// Async functions. Each is a state machine: a struct that starts with a `mos_task` and holds what is needed after a wait, and a function that
// runs from one wait to the next. The struct is on the stack until the first wait that really waits, so a call that finishes at once
// allocates nothing.
#ifndef MOSAIC_TASK_H
#define MOSAIC_TASK_H

#include "fn.h"
#include "list.h"

typedef struct mos_task mos_task;
struct mos_inst;

typedef struct mos_task_kind {
  uint32_t size;        // of the whole struct
  uint32_t result_at;   // where the result is in it
  uint32_t result_size; // 0 without one
  // Goes on from `state`. True when it finished and its result is in place; false when it waits.
  bool (*run)(mos_task *task);
  // It won't go on: runs the `defer`s and releases the values that are alive in `state`. What it waited for is gone already. Null when there
  // is nothing to do.
  void (*cancel)(mos_task *task);
  void (*drop_result)(void *result); // for results that nobody takes; null when they are plain
} mos_task_kind;

struct mos_task {
  const mos_task_kind *kind;
  uint16_t state;   // the wait it is at; 0 at the start
  uint8_t flags;
  uint8_t unused;
  uint32_t waiting; // for how many calls, without those that are aside
  uint32_t got;     // which of the results of an `await` have arrived: one bit each
  uint32_t place;   // where in the struct of `awaiter` the result goes
  uint32_t which;   // its bit in `got` of `awaiter`
  uint32_t order;   // rises with every task that is started
  mos_task *awaiter;
  mos_task *calls;               // what it waits for, newest first, linked by `next`
  mos_task *next, **from;        // in `calls` of the awaiter, or in the tasks of its instance
  mos_task *ready_next, **ready_from; // in the queue of tasks that can go on
};
enum {
  MOS_TASK_READY = 1,   // is in the queue
  MOS_TASK_RESTING = 2, // a `mount` that finished and has `defer`s left for the end
  MOS_TASK_RUN = 4,     // `awaiter` is a mos_run
  MOS_TASK_ASIDE = 8,   // the wait that `awaiter` is at isn't for this one
  MOS_TASK_OUTSIDE = 16, // it is in the queue of those that go on outside of turns, which only tests have
  MOS_TASK_FIRST = 64,   // goes on when one of its calls has finished, and the others are cancelled
  MOS_TASK_LATE = 32,    // its instance was removed before it started: it goes on only when another one waits for it
};

extern uint32_t mos_task_order;

// The end of every async function: `return mos_task_go(&frame.task);` gives null when it finished, and the result is in `frame`. Otherwise
// what it gives is the struct, moved to memory of its own, that finishes later.
mos_task *mos_task_wait(mos_task *frame);
MOS_INLINE mos_task *mos_task_go(mos_task *frame) {
  frame->flags = 0;
  frame->state = 0;
  frame->waiting = 0;
  frame->order = ++mos_task_order;
  frame->calls = NULL;
#if defined(MOS_TESTS)
  frame->awaiter = NULL, frame->from = NULL;
#endif
  return MOS_LIKELY(frame->kind->run(frame)) ? NULL : mos_task_wait(frame);
}

// `await`. In state N of a run function, with results at `f->a` and `f->b`:
//
//   mos_wait_start(task, N);
//   mos_wait_for(task, 0, offsetof(frame, a), first(…, &f->a));
//   mos_wait_for(task, 1, offsetof(frame, b), second(…, &f->b));
//   if (task->waiting) return false;
//   MOS_FALLTHROUGH;
//   case N:
//
// When it is cancelled in state N, `task->got` says which of the results are there and must be released.
MOS_INLINE void mos_wait_start(mos_task *task, uint32_t state) {
  task->state = (uint16_t)state;
  task->got = 0;
}
void mos_wait_link(mos_task *task, uint32_t which, size_t place, mos_task *call);
// `which` is below 32: an `await` of more calls waits for some of them through functions of their own, which each have an `await` of up to 32.
MOS_INLINE void mos_wait_for(mos_task *task, uint32_t which, size_t place, mos_task *call) {
  if (call) mos_wait_link(task, which, place, call);
  else task->got |= UINT32_C(1) << which;
}

// Arguments can wait too. Those of the first call do so before mos_wait_start. When others do, the calls before them are going on already, as `a`
// in `await (a(), b(await c()))`:
//
//   mos_wait_start(task, 1);
//   mos_wait_for(task, 0, offsetof(frame, t1), a(&f->t1));
//   mos_wait_inside(task, 1);                                 // `a` is put aside, and has its result in `got` when it ends meanwhile
//   mos_wait_for(task, 1, offsetof(frame, t2), c(&f->t2));
//   if (task->waiting) return false;
//   MOS_FALLTHROUGH;
//   case 1:;
//   mos_wait_for(task, 2, offsetof(frame, t3), b(f->t2, &f->t3));
//   mos_wait_rest(task, 2, 0x5);                              // now for those with these bits
//   if (task->waiting) return false;
//   MOS_FALLTHROUGH;
//   case 2:;
void mos_wait_inside(mos_task *task, uint32_t state);
void mos_wait_rest(mos_task *task, uint32_t state, uint32_t bits);

// Starts a call that nobody waits for: `mos_task_own(inst, call, …)` makes it a task of the instance. `call` may be null: then it has finished,
// and the caller has released the result.
void mos_task_own(struct mos_inst *owner, mos_task *call);
// The start of a function value that belongs to an instance: when nobody waits for it, it is a task of this one, whoever has called.
mos_task *mos_task_of(struct mos_inst *owner, mos_task *call);
// Ends a waiting task, from the inside out. Only watches that start again, `reload()`, removing and the end of a `first` do this, and no task runs then.
void mos_task_cancel(mos_task *task);

// One place for a call that is replaced when it starts again: a `watch` or an `async computed`. Part of a larger struct.
//
//   mos_run_stop(&self->tracks_run);                           // cancels the call before
//   … the cell is `loading` …
//   mos_task *call = fetch_tracks(self->album, &result);
//   mos_run_go(&self->tracks_run, &self->inst, call, &result); // call and result are taken over
typedef struct mos_run mos_run;
struct mos_run {
  mos_task *task;                           // null when nothing is going on
  void (*told)(mos_run *run, void *result); // takes the result over at once when the call finishes; null when there is none
};
void mos_run_stop(mos_run *run);
void mos_run_go(mos_run *run, struct mos_inst *owner, mos_task *call, void *result);

// `mount`: the end of a function with `defer`s in its outermost block is `return mos_rest(task, state);`. They run when the instance is removed.
MOS_INLINE bool mos_rest(mos_task *task, uint32_t state) {
  task->state = (uint16_t)state;
  task->flags |= MOS_TASK_RESTING;
  task->order = ++mos_task_order; // the last one to end is the first to run its `defer`s
  return false;
}

// `spawn f()` as a value, a counted `Task<T>`. `type` describes T; the result is null for `void`.
typedef struct mos_handle_data {
  uint32_t owners;
  bool done;
  mos_run run;
  const mos_type *type;
  mos_task *waiting; // one for each `await` of it, in order
} *mos_handle;       // the result follows
mos_handle mos_handle_new(struct mos_inst *owner, mos_task *call, void *given_result, const mos_type *type);
mos_task *mos_handle_wait(mos_handle handle, void *out); // `await handle`: a copy of the result
void mos_handle_free(mos_handle handle);
MOS_INLINE mos_handle mos_handle_keep(mos_handle handle) {
  mos_keep(handle);
  return handle;
}
MOS_INLINE void mos_handle_drop(mos_handle handle) {
  if (mos_left(handle)) mos_handle_free(handle);
}
MOS_INLINE void mos_handle_set(mos_handle *slot, mos_handle value) {
  mos_handle old = *slot;
  *slot = value;
  mos_handle_drop(old);
}
MOS_SOME(mos_handle)

// Timers: `clock.sleep(ms)`. Always waits, even for no time at all.
mos_task *mos_sleep(double ms);

// `xs.map_async(change, at_once: n)`: gives what every async function gives, and the list of results at `out`. A type `U` that is `void` is a uint8_t.
typedef struct mos_map_kind {
  const mos_type *item, *result;
  mos_task *(*call)(mos_fn *change, const void *item, void *result); // calls `change` with an item
} mos_map_kind;
mos_task *mos_map_async(const mos_map_kind *kind, mos_list *given, mos_fn *given_change, int32_t at_once, void *out);

// `first(a, b)` of `std.tasks`: starts the functions in the list, and gives what every async function gives. The result of the first one that finishes
// is at `out`. The others are cancelled in the same step, newest first, and those after one that finishes at once never start.
typedef struct mos_first_kind {
  const mos_type *work, *result; // `result` is null for `void`
  mos_task *(*call)(mos_fn *work, void *result);
} mos_first_kind;
mos_task *mos_first(const mos_first_kind *kind, mos_list *given, void *out);

// Something that the library finishes, as in `mos_op *op = mos_op_new(&kind); mos_http_send(op, &request);`. MOS_OP_KIND makes the kind for a
// type of result: `static const struct { … } … = MOS_OP_KIND(mos_str, drop)`.
mos_task *mos_op_new(const mos_task_kind *kind);
void mos_op_dropped(mos_task *op);
#define MOS_OP_KIND(T, drop_result) \
  { sizeof(mos_task) + sizeof(T), sizeof(mos_task), sizeof(T), NULL, mos_op_dropped, drop_result }
#define MOS_OP_KIND_VOID \
  { sizeof(mos_task), 0, 0, NULL, mos_op_dropped, NULL }

void mos_tasks_run(void); // until no task is ready
// Lets the first task go on whose `until` holds: see `mos_until`. False when there is none.
bool mos_let_go(void);
bool mos_tasks_ready(void);

#endif
