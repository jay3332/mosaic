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

static MOS_PER_THREAD mos_strs *prints; // of the work or piece that this thread does

void mos_say(mos_str line) {
  if (prints) mos_strs_push(prints, mos_str_keep(line));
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

static void mark_rest(void) {
  while (mark_count) {
    struct to_mark next = to_mark[--mark_count];
    next.inside(next.block);
  }
}

static void drop_fn(mos_apart *a) {
  if (mos_left(a->fn)) mos_fn_free(a->fn);
}

static void run_apart(mos_work *work) {
  mos_apart *a = (mos_apart *)(void *)work;
  if (__atomic_load_n(&a->is_cancelled, __ATOMIC_RELAXED)) return;
  mos_strs *before = prints; // there is one if the system gave no thread and this runs in place
  mos_stop_kept *outer = mos_stop_keeps;
  prints = &a->printed, mos_stop_keeps = &a->stop;
  if (a->work.line_count) mos_work_line = a->work.lines[0];
  if (setjmp(a->stop.goal) == 0) {
    a->kind->run(a->fn, a->result);
    drop_fn(a);
    a->state = HAS_RUN;
  } else {
    // What it had made stays behind: nobody knows who has it. The program stops too, unless nobody waits any more.
    a->state = HAS_STOPPED;
  }
  prints = before, mos_stop_keeps = outer, mos_work_line = 0;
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
  mark_rest();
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

// Pieces -------------------------------------------------------------------------------------------------------------

// How long a piece should take, in ns. Before that, nothing is cut. Tests can cut everything.
#if defined(MOS_CUT_ALL)
enum { PIECE = 0 };
#else
enum { PIECE = 1000 * 1000 };
#endif
enum { MOST_PIECES = 4096 };

typedef struct part {
  mos_list *made;
  mos_strs printed;
  const char *code; // of its stop
  char *message;
  size_t bytes;
  mos_at at;
} part;
typedef struct split {
  mos_help help;
  mos_pieces *of;
  mos_fn *fn;
  int64_t first, last;
  uint64_t time; // that all pieces took together
  uint32_t size, count; // of a piece, and how many there are
  uint32_t next;        // the piece that nobody has begun yet
  uint32_t stopped;     // the first one that has stopped, or `count`. Those behind it needn't run
  part *parts;
} split;

bool mos_may_split(mos_pieces *p, int64_t count) {
  if (!prints || count < 2) return false;
  uint32_t skip = __atomic_load_n(&p->skip, __ATOMIC_RELAXED);
  if (skip) __atomic_store_n(&p->skip, skip - 1, __ATOMIC_RELAXED);
  return !skip;
}
// Remembers how long `count` items took.
static void learn(mos_pieces *p, uint64_t time, int64_t count) {
  uint64_t each = time / (uint64_t)count + 1;
  __atomic_store_n(&p->each, each > UINT32_MAX ? UINT32_MAX : (uint32_t)each, __ATOMIC_RELAXED);
  if (time < PIECE / 16) __atomic_store_n(&p->skip, 63, __ATOMIC_RELAXED);
}

// Not inline: nothing that a stop could spoil stays in registers.
static __attribute__((noinline)) void do_piece(split *s, uint32_t n) {
  part *p = &s->parts[n];
  mos_strs *before = prints;
  mos_stop_kept kept, *outer = mos_stop_keeps;
  jmp_buf *trying = mos_trying; // of the thread that began this, which has to come back to its own function
  uint64_t start = mos_help_time();
  prints = &p->printed, mos_stop_keeps = &kept, mos_trying = NULL;
  if (setjmp(kept.goal) == 0) {
    int64_t first = s->first + (int64_t)n * s->size, last = first + s->size - 1;
    p->made = s->of->call(s->fn, (int32_t)first, (int32_t)(last < s->last ? last : s->last));
  } else {
    p->code = kept.code, p->message = kept.message, p->bytes = kept.bytes, p->at = kept.at;
    uint32_t known = __atomic_load_n(&s->stopped, __ATOMIC_RELAXED);
    while (n < known && !__atomic_compare_exchange_n(&s->stopped, &known, n, true, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {}
  }
  prints = before, mos_stop_keeps = outer, mos_trying = trying;
  __atomic_fetch_add(&s->time, mos_help_time() - start, __ATOMIC_RELAXED);
}
// False when it goes for somebody else.
static bool do_pieces(split *s, bool is_help) {
  for (;;) {
    if (is_help && !mos_help_stays()) return false;
    uint32_t n = __atomic_fetch_add(&s->next, 1, __ATOMIC_RELAXED);
    if (n >= __atomic_load_n(&s->stopped, __ATOMIC_RELAXED)) return true; // each before the first stop has been begun
    do_piece(s, n);
  }
}
static bool help_with_pieces(mos_help *help) {
  bool is_done = do_pieces((split *)(void *)help, true);
  mos_thread_ends();
  return is_done;
}

// Says what the pieces before a stop have said, and stops.
static MOS_COLD void stop_as(split *s) {
  const mos_type *type = s->of->type;
  part stop = s->parts[s->stopped];
  for (uint32_t n = 0; n < s->count; n++) {
    part *p = &s->parts[n];
    if (n <= s->stopped) MOS_EACH(mos_str, line, p->printed) mos_say(*line);
    mos_strs_drop(p->printed);
    if (p->made && mos_left(p->made)) mos_list_free(p->made, type);
    if (n != s->stopped) free(p->message);
  }
  mos_free(s->parts, s->count * sizeof *s->parts);
  if (mos_left(s->fn)) mos_fn_free(s->fn);
  if (!mos_trying && mos_stop_keeps) {
    mos_stop_kept *kept = mos_stop_keeps;
    kept->code = stop.code, kept->message = stop.message, kept->bytes = stop.bytes, kept->at = stop.at;
    longjmp(kept->goal, 1);
  }
  if (mos_trying) free(stop.message); // nobody reads it
  mos_stop(stop.code, stop.message, stop.bytes, stop.at);
}

mos_list *mos_in_pieces(mos_pieces *p, int64_t first, int64_t last, mos_fn *given) {
  const mos_type *type = p->type;
  mos_list *made = (mos_list *)(uintptr_t)&mos_no_items;
  uint64_t each = __atomic_load_n(&p->each, __ATOMIC_RELAXED);
  // Here at first, twice as many each time, until it is known how long they take.
  if (!each || (each - 1) * (uint64_t)(last - first + 1) <= 4 * (uint64_t)PIECE) {
    uint64_t start = mos_help_time(), time = 0;
    int64_t from = first, step = 1;
    while (first <= last && (first == from || time < PIECE)) {
      int64_t end = last - first < step ? last : first + step - 1;
      mos_list *more = p->call(given, (int32_t)first, (int32_t)end);
      made = mos_list_concat(made, more, type);
      if (mos_left(more)) mos_list_free(more, type);
      first = end + 1, step *= 2;
      time = mos_help_time() - start;
    }
    learn(p, time, first - from);
    each = time / (uint64_t)(first - from) + 1;
  }
  if (first > last) {
    if (mos_left(given)) mos_fn_free(given);
    return made;
  }
  uint64_t left = (uint64_t)(last - first) + 1, size = PIECE / each + 1;
  if (size < left / MOST_PIECES + 1) size = left / MOST_PIECES + 1;
  split s = {.help = {help_with_pieces}, .of = p, .fn = given, .first = first, .last = last};
  s.size = (uint32_t)(size < left ? size : left);
  s.count = s.stopped = (uint32_t)((left + s.size - 1) / s.size);
  s.parts = mos_alloc(s.count * sizeof *s.parts);
  for (uint32_t n = 0; n < s.count; n++) s.parts[n] = (part){.printed = (mos_strs)&mos_no_items};
  if (s.count > 1) {
    if (p->mark) p->mark(given), mark_rest();
    // This thread may end soon.
    if (to_mark) mos_free(to_mark, mark_room * sizeof *to_mark), to_mark = NULL, mark_room = 0;
    mos_help_start(&s.help, s.count - 1);
  }
  do_pieces(&s, false);
  if (s.count > 1) mos_help_end(&s.help);
  if (s.stopped < s.count) {
    if (mos_left(made)) mos_list_free(made, type);
    stop_as(&s);
  }
  learn(p, s.time, (int64_t)left);
  if (mos_left(given)) mos_fn_free(given);
  mos_list **lists = mos_alloc((s.count + 1) * sizeof *lists);
  lists[0] = made;
  for (uint32_t n = 0; n < s.count; n++) {
    part *one = &s.parts[n];
    lists[n + 1] = one->made;
    MOS_EACH(mos_str, line, one->printed) mos_say(*line);
    mos_strs_drop(one->printed);
  }
  mos_list *all = mos_list_join(lists, s.count + 1, type);
  mos_free(lists, (s.count + 1) * sizeof *lists);
  mos_free(s.parts, s.count * sizeof *s.parts);
  return all;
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
