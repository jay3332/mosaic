// Tasks, timers, and operations of the library.
#include "mosaic/task.h"

#include <math.h>

#include "mosaic.h"
#include "mosaic/inst.h"

static mos_task *running; // the one whose `run` was called by the queue
static mos_task *ready_first, **ready_last = &ready_first;

// Lists ---------------------------------------------------------------------------------------------------------------

static void link_first(mos_task **list, mos_task *t) {
  t->next = *list;
  if (t->next) t->next->from = &t->next;
  t->from = list;
  *list = t;
}
static void unlink_task(mos_task *t) {
  if (!t->from) return;
  *t->from = t->next;
  if (t->next) t->next->from = t->from;
  t->from = NULL, t->next = NULL;
}

static void make_ready(mos_task *t) {
  t->flags |= MOS_TASK_READY;
  t->ready_next = NULL;
  t->ready_from = ready_last;
  *ready_last = t;
  ready_last = &t->ready_next;
}
static void unready(mos_task *t) {
  if (!(t->flags & MOS_TASK_READY)) return;
  t->flags &= (uint8_t)~MOS_TASK_READY;
  *t->ready_from = t->ready_next;
  if (t->ready_next) t->ready_next->ready_from = t->ready_from;
  else ready_last = t->ready_from;
}
bool mos_tasks_ready(void) { return ready_first != NULL; }

// Waiting -------------------------------------------------------------------------------------------------------------

mos_task *mos_task_wait(mos_task *frame) {
  mos_task *t = memcpy(mos_alloc(frame->kind->size), frame, frame->kind->size);
  t->awaiter = NULL, t->next = NULL, t->from = NULL;
  if (t->calls) t->calls->from = &t->calls;
  for (mos_task *c = t->calls; c; c = c->next) c->awaiter = t;
  return t;
}

void mos_wait_link(mos_task *task, uint32_t which, size_t place, mos_task *call) {
  call->awaiter = task;
  call->which = UINT32_C(1) << which;
  call->place = (uint32_t)place;
  link_first(&task->calls, call);
  task->waiting++;
}

static void *result_of(mos_task *t) { return (char *)t + t->kind->result_at; }

static void drop_result(mos_task *t) {
  if (t->kind->drop_result) t->kind->drop_result(result_of(t));
}

// The result of `t` is in place. Gives it to whoever wants it, and frees `t`.
static void finish(mos_task *t) {
  const mos_task_kind *kind = t->kind;
  mos_task *awaiter = t->awaiter;
  unlink_task(t);
  if (t->flags & MOS_TASK_RUN) {
    mos_run *run = (mos_run *)(void *)awaiter;
    run->task = NULL;
    if (run->kind) run->kind->told(run, result_of(t));
  } else if (awaiter) {
    if (kind->result_size) memcpy((char *)awaiter + t->place, result_of(t), kind->result_size);
    awaiter->got |= t->which;
    if (--awaiter->waiting == 0) make_ready(awaiter);
  } else {
    drop_result(t);
  }
  mos_free(t, kind->size);
}

// Ends a task that is in no list any more.
static void end(mos_task *t) {
  while (t->calls) {
    mos_task *call = t->calls;
    unlink_task(call);
    end(call);
  }
  unready(t);
  if (t->kind->cancel) t->kind->cancel(t);
  mos_free(t, t->kind->size);
}

void mos_task_cancel(mos_task *t) {
  unlink_task(t);
  if (t->flags & MOS_TASK_RUN) {
    ((mos_run *)(void *)t->awaiter)->task = NULL;
    t->flags &= (uint8_t)~MOS_TASK_RUN;
  }
  t->awaiter = NULL;
  for (mos_task *r = running; r; r = r->flags & MOS_TASK_RUN ? NULL : r->awaiter)
    if (r == t) {
      t->flags |= MOS_TASK_UNWANTED;
      return;
    }
  end(t);
}

void mos_tasks_run(void) {
  while (ready_first) {
    mos_task *t = ready_first, *unwanted = NULL;
    unready(t);
    running = t;
    bool done = t->kind->run(t);
    running = NULL;
    for (mos_task *a = t; a; a = a->flags & MOS_TASK_RUN ? NULL : a->awaiter)
      if (a->flags & MOS_TASK_UNWANTED) unwanted = a;
    if (!unwanted) {
      if (done) finish(t);
      continue;
    }
    if (done) {
      unlink_task(t);
      drop_result(t);
      bool all = unwanted == t;
      mos_free(t, t->kind->size);
      if (all) continue;
    }
    end(unwanted);
  }
}

void mos_task_own(mos_inst *owner, mos_task *call) {
  if (!call) return;
  if (owner->frame.flags & MOS_FRAME_REMOVED) mos_task_cancel(call);
  else link_first(&owner->tasks, call);
}

uint32_t mos_run_start(mos_run *run) {
  if (run->task) mos_task_cancel(run->task);
  return ++run->starts;
}

void mos_run_go(mos_run *run, uint32_t start, mos_inst *owner, mos_task *call, void *result) {
  // The call may have started the same run again.
  bool replaced = run->starts != start;
  if (!call) {
    if (!run->kind) return;
    if (!replaced) run->kind->told(run, result);
    else if (run->kind->drop_result) run->kind->drop_result(result);
  } else if (replaced || owner->frame.flags & MOS_FRAME_REMOVED) {
    mos_task_cancel(call);
  } else {
    run->task = call;
    call->awaiter = (mos_task *)(void *)run;
    call->flags |= MOS_TASK_RUN;
    link_first(&owner->tasks, call);
  }
}

// Handles -------------------------------------------------------------------------------------------------------------

static size_t aligned(size_t size) { return (size + 7) & ~(size_t)7; }
static void *handle_result(mos_handle h) { return (char *)h + aligned(sizeof *h); }

static void copy_result(mos_handle h, void *out) {
  if (!h->type) return;
  memcpy(out, handle_result(h), h->type->size);
  if (h->type->keep) h->type->keep(out, 1);
}

// A task that awaits a handle is in the list of its awaiter, and through `ready_next` in the list of the handle.
static void handle_wait_cancel(mos_task *t) {
  *t->ready_from = t->ready_next;
  if (t->ready_next) t->ready_next->ready_from = t->ready_from;
}

static void handle_told(mos_run *run, void *result) {
  mos_handle h = (mos_handle)(void *)((char *)run - offsetof(struct mos_handle_data, run));
  h->done = true;
  if (h->type) memcpy(handle_result(h), result, h->type->size);
  while (h->waiting) {
    mos_task *t = h->waiting;
    handle_wait_cancel(t);
    copy_result(h, (char *)t->awaiter + t->place);
    finish(t);
  }
}

mos_handle mos_handle_new(mos_inst *owner, mos_task *call, void *given, const mos_type *type) {
  static const mos_run_kind told = {handle_told, NULL};
  mos_handle h = mos_alloc(aligned(sizeof *h) + (type ? type->size : 0));
  *h = (struct mos_handle_data){1, !call, {NULL, &told, 0}, type, NULL};
  if (call) mos_run_go(&h->run, 0, owner, call, NULL);
  else if (type) memcpy(handle_result(h), given, type->size);
  return h;
}

mos_task *mos_handle_wait(mos_handle h, void *out) {
  static const mos_task_kind kind = {sizeof(mos_task), 0, 0, NULL, handle_wait_cancel, NULL};
  if (h->done) {
    copy_result(h, out);
    return NULL;
  }
  mos_task *t = mos_op_new(&kind), **last = &h->waiting;
  while (*last) last = &(*last)->ready_next;
  *last = t, t->ready_from = last;
  return t;
}

void mos_handle_free(mos_handle h) {
  if (h->run.task) {
    h->run.task->flags &= (uint8_t)~MOS_TASK_RUN;
    h->run.task->awaiter = NULL;
  }
  if (h->done && h->type && h->type->drop) h->type->drop(handle_result(h), 1);
  mos_free(h, aligned(sizeof *h) + (h->type ? h->type->size : 0));
}

// Timers --------------------------------------------------------------------------------------------------------------

typedef struct {
  mos_task task;
  double due;
  uint64_t order;
  uint32_t at; // in the heap
} timer;

static timer **timers;
static uint32_t timer_count, timer_room;
static uint64_t timer_order;

static bool earlier(const timer *a, const timer *b) { return a->due != b->due ? a->due < b->due : a->order < b->order; }

static void place_timer(timer *t, uint32_t at) {
  for (; at && earlier(t, timers[(at - 1) / 2]); at = (at - 1) / 2) (timers[at] = timers[(at - 1) / 2])->at = at;
  for (;;) {
    uint32_t child = 2 * at + 1;
    if (child + 1 < timer_count && earlier(timers[child + 1], timers[child])) child++;
    if (child >= timer_count || !earlier(timers[child], t)) break;
    (timers[at] = timers[child])->at = at;
    at = child;
  }
  timers[at] = t, t->at = at;
}

static void take_timer(mos_task *task) {
  timer *t = (timer *)task, *last = timers[--timer_count];
  if (last != t) place_timer(last, t->at);
  if (timer_count == 0) {
    mos_free(timers, timer_room * sizeof *timers);
    timers = NULL, timer_room = 0;
  }
}

mos_task *mos_sleep(double ms) {
  static const mos_task_kind kind = {sizeof(timer), 0, 0, NULL, take_timer, NULL};
  if (timer_count == timer_room) {
    uint32_t room = timer_room ? timer_room * 2 : 8;
    timers = timers ? mos_realloc(timers, timer_room * sizeof *timers, room * sizeof *timers) : mos_alloc(room * sizeof *timers);
    timer_room = room;
  }
  timer *t = mos_alloc(sizeof *t);
  memset(t, 0, sizeof *t);
  t->task.kind = &kind;
  t->due = mos_time() + (ms > 0 ? ms : 0);
  t->order = timer_order++;
  place_timer(t, timer_count++);
  return &t->task;
}

double mos_wake_at(void) { return timer_count ? timers[0]->due : INFINITY; }

void mos_wake(double now) {
  while (timer_count && timers[0]->due <= now) {
    timer *t = timers[0];
    take_timer(&t->task);
    finish(&t->task);
    mos_settle();
  }
}

// Operations of the library -------------------------------------------------------------------------------------------

mos_task *mos_op_new(const mos_task_kind *kind) {
  mos_task *t = mos_alloc(kind->size);
  memset(t, 0, sizeof *t);
  t->kind = kind;
  return t;
}

void mos_finished(mos_op *op, void *result) {
  if (op->kind->result_size) memcpy(result_of(op), result, op->kind->result_size);
  finish(op);
  mos_settle();
}
