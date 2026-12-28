// Work in the background.
#include "mosaic/work.h"

#include <stdlib.h>
#if defined(MOS_TESTS)
#include "mosaic/test.h"
#endif

bool mos_work_run(mos_task *task) {
  mos_work_task *t = (mos_work_task *)task;
  ((const mos_work_kind *)(const void *)task->kind)->run(t->work, t + 1);
  if (mos_left(t->work)) mos_fn_free(t->work);
  return true;
}
void mos_work_cancel(mos_task *task) {
  mos_fn *work = ((mos_work_task *)task)->work;
  if (mos_left(work)) mos_fn_free(work);
}

static mos_task *start(const mos_work_kind *kind, mos_fn *given, mos_task *until) {
  mos_work_task *t = (mos_work_task *)mos_op_new(&kind->task);
  t->work = given;
  mos_wait_start(&t->task, 1);
  mos_wait_for(&t->task, 0, 0, until);
  return &t->task;
}
// A timer is always a turn of its own, and those that are due at the same time go on in their order.
mos_task *mos_background(const mos_work_kind *kind, mos_fn *given) { return start(kind, given, mos_sleep(0)); }
#if defined(MOS_TESTS)
mos_task *mos_test_work(mos_inst *owner, const mos_work_kind *kind, mos_fn *given) {
  return start(kind, given, mos_test_work_wait(owner));
}
#endif

#if defined(MOS_THREADS)
// On another thread ---------------------------------------------------------------------------------------------------
#include <setjmp.h>

enum { WAITS, HAS_RUN, HAS_STOPPED };
struct mos_apart {
  mos_work work;
  const mos_work_kind *kind;
  mos_fn *fn;
  uint32_t size;      // of this block
  uint8_t state;      // written by the thread, and read here when it has arrived
  bool is_cancelled;  // written here, and read by the thread before it begins
  mos_stop_kept stop;
  mos_strs printed;
  mos_pack lines; // the first is its own, and the others are those of its handles; none if it calls no foreign functions
  double result[]; // aligned for everything
};

static MOS_PER_THREAD mos_apart *now; // what this thread works on

void mos_say(mos_str line) {
  if (now) mos_strs_push(&now->printed, mos_str_keep(line));
  else mos_print(line);
}

static MOS_PER_THREAD struct to_mark {
  const void *block;
  void (*inside)(const void *block);
} *to_mark;
static MOS_PER_THREAD uint32_t mark_count, mark_room;
static mos_pack to_wait; // `lines` of the work that is being started

void mos_mark_all(const void *block, void (*inside)(const void *block)) {
  if (!block || !mos_mark(block) || !inside) return;
  if (mark_count == mark_room) {
    uint32_t room = mark_room ? mark_room * 2 : 64;
    to_mark = to_mark ? mos_realloc(to_mark, mark_room * sizeof *to_mark, room * sizeof *to_mark) : mos_alloc(room * sizeof *to_mark);
    mark_room = room;
  }
  to_mark[mark_count++] = (struct to_mark){block, inside};
}

void mos_mark_calls(void) {
  uint64_t line = mos_foreign_new_line();
  MOS_PACK(&to_wait, line);
}
static void mark_above(const void *block) { // the last owner of a handle also frees those that it keeps
  const struct mos_foreign_data *f = block;
  for (uint32_t i = 0; i < f->above_count; i++) mos_mark_all(f->above[i], mark_above);
}
void mos_mark_foreign(mos_foreign f) {
  if (!f) return;
  mos_foreign_lines(f, &to_wait);
  mos_mark_all(f, mark_above);
}

static void drop_fn(mos_apart *a) {
  if (mos_left(a->fn)) mos_fn_free(a->fn);
}

static void run_apart(mos_work *work) {
  mos_apart *a = (mos_apart *)(void *)work;
  if (__atomic_load_n(&a->is_cancelled, __ATOMIC_RELAXED)) return;
  mos_apart *before = now; // there is one if the system gave no thread and this runs in place
  mos_stop_kept *outer = mos_stop_keeps;
  now = a, mos_stop_keeps = &a->stop;
  if (a->work.line_count) mos_work_line = a->work.lines[0];
  if (setjmp(a->stop.goal) == 0) {
    a->kind->run(a->fn, a->result);
    drop_fn(a);
    a->state = HAS_RUN;
  } else {
    // What it had made stays behind: nobody knows who has it. The program stops too, unless nobody waits any more.
    a->state = HAS_STOPPED;
  }
  now = before, mos_stop_keeps = outer, mos_work_line = 0;
  if (!mos_is_main) mos_thread_ends();
}

static void apart_done(mos_work *work, mos_op *op) {
  mos_apart *a = (mos_apart *)(void *)work;
  if (a->work.line_count) mos_foreign_drop_left();
  if (op) MOS_EACH(mos_str, line, a->printed) mos_print(*line);
  mos_strs_drop(a->printed);
  mos_pack_end(&a->lines);
  if (a->state == WAITS) drop_fn(a);
  if (op && a->state == HAS_STOPPED) mos_stop(a->stop.code, a->stop.message, a->stop.bytes, a->stop.at);
  if (a->state == HAS_STOPPED) free(a->stop.message);
  if (op) mos_finished(op, a->result);
  else if (a->state == HAS_RUN && a->kind->task.drop_result) a->kind->task.drop_result(a->result);
  mos_free(a, a->size);
}

void mos_apart_cancel(mos_task *task) {
  __atomic_store_n(&((mos_apart_task *)task)->apart->is_cancelled, true, __ATOMIC_RELAXED);
  mos_op_dropped(task);
}

mos_task *mos_background_apart(const mos_work_kind *kind, mos_fn *given, void (*mark)(const void *fn)) {
  mos_pack_start(&to_wait);
  if (mark) mark(given);
  while (mark_count) {
    struct to_mark next = to_mark[--mark_count];
    next.inside(next.block);
  }
  uint32_t size = (uint32_t)sizeof(mos_apart) + kind->task.result_size;
  mos_apart *a = mos_alloc(size);
  memset(a, 0, size);
  a->work.run = run_apart, a->work.done = apart_done, a->work.cancel = NULL;
  a->kind = kind, a->fn = given, a->size = size, a->printed = (mos_strs)&mos_no_items;
  a->lines = to_wait;
  if (to_wait.at == to_wait.first) a->lines.at = a->lines.first;
  a->work.lines = (const uint64_t *)(const void *)a->lines.at, a->work.line_count = (uint32_t)(a->lines.count / sizeof(uint64_t));
  mos_apart_task *t = (mos_apart_task *)mos_op_new(&kind->apart);
  t->apart = a;
  // Those with lines run when nobody else has them, and all others when a processor is free.
  if (a->work.line_count) mos_work_start(&t->task, &a->work);
  else mos_background_start(&t->task, &a->work);
  return &t->task;
}
#endif

// `async computed` ----------------------------------------------------------------------------------------------------

static void time_is_over(mos_run *run, void *result) {
  MOS_UNUSED(result);
  mos_late *late = (mos_late *)(void *)run;
  late->is_over = true;
  mos_changed(late->owner, 0, 0);
}
bool mos_may_go_on(mos_late *late, mos_inst *owner, const mos_run *run, double ms) {
  if (!run->task || late->is_over) return false;
  if (!late->run.task) {
    late->owner = owner;
    late->run.told = time_is_over;
#if defined(MOS_TESTS)
    mos_run_go(&late->run, owner, mos_test_wait(owner, ms), NULL);
#else
    mos_run_go(&late->run, owner, mos_sleep(ms), NULL);
#endif
  }
  return true;
}
void mos_is_current(mos_late *late) {
  mos_run_stop(&late->run);
  late->is_over = false;
}
