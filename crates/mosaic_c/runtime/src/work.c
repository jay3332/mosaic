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

// While a thread works for one, the window can tell it that nobody waits any more.
typedef struct looker {
  const char **end; // its `mos_stack_end`
  const char *before;
  struct looker *next;
} looker;

enum { WAITS, HAS_RUN, HAS_STOPPED, WAS_LEFT };
struct mos_apart {
  mos_work work;
  const mos_work_kind *kind;
  mos_fn *fn;
  uint32_t size;      // of this block
  uint8_t state;      // written by the thread, and read here when it has arrived
  bool is_cancelled;  // written here
  bool is_busy;       // the lock of the next one
  looker *lookers;
  mos_own *own;       // what it has made, until that is kept or dropped
  mos_stop_kept stop;
  mos_strs printed;
  mos_pack lines; // the first is its own, and the others are those of its handles; none if it calls no foreign functions
  double result[]; // aligned for everything
};

static MOS_PER_THREAD mos_strs *prints; // of the work or piece that this thread does
static MOS_PER_THREAD mos_apart *doing;  // the work, also of a piece

void mos_say(mos_str line) {
  if (prints) mos_strs_push(prints, mos_str_keep(line));
  else mos_print(line);
}

bool mos_is_apart(void) { return prints; }

MOS_PER_THREAD mos_holds *mos_on_card;
// A work is over. What one had that was left goes with everything else that it has made.
static void end_holds(mos_holds *holds, bool was_left) {
  for (uint32_t i = 0; i < holds->count; i++) {
    mos_held *held = &holds->at[i];
    holds->forget(held->id);
    if (!was_left && mos_left(held->list)) mos_free(held->list, held->size);
  }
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

bool mos_mark_fn(const void *fn) {
  const mos_fn *f = fn;
  if (mos_owners(f) == MOS_STATIC) return true; // it has no captures
  if (!f->kind || !f->kind->mark || !f->kind->mark(f)) return false;
  mos_mark(f);
  return true;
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

static void lock_lookers(mos_apart *a) {
  while (__atomic_test_and_set(&a->is_busy, __ATOMIC_ACQUIRE)) {} // for a few instructions
}
static void leave_lookers(mos_apart *a) { __atomic_clear(&a->is_busy, __ATOMIC_RELEASE); }
static void look_out(mos_apart *a, looker *me) {
  *me = (looker){&mos_stack_end, mos_stack_end, NULL};
  lock_lookers(a);
  me->next = a->lookers, a->lookers = me;
  if (a->is_cancelled) mos_stack_ends(MOS_ALL_STACK);
  leave_lookers(a);
}
static void look_away(mos_apart *a, looker *me) {
  lock_lookers(a);
  looker **at = &a->lookers;
  while (*at != me) at = &(*at)->next;
  *at = me->next;
  leave_lookers(a);
  mos_stack_ends(me->before); // from here on nobody else writes it
}

// Takes back everything that it has done: for one that was left, or that stopped when nobody waited any more.
static void undo(mos_apart *a) {
  if (a->work.line_count) mos_foreign_leave(a->work.lines[0]);
  a->printed = (mos_strs)&mos_no_items;
  mos_own_drop(a->own);
}

// Not inline: nothing that a stop could spoil stays in registers.
static __attribute__((noinline)) void do_work(mos_apart *a) {
  if (setjmp(a->stop.goal) == 0) {
    a->kind->run(a->fn, a->result);
    a->state = HAS_RUN;
  } else {
    a->state = a->stop.is_left ? WAS_LEFT : HAS_STOPPED;
  }
}
static void run_apart(mos_work *work) {
  mos_apart *a = (mos_apart *)(void *)work;
  if (__atomic_load_n(&a->is_cancelled, __ATOMIC_RELAXED)) return;
  mos_strs *before = prints; // there is one if the system gave no thread and this runs in place
  mos_stop_kept *outer = mos_stop_keeps;
  jmp_buf *trying = mos_trying;
  mos_apart *around = doing;
  mos_holds holds, *held = mos_on_card;
  looker me;
  holds.count = 0, holds.size = 0, holds.wasted[0] = holds.wasted[1] = 0, holds.forget = NULL;
  prints = &a->printed, mos_stop_keeps = &a->stop, mos_trying = NULL, doing = a, mos_on_card = &holds;
  if (a->work.line_count) mos_work_line = a->work.lines[0];
  a->own = mos_own_begin(NULL);
  look_out(a, &me);
  do_work(a);
  look_away(a, &me);
  end_holds(&holds, a->state == WAS_LEFT);
  mos_own_rest();
  if (a->state == HAS_RUN) mos_own_keep(a->own);
  else if (a->state == WAS_LEFT) undo(a);
  // One that has stopped goes on here only if the program doesn't: that is known when it arrives.
  if (a->state != HAS_STOPPED) drop_fn(a);
  prints = before, mos_stop_keeps = outer, mos_trying = trying, doing = around, mos_on_card = held, mos_work_line = 0;
  if (!mos_is_main) mos_thread_ends();
}

static void apart_done(mos_work *work, mos_op *op) {
  mos_apart *a = (mos_apart *)(void *)work;
  if (a->work.line_count) mos_foreign_drop_left();
  if (a->state == HAS_STOPPED) {
    if (op) mos_own_keep(a->own);
    else undo(a), drop_fn(a);
  }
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
  mos_apart *a = ((mos_apart_task *)task)->apart;
  lock_lookers(a);
  __atomic_store_n(&a->is_cancelled, true, __ATOMIC_RELAXED);
  for (looker *one = a->lookers; one; one = one->next) __atomic_store_n(one->end, MOS_ALL_STACK, __ATOMIC_RELAXED);
  leave_lookers(a);
  mos_op_dropped(task);
}

mos_task *mos_background_apart(const mos_work_kind *kind, mos_fn *given, bool (*mark)(const void *fn)) {
  mos_pack_start(&to_wait);
  if (mark) mark(given);
  mos_mark(given); // so that the work counts its owners like those of everything else that it gets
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
  void (*work)(struct split *s, uint32_t n); // does the piece `n`
  mos_pieces *of;
  mos_fn *fn;
  int64_t first, last;
  uint64_t time; // that all pieces took together
  uint32_t size, count; // of a piece, and how many there are
  uint32_t next;        // the piece that nobody has begun yet
  uint32_t stopped;     // the first one that has stopped, or `count`. Those behind it needn't run
  part *parts;
  mos_apart *apart; // the work that it belongs to
  mos_own *own;     // of the thread that began it
  mos_own *helped;  // of all threads that have ended
  bool is_left;     // nobody waits for the work any more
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
  mos_holds *held = mos_on_card;
  uint64_t start = mos_help_time();
  prints = &p->printed, mos_stop_keeps = &kept, mos_trying = NULL, mos_on_card = NULL, kept.is_left = false;
  if (setjmp(kept.goal) == 0) {
    s->work(s, n);
  } else if (kept.is_left) {
    __atomic_store_n(&s->is_left, true, __ATOMIC_RELAXED);
    __atomic_store_n(&s->stopped, 0, __ATOMIC_RELAXED); // no other one has to begin
  } else {
    p->code = kept.code, p->message = kept.message, p->bytes = kept.bytes, p->at = kept.at;
    uint32_t known = __atomic_load_n(&s->stopped, __ATOMIC_RELAXED);
    while (n < known && !__atomic_compare_exchange_n(&s->stopped, &known, n, true, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {}
  }
  prints = before, mos_stop_keeps = outer, mos_trying = trying, mos_on_card = held;
  __atomic_fetch_add(&s->time, mos_help_time() - start, __ATOMIC_RELAXED);
}
static void loop_piece(split *s, uint32_t n) {
  int64_t first = s->first + (int64_t)n * s->size, last = first + s->size - 1;
  s->parts[n].made = s->of->call(s->fn, (int32_t)first, (int32_t)(last < s->last ? last : s->last));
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
// Does pieces with an `mos_own` for that time, also on the thread that began: what is marked for the helpers is lent to it, too.
static bool work_together(split *s, bool is_help) {
  mos_own *own = mos_own_begin(s->own);
  bool is_done = do_pieces(s, is_help);
  mos_own_rest();
  mos_own_helped(own, &s->helped);
  return is_done;
}
static bool help_with_pieces(mos_help *help) {
  split *s = (split *)(void *)help;
  mos_apart *before = doing;
  looker me;
  doing = s->apart;
  look_out(doing, &me);
  bool is_done = work_together(s, true);
  look_away(doing, &me);
  doing = before;
  mos_thread_ends();
  return is_done;
}

// Marks what was put aside, and gives back what that took, because this thread may end soon.
static void mark_all(void) {
  mark_rest();
  if (to_mark) mos_free(to_mark, mark_room * sizeof *to_mark), to_mark = NULL, mark_room = 0;
}
// Does all `count` pieces, on several threads if there are some. Between marking what they get and `mos_own_unmark`, only this may run code of the program.
static void run_split(split *s, uint32_t count) {
  s->apart = doing, s->own = mos_mine, s->helped = NULL;
  s->help.run = help_with_pieces;
  s->count = s->stopped = count, s->next = 0;
  s->parts = mos_alloc(count * sizeof *s->parts);
  for (uint32_t n = 0; n < count; n++) s->parts[n] = (part){.printed = (mos_strs)&mos_no_items};
  if (count > 1) mos_help_start(&s->help, count - 1);
  work_together(s, false);
  if (count > 1) mos_help_end(&s->help);
  mos_own_join(&s->helped);
  if (!s->is_left) return;
  for (uint32_t n = 0; n < count; n++) free(s->parts[n].message);
  mos_leave();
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
  if (s->fn && mos_left(s->fn)) mos_fn_free(s->fn);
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
  split s = {.work = loop_piece, .of = p, .fn = given, .first = first, .last = last};
  bool can = !p->mark || p->mark(given); // not if a function value among the captures can't
  mark_all();
  s.size = (uint32_t)(can && size < left ? size : left);
  run_split(&s, (uint32_t)((left + s.size - 1) / s.size));
  mos_own_unmark();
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

// Kernels: what they make is in its place already, so nothing has to be put together. Pieces begin where a line of the memory does, more or less, and
// have whole lanes.
#if defined(MOS_CUT_ALL)
enum { FEWEST = 1 };
#else
enum { FEWEST = 64 };
#endif
typedef struct run {
  split all;
  mos_run_part *part;
  const void *cx;
} run;
static void run_piece(split *of, uint32_t n) {
  run *r = (run *)(void *)of;
  uint32_t from = (uint32_t)of->first + n * of->size, left = (uint32_t)of->last - from + 1;
  MOS_LOOK();
  r->part(r->cx, from, left < of->size ? left : of->size);
}
void mos_run_apart(mos_pieces *p, mos_run_part *part, const void *cx, uint32_t count) {
  if (!prints || count <= FEWEST) {
    part(cx, 0, count);
    return;
  }
  uint32_t from = 0, step = FEWEST;
  uint64_t each = __atomic_load_n(&p->each, __ATOMIC_RELAXED);
  // As in `mos_in_pieces`.
  if (!each || (each - 1) * count <= 4 * (uint64_t)PIECE) {
    uint64_t start = mos_help_time(), time = 0;
    while (from < count && (!from || time < PIECE)) {
      MOS_LOOK();
      uint32_t now = count - from < step ? count - from : step;
      part(cx, from, now);
      from += now, step *= 2;
      time = mos_help_time() - start;
    }
    learn(p, time, from);
    each = time / from + 1;
    if (from == count) return;
  }
  uint32_t left = count - from;
  uint64_t size = PIECE / each / FEWEST, least = left / MOST_PIECES / FEWEST;
  size = ((size > least ? size : least) + 1) * FEWEST;
  run r = {.all = {.work = run_piece, .of = p, .first = from, .last = (int64_t)count - 1}, .part = part, .cx = cx};
  r.all.size = size < left ? (uint32_t)size : left;
  run_split(&r.all, (left - 1) / r.all.size + 1);
  mos_own_unmark();
  if (r.all.stopped < r.all.count) stop_as(&r.all);
  learn(p, r.all.time, left);
  mos_free(r.all.parts, r.all.count * sizeof *r.all.parts);
}

// Sorting: first blocks of items by themselves, and then level after level, a merge of two runs being a piece. The last levels have few pieces.
typedef struct sort {
  split all;
  mos_sort_level *level;
  const void *cx;
  char *from, *to;
  uint32_t n, width, block; // the runs that are there, and how long they are to be
} sort;
static void sort_piece(split *of, uint32_t piece) {
  sort *s = (sort *)(void *)of;
  uint32_t start = piece * s->block, end = s->n - start > s->block ? start + s->block : s->n;
  char *from = s->from, *to = s->to;
  for (uint32_t width = s->width; width < s->block; width *= 2) {
    s->level(s->cx, from, to, width, start, end);
    char *done = to;
    to = from, from = done;
  }
}
// Makes the runs as long as a block. False if a comparison stopped.
static bool sort_blocks(sort *s, uint32_t block) {
  s->block = block;
  run_split(&s->all, (s->n - 1) / block + 1);
  bool is_done = s->all.stopped == s->all.count;
  for (uint32_t i = 0; i < s->all.count; i++) free(s->all.parts[i].message);
  mos_free(s->all.parts, s->all.count * sizeof *s->all.parts);
  for (; s->width < block; s->width *= 2) {
    char *done = s->to;
    s->to = s->from, s->from = done;
  }
  return is_done;
}

#if defined(MOS_CUT_ALL)
enum { FEW_ITEMS = 3 };
#else
enum { FEW_ITEMS = 1000 };
#endif
mos_list *mos_sort_apart(mos_list *given, const mos_type *type, mos_sort_level *level, const void *cx, mos_fn *order, void (*mark)(const void *list)) {
  uint32_t n = given->count;
  if (!prints || n < FEW_ITEMS || n > INT32_MAX / 2) return mos_list_sort(given, type, level, cx);
  given = mos_list_own(given, 0, type);
  size_t size = (size_t)n * type->size;
  char *items = (char *)(given + 1), *spare = mos_alloc(size);
  // The first level is always done here, and tells how long the others take: about twice as long each.
  uint64_t start = mos_help_time();
  level(cx, items, spare, 1, 0, n);
  uint32_t levels = 0;
  while ((uint64_t)2 << levels < n) levels++;
  uint64_t rest = (mos_help_time() - start) * 2 * levels;
  sort s = {.all = {.work = sort_piece}, .level = level, .cx = cx, .from = spare, .to = items, .n = n, .width = 2};
  if (rest >= 3 * (uint64_t)PIECE && mos_mark_fn(order)) {
    if (mark) mark(given); // the marks are in what the items own, wherever they are
    mark_all();
    char *before = mos_alloc(size); // if a comparison stops, it is done again, one after the other, up to the first that does
    memcpy(before, spare, size);
    uint64_t pieces = PIECE ? rest / PIECE : n;
    uint32_t block = 4;
    while (block < n && (n - 1) / block + 1 > (pieces < 256 ? pieces : 256)) block *= 2;
    bool is_done = sort_blocks(&s, block);
    while (is_done && s.width < n) is_done = sort_blocks(&s, s.width * 2);
    if (!is_done) memcpy(spare, before, size), s.from = spare, s.to = items, s.width = 2;
    mos_free(before, size);
  }
  mos_own_unmark();
  for (; s.width < n; s.width *= 2) {
    MOS_LOOK();
    level(cx, s.from, s.to, s.width, 0, n);
    char *done = s.to;
    s.to = s.from, s.from = done;
  }
  if (s.from == spare) memcpy(items, spare, size);
  mos_free(spare, size);
  return given;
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
