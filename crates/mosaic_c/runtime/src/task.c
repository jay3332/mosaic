// Tasks, timers, and operations of the library.
#include "mosaic/task.h"

#include <math.h>

#include "mosaic.h"
#include "mosaic/inst.h"
#include "mosaic/work.h"
#if defined(MOS_TESTS)
#include "mosaic/test.h"
#endif

uint32_t mos_task_order;
// Lists ---------------------------------------------------------------------------------------------------------------

static void link_first(mos_task **list, mos_task *t) {
  t->next = *list;
  if (t->next) t->next->from = &t->next;
  t->from = list;
  *list = t;
}
// Among the tasks of an instance, the ones that were started last come first.
static void link_task(mos_inst *owner, mos_task *t) {
  mos_task **at = &owner->tasks;
  while (*at && (int32_t)((*at)->order - t->order) > 0) at = &(*at)->next;
  link_first(at, t);
}
static void unlink_task(mos_task *t) {
  if (!t->from) return;
  *t->from = t->next;
  if (t->next) t->next->from = t->from;
  t->from = NULL, t->next = NULL;
}

typedef struct {
  mos_task *first, **last;
} row_of_tasks;
static row_of_tasks ready = {NULL, &ready.first};

#if defined(MOS_TESTS)
// The body of a test and the calls that it waits for don't go on in a turn, but when the library says so. What a test starts with `spawn` does.
static row_of_tasks outside = {NULL, &outside.first};
static mos_task *body;
static bool body_starts; // or goes on

static bool is_outside(const mos_task *t) {
  while (!(t->flags & MOS_TASK_RUN) && t->awaiter) t = t->awaiter;
  // What it calls runs before the body waits for it.
  return t == body || (body_starts && !(t->flags & MOS_TASK_RUN) && !t->from);
}
static row_of_tasks *row_of(const mos_task *t) { return t->flags & MOS_TASK_OUTSIDE ? &outside : &ready; }
#else
static bool is_outside(const mos_task *t) { return MOS_UNUSED(t), false; }
static row_of_tasks *row_of(const mos_task *t) { return MOS_UNUSED(t), &ready; }
#endif

static void make_ready(mos_task *t) {
  if (is_outside(t)) t->flags |= MOS_TASK_OUTSIDE;
  row_of_tasks *row = row_of(t);
  t->flags |= MOS_TASK_READY;
  t->ready_next = NULL;
  t->ready_from = row->last;
  *row->last = t;
  row->last = &t->ready_next;
}
static void unready(mos_task *t) {
  if (!(t->flags & MOS_TASK_READY)) return;
  *t->ready_from = t->ready_next;
  if (t->ready_next) t->ready_next->ready_from = t->ready_from;
  else row_of(t)->last = t->ready_from;
  t->flags &= (uint8_t)~(MOS_TASK_READY | MOS_TASK_OUTSIDE);
}
bool mos_tasks_ready(void) { return ready.first != NULL; }

// Waiting -------------------------------------------------------------------------------------------------------------

mos_task *mos_task_wait(mos_task *frame) {
  mos_task *t = memcpy(mos_alloc(frame->kind->size), frame, frame->kind->size);
  t->awaiter = NULL, t->next = NULL, t->from = NULL;
  if (t->calls) t->calls->from = &t->calls;
  for (mos_task *c = t->calls; c; c = c->next) c->awaiter = t;
  return t;
}

void mos_wait_link(mos_task *task, uint32_t which, size_t place, mos_task *call) {
  unlink_task(call);
  call->awaiter = task;
  call->which = UINT32_C(1) << which;
  call->place = (uint32_t)place;
  link_first(&task->calls, call);
  task->got &= ~call->which; // in a loop, it was there before
  task->waiting++;
}
void mos_wait_inside(mos_task *task, uint32_t state) { mos_wait_rest(task, state, 0); }
void mos_wait_rest(mos_task *task, uint32_t state, uint32_t bits) {
  task->state = (uint16_t)state;
  task->waiting = 0;
  for (mos_task *c = task->calls; c; c = c->next) {
    if (c->which & bits) task->waiting++, c->flags &= (uint8_t)~MOS_TASK_ASIDE;
    else c->flags |= MOS_TASK_ASIDE;
  }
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
    if (run->told) run->told(run, result_of(t));
  } else if (awaiter) {
    if (kind->result_size) memcpy((char *)awaiter + t->place, result_of(t), kind->result_size);
    awaiter->got |= t->which;
    if (awaiter->flags & MOS_TASK_FIRST) {
      // What the others do at their end could cancel `awaiter`, so they are no longer in its list.
      mos_task *others = awaiter->calls;
      if (others) others->from = &others;
      awaiter->calls = NULL, awaiter->waiting = 0;
      make_ready(awaiter);
      while (others) mos_task_cancel(others);
    } else if (!(t->flags & MOS_TASK_ASIDE) && --awaiter->waiting == 0) make_ready(awaiter);
  } else {
    drop_result(t);
  }
  mos_free(t, kind->size);
}

void mos_task_cancel(mos_task *task) {
  if (task->flags & MOS_TASK_RUN) ((mos_run *)(void *)task->awaiter)->task = NULL;
  // From the inside out. Calls can be deeper than the stack allows, because each level can have started in a turn of its own.
  for (mos_task *t = task, *awaiter = NULL; t; t = awaiter) {
    while (t->calls) t = t->calls;
    awaiter = t == task ? NULL : t->awaiter;
    unlink_task(t);
    unready(t);
    if (t->kind->cancel) t->kind->cancel(t);
    mos_free(t, t->kind->size);
  }
}

void mos_tasks_run(void) {
  do {
    while (ready.first) {
      mos_task *t = ready.first;
      unready(t);
      if (t->kind->run(t)) finish(t);
    }
  } while (mos_let_go());
}

// Waits until a function gives `true`. It is in the list of its awaiter, and through `ready_next` in `held`.
typedef struct {
  mos_task task;
  const mos_work_kind *kind;
  mos_fn *holds;
} until_wait;
static row_of_tasks held = {NULL, &held.first};

static void until_cancel(mos_task *t) {
  *t->ready_from = t->ready_next;
  if (t->ready_next) t->ready_next->ready_from = t->ready_from;
  else held.last = t->ready_from;
  mos_fn *holds = ((until_wait *)t)->holds;
  if (mos_left(holds)) mos_fn_free(holds);
}

mos_task *mos_until(const mos_work_kind *kind, mos_fn *given) {
  static const mos_task_kind own = {sizeof(until_wait), 0, 0, NULL, until_cancel, NULL};
  mos_task *t = mos_op_new(&own);
  ((until_wait *)t)->kind = kind, ((until_wait *)t)->holds = given;
  t->ready_from = held.last;
  *held.last = t;
  held.last = &t->ready_next;
  return t;
}

enum { MOST_LET_GO = 10000 }; // in one turn

// The task that has waited longest of those whose function gives `true` now: of the program, or of the code of a test, which isn't asked in a turn,
// because what it waits for can be about views.
static mos_task *next_to_go(bool of_test) {
  for (mos_task *t = held.first; t; t = t->ready_next) {
    if (is_outside(t) != of_test) continue;
    bool holds = false;
    ((until_wait *)t)->kind->run(((until_wait *)t)->holds, &holds);
    if (holds) return t;
  }
  return NULL;
}

bool mos_let_go(void) {
  static uint32_t turn, count;
  mos_task *t = next_to_go(false);
  if (!t) return false;
  if (turn != mos_turn) turn = mos_turn, count = 0;
  if (count++ == MOST_LET_GO) mos_stop_text("turn.endless", "tasks that wait with `until` let each other go on, again and again", 0);
  until_cancel(t);
  finish(t);
  return true;
}

#if defined(MOS_TESTS)
bool mos_test_may_go(void) { return next_to_go(false); }
bool mos_test_let_go(void) {
  mos_task *t = next_to_go(true);
  if (!t) return false;
  until_cancel(t);
  finish(t);
  return true;
}
void mos_test_start(mos_task *(*run)(void)) {
  body_starts = true;
  body = run();
  body_starts = false;
}
bool mos_test_is_over(void) { return !body; }
bool mos_test_go_on(void) {
  mos_task *t = outside.first;
  if (!t) return false;
  unready(t);
  body_starts = true;
  bool over = t->kind->run(t);
  body_starts = false;
  if (!over) return true;
  if (t == body) body = NULL;
  finish(t);
  return true;
}
#endif

mos_task *mos_task_of(mos_inst *owner, mos_task *call) {
  if (!call) return call;
  if (owner->frame.flags & MOS_FRAME_REMOVED) call->flags |= MOS_TASK_LATE;
  else link_task(owner, call);
  return call;
}

void mos_task_own(mos_inst *owner, mos_task *call) {
  if (!call || call->from) return; // mos_task_of has done it
  if ((owner->frame.flags & MOS_FRAME_REMOVED) || (call->flags & MOS_TASK_LATE)) mos_task_cancel(call);
  else link_task(owner, call);
}

void mos_run_stop(mos_run *run) {
  if (run->task) mos_task_cancel(run->task);
}

static void run_task(mos_run *run, mos_inst *owner, mos_task *call) {
  mos_task_own(owner, call);
  run->task = call;
  call->awaiter = (mos_task *)(void *)run;
  call->flags |= MOS_TASK_RUN;
}
void mos_run_go(mos_run *run, mos_inst *owner, mos_task *call, void *result) {
  if (!call) {
    if (run->told) run->told(run, result);
    return;
  }
  unlink_task(call); // `owner` waits for it
  if (owner->frame.flags & MOS_FRAME_REMOVED) mos_task_cancel(call);
  else call->flags &= (uint8_t)~MOS_TASK_LATE, run_task(run, owner, call);
}

// Handles -------------------------------------------------------------------------------------------------------------

static size_t aligned(size_t size) { return (size + 7) & ~(size_t)7; }
static void *handle_result(mos_handle h) { return (char *)h + aligned(sizeof *h); }

static void copy_result(mos_handle h, void *out) {
  if (!h->type) return;
  memcpy(out, handle_result(h), h->type->size);
  if (h->type->keep) h->type->keep(out, 1);
}

// Waits for a handle, which it keeps. It is in the list of its awaiter, and through `ready_next` in the list of the handle.
typedef struct {
  mos_task task;
  mos_handle handle;
} handle_wait;

static void handle_wait_cancel(mos_task *t) {
  *t->ready_from = t->ready_next;
  if (t->ready_next) t->ready_next->ready_from = t->ready_from;
  mos_handle_drop(((handle_wait *)t)->handle);
}

static void handle_told(mos_run *run, void *result) {
  mos_handle h = (mos_handle)(void *)((char *)run - offsetof(struct mos_handle_data, run));
  h->done = true;
  if (h->type) memcpy(handle_result(h), result, h->type->size);
  mos_keep(h);
  while (h->waiting) {
    mos_task *t = h->waiting;
    if (h->type) copy_result(h, (char *)t->awaiter + t->place);
    handle_wait_cancel(t);
    finish(t);
  }
  mos_handle_drop(h);
}

mos_handle mos_handle_new(mos_inst *owner, mos_task *call, void *given, const mos_type *type) {
  mos_handle h = mos_alloc(aligned(sizeof *h) + (type ? type->size : 0));
  *h = (struct mos_handle_data){1, !call, {NULL, handle_told}, type, NULL};
  if (call && ((owner->frame.flags & MOS_FRAME_REMOVED && !call->from) || call->flags & MOS_TASK_LATE)) mos_task_cancel(call);
  else if (call) run_task(&h->run, owner, call);
  else if (type) memcpy(handle_result(h), given, type->size);
  return h;
}

mos_task *mos_handle_wait(mos_handle h, void *out) {
  static const mos_task_kind kind = {sizeof(handle_wait), 0, 0, NULL, handle_wait_cancel, NULL};
  if (h->done) {
    copy_result(h, out);
    return NULL;
  }
  mos_task *t = mos_op_new(&kind), **last = &h->waiting;
  while (*last) last = &(*last)->ready_next;
  *last = t, t->ready_from = last;
  ((handle_wait *)t)->handle = mos_handle_keep(h);
  return t;
}

static void free_result(void *block, const void *how) {
  const mos_type *type = how;
  type->drop(handle_result(block), 1);
  mos_free(block, aligned(sizeof(struct mos_handle_data)) + type->size);
}
void mos_handle_free(mos_handle h) {
  if (h->run.task) {
    h->run.task->flags &= (uint8_t)~MOS_TASK_RUN;
    h->run.task->awaiter = NULL;
  }
  if (h->done && h->type && h->type->drop) mos_free_deep(h, h->type, free_result);
  else mos_free(h, aligned(sizeof *h) + (h->type ? h->type->size : 0));
}

// Many calls ----------------------------------------------------------------------------------------------------------

typedef struct {
  mos_task task;
  const mos_map_kind *kind;
  mos_list *items, *results;
  mos_fn *change;
  uint8_t *done; // for each item
  uint32_t next;
  mos_task_kind each; // of the tasks that take one item after the other
} many;
typedef struct {
  mos_task task;
  many *of;
  uint32_t index;
} one; // the result of the call follows

static size_t item_place(uint32_t index, uint32_t size) {
  return sizeof(mos_list) + (size_t)index * size;
}
static void *one_result(one *t) { return (char *)t + aligned(sizeof *t); }

static bool one_run(mos_task *task) {
  one *t = (one *)task;
  many *m = t->of;
  uint32_t size = m->kind->result->size;
  if (task->state) goto finished;
  while (m->next < m->items->count) {
    t->index = m->next++;
    mos_wait_start(task, 1);
    const char *item = (const char *)m->items + item_place(t->index, m->kind->item->size);
    mos_wait_for(task, 0, aligned(sizeof *t), m->kind->call(m->change, item, one_result(t)));
    if (task->waiting) return false;
  finished:
    memcpy((char *)m->results + item_place(t->index, size), one_result(t), size);
    m->done[t->index] = 1;
  }
  return true;
}
static void one_cancel(mos_task *task) {
  one *t = (one *)task;
  if (task->got && t->of->kind->result->drop) t->of->kind->result->drop(one_result(t), 1);
}

static void many_done(many *m) {
  mos_free(m->done, m->items->count);
  if (mos_left(m->items)) mos_list_free(m->items, m->kind->item);
  if (mos_left(m->change)) mos_fn_free(m->change);
}
static bool many_run(mos_task *task) {
  many *m = (many *)task;
  m->results->count = m->items->count;
  many_done(m);
  return true;
}
static void many_cancel(mos_task *task) {
  many *m = (many *)task;
  const mos_type *type = m->kind->result;
  for (uint32_t i = 0; type->drop && i < m->items->count; i++)
    if (m->done[i]) type->drop((char *)m->results + item_place(i, type->size), 1);
  mos_list_free(m->results, type);
  many_done(m);
}
static void many_dropped(void *result) {
  many *m = (many *)(void *)((char *)result - offsetof(many, results));
  if (mos_left(m->results)) mos_list_free(m->results, m->kind->result);
}

mos_task *mos_map_async(const mos_map_kind *kind, mos_list *items, mos_fn *change, int32_t at_once, void *out) {
  static const mos_task_kind many_kind = {sizeof(many), offsetof(many, results), sizeof(mos_list *), many_run, many_cancel, many_dropped};
  uint32_t count = items->count, tasks = at_once < 1 ? 1 : (uint32_t)at_once;
  if (count == 0) {
    if (mos_left(items)) mos_list_free(items, kind->item);
    if (mos_left(change)) mos_fn_free(change);
    mos_list *none = mos_list_new(0, kind->result->size);
    memcpy(out, &none, sizeof none);
    return NULL;
  }
  many *m = (many *)mos_op_new(&many_kind);
  m->kind = kind, m->items = items, m->change = change, m->next = 0;
  m->results = mos_list_new(count, kind->result->size);
  m->done = memset(mos_alloc(count), 0, count);
  m->each = (mos_task_kind){(uint32_t)(aligned(sizeof(one)) + kind->result->size), 0, 0, one_run, one_cancel, NULL};
  mos_wait_start(&m->task, 1);
  for (; tasks > 0 && m->next < count; tasks--) {
    one *t = (one *)mos_op_new(&m->each);
    t->of = m;
    if (one_run(&t->task)) mos_free(t, m->each.size);
    else mos_wait_for(&m->task, 0, 0, &t->task);
  }
  if (m->task.waiting) return &m->task;
  many_run(&m->task);
  memcpy(out, &m->results, sizeof m->results);
  mos_free(m, sizeof *m);
  return NULL;
}

// The first of several ------------------------------------------------------------------------------------------------

typedef struct {
  mos_task task;
  const mos_first_kind *kind;
  mos_list *works;
  mos_task_kind own; // with the size of the result, which follows
} race;

static void *race_result(race *r) { return (char *)r + aligned(sizeof *r); }
static void race_dropped(void *result) {
  const mos_type *type = ((race *)(void *)((char *)result - aligned(sizeof(race))))->kind->result;
  if (type && type->drop) type->drop(result, 1);
}
static bool race_run(mos_task *task) {
  race *r = (race *)task;
  if (mos_left(r->works)) mos_list_free(r->works, r->kind->work);
  return true;
}
static void race_cancel(mos_task *task) {
  if (task->got) race_dropped(race_result((race *)task));
  race_run(task);
}

mos_task *mos_first(const mos_first_kind *kind, mos_list *works, void *out) {
  uint32_t size = kind->result ? kind->result->size : 0, place = (uint32_t)aligned(sizeof(race));
  mos_task_kind own = {place + size, place, size, race_run, race_cancel, race_dropped};
  race *r = (race *)mos_op_new(&own);
  r->own = own, r->task.kind = &r->own;
  r->kind = kind, r->works = works;
  r->task.flags = MOS_TASK_FIRST;
  mos_wait_start(&r->task, 1);
  for (uint32_t i = 0; i < works->count; i++) {
    mos_fn *work = *(mos_fn **)(void *)((char *)works + item_place(i, sizeof(mos_fn *)));
    mos_task *call = kind->call(work, race_result(r));
    if (call) {
      mos_wait_link(&r->task, 0, place, call);
      continue;
    }
    while (r->task.calls) mos_task_cancel(r->task.calls);
    race_run(&r->task);
    if (size) memcpy(out, race_result(r), size);
    mos_free(r, own.size);
    return NULL;
  }
  return &r->task;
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
  t->task.order = ++mos_task_order;
  t->due = mos_time() + (ms > 0 ? ms : 0);
  t->order = timer_order++;
  place_timer(t, timer_count++);
  return &t->task;
}

double mos_wake_at(void) { return timer_count ? timers[0]->due : INFINITY; }

void mos_wake(double now) {
  // Timers that these turns start wait for the next call, so that the library can handle input and paint before.
  uint64_t before = timer_order;
  while (timer_count && timers[0]->due <= now && timers[0]->order < before) {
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
  t->order = ++mos_task_order;
  return t;
}

void mos_finished(mos_op *op, void *result) {
#if defined(MOS_COUNT_BLOCKS)
  if (!op->from) mos_stop_text("runtime.turn", "an operation finished in the call that started it", 0);
#endif
  if (op->kind->result_size) memcpy(result_of(op), result, op->kind->result_size);
  finish(op);
  mos_settle();
}
