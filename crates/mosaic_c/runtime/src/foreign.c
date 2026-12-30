#include "mosaic/foreign.h"

#include <stdlib.h>

static mos_foreign mos_newest;
// `mos_work_wait`, from the first async call on: programs without any don't need this part of the library.
static void (*mos_foreign_wait)(uint64_t line);

static uint64_t mos_last_line;

// Three things belong to all threads, and change only with this lock: the list of open handles, `below`, and whether a handle is closed. Everything
// else in a handle stays as it was made, or belongs to whoever has the lines at its top.
#if defined(MOS_THREADS)
MOS_PER_THREAD uint64_t mos_work_line;
static bool list_is_busy;
static void lock_list(void) {
  while (__atomic_test_and_set(&list_is_busy, __ATOMIC_ACQUIRE)) {} // for a few instructions
}
static void leave_list(void) { __atomic_clear(&list_is_busy, __ATOMIC_RELEASE); }
#define MOS_WORK_LINE mos_work_line
#else
#define lock_list() ((void)0)
#define leave_list() ((void)0)
#define MOS_WORK_LINE 0
#endif

static void mos_foreign_link(mos_foreign f) { // with the lock
#if defined(MOS_THREADS)
  f->maker = mos_work_line;
#endif
  f->older = mos_newest;
  if (mos_newest) mos_newest->newer = f;
  mos_newest = f;
}

mos_foreign mos_foreign_new(void *handle, void (*close)(void *handle)) {
  mos_foreign f = (mos_foreign)mos_alloc(sizeof *f);
  *f = (struct mos_foreign_data){.owners = 1, .line = MOS_WORK_LINE, .handle = handle, .close = close};
  lock_list();
  mos_foreign_link(f);
  leave_list();
  return f;
}

// A value that a library goes on using.
typedef struct mos_kept {
  struct mos_kept *next;
  void *value; // counted
  void (*drop)(void *value);
} mos_kept;
static void hold(mos_kept **all, const void *value, void (*drop)(void *value)) {
  mos_kept *one = (mos_kept *)mos_alloc(sizeof *one);
  mos_keep(value);
  *one = (mos_kept){*all, (void *)(uintptr_t)value, drop};
  *all = one;
}
static void drop_kept(mos_kept **all) {
  while (*all) {
    mos_kept *one = *all;
    *all = one->next;
    one->drop(one->value);
    mos_free(one, sizeof *one);
  }
}
// What handles kept that a work has closed. It belongs to the thread of the program, which counts it without a lock.
#if defined(MOS_THREADS)
static mos_kept *mos_left_behind; // with the lock
void mos_foreign_drop_left(void) {
  lock_list();
  mos_kept *all = mos_left_behind;
  mos_left_behind = NULL;
  leave_list();
  drop_kept(&all);
}
#else
void mos_foreign_drop_left(void) {}
#endif
void mos_foreign_closed(mos_foreign f) {
#if defined(MOS_THREADS)
  if (!mos_is_main && f->kept) {
    mos_kept *last = f->kept;
    while (last->next) last = last->next;
    lock_list();
    last->next = mos_left_behind;
    mos_left_behind = f->kept;
    leave_list();
    f->kept = NULL;
    return;
  }
#endif
  drop_kept(&f->kept);
}
static void hold_until_closed(mos_foreign f, const void *value, void (*drop)(void *value)) {
  if (f && f->handle && value) hold(&f->kept, value, drop);
}

static void drop_str(void *value) { mos_str_drop((mos_str)value); }
static void drop_list(void *value, const mos_type *type) {
  if (mos_left(value)) mos_list_free((mos_list *)value, type);
}
static void drop_list1(void *value) { drop_list(value, &mos_plain1); }
static void drop_list2(void *value) { drop_list(value, &mos_plain2); }
static void drop_list4(void *value) { drop_list(value, &mos_plain4); }
static void drop_list8(void *value) { drop_list(value, &mos_plain8); }
void mos_foreign_hold_str(mos_foreign f, mos_str s) { hold_until_closed(f, s, drop_str); }
void mos_foreign_hold_list(mos_foreign f, const void *list, uint32_t item_size) {
  hold_until_closed(f, list, item_size == 1 ? drop_list1 : item_size == 2 ? drop_list2 : item_size == 4 ? drop_list4 : drop_list8);
}

// Those at the top, which is the handle itself if there is nothing above it.
static uint32_t mos_foreign_tops(mos_foreign *f, mos_foreign **tops) {
  mos_foreign one = *f;
  *tops = one->top_count ? one->above + one->above_count : f;
  return one->top_count ? one->top_count : 1;
}

static uint32_t mos_foreign_add(mos_foreign *to, uint32_t count, mos_foreign f) {
  for (uint32_t i = 0; i < count; i++) {
    if (to[i] == f) return count;
  }
  to[count] = f;
  return count + 1;
}

// Waits until no other thread has it, or another one with the same at the top. A work never waits, because it has the lines of all its handles.
static void mos_foreign_alone(mos_foreign f) {
  if (!mos_foreign_wait || MOS_WORK_LINE) return;
  mos_foreign *tops;
  uint32_t count = mos_foreign_tops(&f, &tops);
  for (uint32_t i = 0; i < count; i++) {
    if (tops[i]->line) mos_foreign_wait(tops[i]->line);
  }
}

static void *mos_foreign_unlink(mos_foreign f) {
  lock_list();
  void *handle = f->handle;
  if (handle) {
    f->handle = NULL;
    if (f->newer) f->newer->older = f->older;
    else mos_newest = f->older;
    if (f->older) f->older->newer = f->newer;
    for (uint32_t i = 0; i < f->above_count; i++) f->above[i]->below--;
  }
  leave_list();
  return handle;
}

static void mos_foreign_close(mos_foreign f) {
  mos_foreign_alone(f);
  void *handle = mos_foreign_unlink(f);
  if (!handle) return; // somebody else has closed it
  if (f->close) f->close(handle);
  mos_foreign_closed(f);
}

mos_foreign mos_foreign_from(void *handle, void (*close)(void *handle), const mos_foreign *given, uint32_t count) {
  uint32_t most = 0;
  bool is_late = false;
  for (uint32_t i = 0; i < count; i++) {
    mos_foreign one = given[i], *tops;
    if (one) most += 1 + mos_foreign_tops(&one, &tops);
  }
  if (!most) return mos_foreign_new(handle, close);
  mos_foreign f = (mos_foreign)mos_alloc(sizeof *f);
  mos_foreign *above = (mos_foreign *)mos_alloc(most * sizeof *above), *top;
  uint32_t above_count = 0, top_count = 0;
  for (uint32_t i = 0; i < count; i++) {
    if (given[i]) above_count = mos_foreign_add(above, above_count, given[i]);
  }
  top = above + above_count;
  for (uint32_t i = 0; i < above_count; i++) {
    mos_foreign *tops;
    uint32_t more = mos_foreign_tops(&above[i], &tops);
    for (uint32_t j = 0; j < more; j++) top_count = mos_foreign_add(top, top_count, tops[j]);
    mos_keep(above[i]);
  }
  *f = (struct mos_foreign_data){.owners = 1, .handle = handle, .close = close, .above = above,
                                 .above_count = above_count, .top_count = top_count, .above_room = most};
  lock_list();
  for (uint32_t i = 0; i < above_count; i++) {
    above[i]->below++;
    is_late |= !above[i]->handle;
  }
  mos_foreign_link(f);
  leave_list();
  // It was made on another thread, and before it arrived, the program has closed what it needs.
  if (is_late) mos_foreign_close(f);
  return f;
}

static void mos_foreign_free_one(void *block, const void *how) {
  mos_foreign f = (mos_foreign)block;
  MOS_UNUSED(how);
  mos_foreign_close(f);
  for (uint32_t i = 0; i < f->above_count; i++) mos_foreign_drop(f->above[i]);
  if (f->above) mos_free(f->above, f->above_room * sizeof *f->above);
  mos_free(f, sizeof *f);
}
void mos_foreign_free(mos_foreign f) { mos_free_deep(f, NULL, mos_foreign_free_one); }

void *mos_foreign_get(mos_foreign f, mos_at at) {
  mos_foreign_alone(f); // before the look: another thread can have closed it
  if (MOS_UNLIKELY(!f->handle)) mos_stop_text("extern.closed", "a closed handle was given to a foreign function", at);
  return f->handle;
}

void *mos_foreign_take(mos_foreign f, mos_at at) {
  mos_foreign_get(f, at);
  mos_foreign first = NULL, *end = &first;
  lock_list();
  if (f->below) {
    // Everything below is newer, and what is above comes before what is below.
    for (mos_foreign one = f->newer; one; one = one->newer) {
      for (uint32_t i = 0; i < one->above_count && !one->is_marked; i++) {
        one->is_marked = one->above[i] == f || one->above[i]->is_marked;
      }
    }
    for (mos_foreign one = mos_newest; one != f; one = one->older) {
      if (one->is_marked) *end = one, end = &one->next;
      one->is_marked = false;
    }
  }
  leave_list();
  // Nobody else has any of these, because all have the lines of `f`.
  while (first) {
    mos_foreign one = first;
    first = one->next, one->next = NULL;
    mos_foreign_close(one);
  }
  return mos_foreign_unlink(f);
}

#if defined(MOS_THREADS)
void mos_foreign_leave(uint64_t line) {
  for (;;) {
    lock_list();
    mos_foreign f = mos_newest; // the newest first, as at the end of the program
    while (f && f->maker != line) f = f->older;
    leave_list();
    if (!f) return;
    mos_foreign_close(f); // nobody else knows it
  }
}
#endif

// What C gives to a function stays its own: nobody closes it here. If the program has this handle already, it is the same one.
static mos_foreign mos_foreign_lent(void *handle, void (*close)(void *handle)) {
  lock_list();
  mos_foreign f = mos_newest;
  while (f && (f->handle != handle || f->close != close)) f = f->older;
  if (f) mos_keep(f);
  leave_list();
  return f ? f : mos_foreign_new(handle, NULL);
}

void mos_foreign_end(void) {
  if (mos_foreign_wait) mos_foreign_wait(0); // from now on there is only this thread
  while (mos_newest) mos_foreign_close(mos_newest);
  mos_foreign_drop_left();
}

const char *mos_foreign_text(mos_str s, mos_at at) {
  if (MOS_UNLIKELY(memchr(s->text, 0, s->bytes) != NULL)) {
    mos_stop_text("extern.argument", "a text with the character U+0000 can't be given to C", at);
  }
  if (!s->bytes) return "";
  #if defined(MOS_THREADS)
  if (mos_owners(s) < MOS_MARKED) s->text[s->bytes] = 0; // marked ones have it, as literals do
#else
  if (s->owners != MOS_STATIC) s->text[s->bytes] = 0; // literals have one
#endif
  return s->text;
}

bool mos_foreign_char(uint32_t c) { return c < 0xD800 || (c > 0xDFFF && c <= 0x10FFFF); }

// How many bytes belong together here: those of a character, or the beginning of one that doesn't go on.
static size_t mos_foreign_part(const uint8_t *at, size_t left, bool *is_whole) {
  uint8_t first = at[0], low = 0x80, high = 0xBF;
  size_t more = first < 0x80 ? 0 : first < 0xE0 ? 1 : first < 0xF0 ? 2 : 3;
  *is_whole = false;
  if ((first >= 0x80 && first < 0xC2) || first > 0xF4) return 1;
  if (first == 0xE0) low = 0xA0;
  if (first == 0xED) high = 0x9F;
  if (first == 0xF0) low = 0x90;
  if (first == 0xF4) high = 0x8F;
  for (size_t i = 1; i <= more; i++) {
    if (i >= left || at[i] < low || at[i] > high) return i;
    low = 0x80;
    high = 0xBF;
  }
  *is_whole = true;
  return more + 1;
}

// Each part that isn't a character becomes U+FFFD, as in browsers. Writes nothing without `to`, and gives the number of bytes.
static size_t mos_foreign_mend(const uint8_t *from, size_t bytes, uint8_t *to) {
  static const uint8_t replacement[3] = {0xEF, 0xBF, 0xBD};
  size_t count = 0;
  for (size_t i = 0; i < bytes;) {
    bool is_whole;
    size_t part = mos_foreign_part(from + i, bytes - i, &is_whole), more = is_whole ? part : sizeof replacement;
    if (to) memcpy(to + count, is_whole ? from + i : replacement, more);
    count += more;
    i += part;
  }
  return count;
}

static mos_str mos_foreign_utf8(const uint8_t *from, size_t bytes) {
  if (bytes > MOS_STR_MOST) mos_stop_memory();
  mos_bytes given = mos_bytes_new((uint32_t)bytes);
  if (bytes) memcpy(given->at, from, bytes), given->head.count = (uint32_t)bytes;
  mos_str s = mos_str_from_bytes(given);
  mos_bytes_drop(given);
  if (MOS_LIKELY(s != NULL)) return s;
  size_t count = mos_foreign_mend(from, bytes, NULL);
  if (count > MOS_STR_MOST) mos_stop_memory();
  given = mos_bytes_new((uint32_t)count);
  mos_foreign_mend(from, bytes, given->at);
  given->head.count = (uint32_t)count;
  s = mos_str_from_bytes(given);
  mos_bytes_drop(given);
  return s;
}
mos_str mos_foreign_string(const char *text) { return mos_foreign_utf8((const uint8_t *)text, strlen(text)); }
mos_str mos_foreign_counted(const char *text, int64_t bytes) {
  if ((uint64_t)bytes > MOS_STR_MOST) mos_stop_memory();
  return mos_foreign_utf8((const uint8_t *)text, (size_t)bytes);
}

mos_list *mos_foreign_list(const void *items, int64_t count, uint32_t item_size) {
  mos_list *xs = mos_list_new(count > UINT32_MAX ? UINT32_MAX : (uint32_t)count, item_size); // stops when it is too long
  if (!count) return xs;
  memcpy(xs + 1, items, (size_t)count * item_size);
  xs->count = (uint32_t)count;
  return xs;
}

bool mos_foreign_is_text(const char *text) { return text && mos_utf8_valid(text, strlen(text)); }

void mos_stop_parts(const char *code, const char *const *parts, size_t count, mos_at at) {
  char message[512];
  size_t bytes = 0;
  for (size_t i = 0; i < count; i++) {
    size_t more = strlen(parts[i]), room = sizeof message - bytes;
    if (more > room) more = room;
    memcpy(message + bytes, parts[i], more);
    bytes += more;
  }
  mos_stop(code, message, bytes, at);
}
void mos_stop_result(const char *function, const char *value, const char *type, mos_at at) {
  mos_stop_parts("extern.result", (const char *const[]){"the foreign function `", function, "` gave ", value, ", which isn't a `", type, "`"}, 7, at);
}

// Rust, Swift and JavaScript -------------------------------------------------------------------------------------------------

void mos_pack_bytes(mos_pack *p, const void *from, size_t bytes) {
  if (bytes > p->room - p->count) {
    size_t room = p->room;
    while (bytes > room - p->count) {
      if (room > SIZE_MAX / 2) mos_stop_memory();
      room *= 2;
    }
    uint8_t *at = realloc(p->at == p->first ? NULL : p->at, room);
    if (!at) mos_stop_memory();
    if (p->at == p->first) memcpy(at, p->first, p->count);
    p->at = at;
    p->room = room;
  }
  if (bytes) memcpy(p->at + p->count, from, bytes);
  p->count += bytes;
}

void mos_pack_count(mos_pack *p, uint32_t count) { MOS_PACK(p, count); }
void mos_pack_bool(mos_pack *p, bool x) { MOS_PACK(p, x); }
void mos_pack_handle(mos_pack *p, void *handle) { MOS_PACK(p, handle); }
void mos_pack_foreign(mos_pack *p, mos_foreign f, mos_at at) {
  mos_pack_handle(p, p->call ? mos_foreign_lend(f, p->call, at) : mos_foreign_get(f, at));
  if (p->above) MOS_PACK(p->above, f);
}
void mos_pack_str(mos_pack *p, mos_str s) {
  mos_pack_count(p, s->bytes);
  mos_pack_bytes(p, s->text, s->bytes);
}
void mos_pack_end(mos_pack *p) {
  if (p->at != p->first) free(p->at);
}

bool mos_unpack_bytes(mos_unpack *u, void *to, size_t bytes) {
  if (bytes > (size_t)(u->end - u->at)) return false;
  if (bytes) memcpy(to, u->at, bytes);
  u->at += bytes;
  return true;
}
bool mos_unpack_char(mos_unpack *u, uint32_t *to) { return MOS_UNPACK(u, *to) && mos_foreign_char(*to); }

bool mos_unpack_str(mos_unpack *u, mos_str *to) {
  uint32_t bytes;
  if (!MOS_UNPACK(u, bytes) || bytes > (size_t)(u->end - u->at)) return false;
  *to = mos_foreign_utf8(u->at, bytes);
  u->at += bytes;
  return true;
}
bool mos_unpack_handle(mos_unpack *u, mos_foreign *to, void (*close)(void *handle)) {
  void *handle;
  if (!MOS_UNPACK(u, handle) || !handle) return false;
  const mos_pack *above = u->above;
  if (u->is_lent) *to = mos_foreign_lent(handle, close);
  else if (!above) *to = mos_foreign_new(handle, close);
  else *to = mos_foreign_from(handle, close, (const mos_foreign *)(const void *)above->at, (uint32_t)(above->count / sizeof(mos_foreign)));
  return true;
}

mos_str mos_answer_message(const mos_answer *answer) { return mos_foreign_utf8(answer->at, answer->count); }

mos_unpack mos_answer_given(const mos_answer *answer, const char *function, const char *type, mos_at at) {
  if (answer->state == MOS_FAILED) mos_stop("extern.failed", (const char *)answer->at, answer->count, at);
  if (answer->state == MOS_OTHER) {
    char value[256];
    size_t bytes = answer->count < sizeof value ? answer->count : sizeof value - 1;
    while (bytes < answer->count && bytes > 0 && (answer->at[bytes] & 0xC0) == 0x80) bytes--; // no half characters
    memcpy(value, answer->at, bytes);
    value[bytes] = 0;
    mos_stop_result(function, value, type, at);
  }
  return (mos_unpack){answer->at, answer->at + answer->count, NULL, false};
}

// Only where there is Swift: compilers for other systems don't have all of this.
#if defined(__APPLE__) || defined(__linux__)
#include <signal.h>
static _Thread_local const char *swift_function;
static _Thread_local mos_at swift_at;
static int32_t swift_waiting;
static bool swift_watched;
static void swift_ended(int number) {
  signal(number, SIG_DFL);
  __atomic_store_n(&swift_watched, false, __ATOMIC_RELAXED); // a test can go on after a stop
  const char *function = swift_function;
  swift_function = NULL; // a stop ends with a signal, too
  if (function) mos_stop_parts("extern.failed", (const char *const[]){"the foreign function `", function, "` made a mistake that ends a program in Swift"}, 3, swift_at);
  if (number != SIGABRT && __atomic_load_n(&swift_waiting, __ATOMIC_RELAXED) > 0) {
    mos_stop_text("extern.failed", "an async function in Swift made a mistake that ends a program", 0);
  }
  // It was something else, which now ends the program as it would have.
}
static void watch_swift(void) {
  if (__atomic_exchange_n(&swift_watched, true, __ATOMIC_RELAXED)) return;
  signal(SIGTRAP, swift_ended), signal(SIGILL, swift_ended), signal(SIGABRT, swift_ended);
}
void mos_swift_calls(const char *function, mos_at at) {
  if (function) watch_swift();
  swift_function = function, swift_at = at;
}
void mos_swift_waits(int32_t more) {
  if (more > 0) watch_swift();
  __atomic_fetch_add(&swift_waiting, more, __ATOMIC_RELAXED);
}
#endif

// Async functions -----------------------------------------------------------------------------------------------------

mos_foreign_call *mos_foreign_call_new(uint32_t size, void (*run)(mos_work *work), void (*done)(mos_work *work, mos_op *op), mos_at at) {
  mos_foreign_call *c = (mos_foreign_call *)mos_alloc(size);
  c->work.run = run;
  c->work.done = done;
  c->size = size;
  c->at = at;
  mos_pack_start(&c->lines);
  mos_pack_start(&c->cancels);
  return c;
}

typedef struct {
  void (*cancel)(void *handle);
  void *handle;
} ending;
// Notes how a handle and those above it make a call end, each once.
static void note_cancels(mos_foreign f, mos_pack *to) {
  if (f->cancel) {
    ending one = {f->cancel, f->handle};
    const ending *all = (const ending *)(const void *)to->at;
    for (size_t i = 0; i < to->count / sizeof one; i++) {
      if (all[i].cancel == one.cancel && all[i].handle == one.handle) return; // and those above it
    }
    MOS_PACK(to, one);
  }
  for (uint32_t i = 0; i < f->above_count; i++) note_cancels(f->above[i], to);
}
// While the call runs on its thread, which doesn't look at `cancels`.
static void cancel_call(mos_work *work) {
  const mos_foreign_call *c = (const mos_foreign_call *)(const void *)work;
  const ending *all = (const ending *)(const void *)c->cancels.at;
  for (size_t i = 0; i < c->cancels.count / sizeof *all; i++) all[i].cancel(all[i].handle);
}

void mos_foreign_lines(mos_foreign f, mos_pack *lines) {
  mos_foreign_wait = mos_work_wait;
  mos_foreign *tops;
  uint32_t count = mos_foreign_tops(&f, &tops);
  for (uint32_t i = 0; i < count; i++) {
    if (!tops[i]->line) tops[i]->line = ++mos_last_line;
    MOS_PACK(lines, tops[i]->line);
  }
}

void *mos_foreign_lend(mos_foreign f, mos_foreign_call *call, mos_at at) {
  if (MOS_UNLIKELY(!f->handle)) mos_stop_text("extern.closed", "a closed handle was given to a foreign function", at);
  mos_foreign_lines(f, &call->lines);
  note_cancels(f, &call->cancels);
  return f->handle;
}

#if defined(MOS_THREADS)
uint64_t mos_foreign_new_line(void) {
  mos_foreign_wait = mos_work_wait;
  return ++mos_last_line;
}
#endif

mos_task *mos_foreign_call_start(mos_foreign_call *call, const mos_task_kind *kind) {
  mos_task *op = mos_op_new(kind);
  call->work.lines = (const uint64_t *)(const void *)call->lines.at;
  call->work.line_count = (uint32_t)(call->lines.count / sizeof(uint64_t));
  call->work.cancel = call->cancels.count ? cancel_call : NULL;
  mos_work_start(op, &call->work);
  return op;
}

void mos_foreign_call_free(mos_foreign_call *call) {
  mos_pack_end(&call->lines);
  mos_pack_end(&call->cancels);
  mos_free(call, call->size);
}

const char *mos_foreign_copy(const char *text) {
  if (!text) return NULL;
  size_t bytes = strlen(text) + 1;
  char *copy = malloc(bytes);
  if (!copy) abort(); // a program can only stop on its own thread
  return memcpy(copy, text, bytes);
}
const void *mos_foreign_copy_counted(const void *items, int64_t count, uint32_t item_size) {
  if (!items || count < 0) return NULL;
  if ((uint64_t)count > (SIZE_MAX - 1) / item_size) abort();
  size_t bytes = (size_t)count * item_size;
  void *copy = malloc(bytes + 1); // never null, also for no items
  if (!copy) abort();
  return memcpy(copy, items, bytes);
}
void mos_foreign_uncopy(const void *copy) { free((void *)(uintptr_t)copy); }

// Function values -----------------------------------------------------------------------------------------------------

mos_callback *mos_callback_new(mos_fn *fn, void (*run)(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result), bool has_result, const char *name, mos_at at) {
  mos_callback *c = (mos_callback *)mos_alloc(sizeof *c);
  mos_keep(fn);
  *c = (mos_callback){.owners = 1, .fn = fn, .run = run, .name = name, .at = at, .has_result = has_result, .during = true};
  return c;
}

static void forget_number(const mos_callback *callback);
static void mos_callback_free(mos_callback *c) {
  mos_fn *fn = c->fn;
  if (!mos_left(c)) return;
  if (c->number) forget_number(c);
  drop_kept(&c->given);
  mos_free(c, sizeof *c);
  if (mos_left(fn)) mos_fn_free(fn);
}
void mos_callback_left(mos_callback *callback) {
  callback->during = false;
  if (callback->ended) mos_callback_free(callback);
}

static void free_packed(mos_answer *answer) { free((void *)(uintptr_t)answer->at); }

// Something that foreign code did with a function value, on its way to the thread of the program.
typedef struct {
  mos_work work;
  mos_callback *callback;
  enum { CALLED, CALLED_HERE, ENDED, WANTS_RESULT } what;
  size_t count; // of the bytes of the arguments, which follow
} news;
static MOS_NORETURN void no_result(const mos_callback *callback) {
  mos_stop_text("extern.callback", "foreign code called a function that gives a result after the call that it was given to, or on another thread", callback->at);
}
static void news_arrived(mos_work *work, mos_op *op) {
  news *n = (news *)work;
  mos_callback *c = n->callback;
  MOS_UNUSED(op);
  if (n->what == WANTS_RESULT) no_result(c);
  if (n->what == ENDED) {
    mos_callback_free(c);
  } else {
    if (n->what == CALLED_HERE) c->coming--;
    c->run(c, (const uint8_t *)(n + 1), n->count, NULL);
  }
  free(n);
  mos_settle();
}
static void send_news(mos_callback *callback, int what, const uint8_t *args, size_t count) {
  news *n = malloc(sizeof *n + count);
  if (!n) abort(); // a program can only stop on its own thread
  memset(n, 0, sizeof *n);
  n->work.done = news_arrived;
  n->callback = callback;
  n->what = what;
  n->count = count;
  if (count) memcpy(n + 1, args, count);
  mos_work_post(&n->work);
}

void mos_callback_call(mos_callback *callback, bool is_here, const uint8_t *args, size_t count, mos_answer *answer) {
  // Only the thread of the program may look at `during`.
  if (is_here && callback->during) {
    mos_pack result;
    mos_pack_start(&result);
    callback->run(callback, args, count, &result);
    *answer = (mos_answer){NULL, result.count, 0, NULL, MOS_GIVEN};
    if (result.count) {
      uint8_t *at = malloc(result.count);
      if (!at) mos_stop_memory();
      answer->at = memcpy(at, result.at, result.count);
      answer->free = free_packed;
    }
    mos_pack_end(&result);
    return;
  }
  static const char message[] = "a function of a program was called too late, or on another thread, to give a result";
  bool wants = callback->has_result;
  if (wants && is_here) no_result(callback);
  *answer = (mos_answer){NULL, 0, 0, NULL, MOS_GIVEN};
  if (wants) *answer = (mos_answer){(const uint8_t *)message, sizeof message - 1, 0, NULL, MOS_FAILED};
  if (is_here) callback->coming++;
  send_news(callback, wants ? WANTS_RESULT : is_here ? CALLED_HERE : CALLED, args, count);
}

void mos_callback_end(mos_callback *callback, bool is_here) {
  if (!is_here || callback->coming) send_news(callback, ENDED, NULL, 0); // after its calls
  else if (callback->during) callback->ended = true;
  else mos_callback_free(callback);
}

// C -------------------------------------------------------------------------------------------------------------------

#if defined(_MSC_VER) && !defined(__clang__)
#include <intrin.h>
#define PER_THREAD __declspec(thread)
static long far_calls;
static void count_far_call(void) { _InterlockedIncrement(&far_calls); }
static uint32_t count_of_far_calls(void) { return (uint32_t)_InterlockedOr(&far_calls, 0); }
#else
#define PER_THREAD _Thread_local
static uint32_t far_calls;
static void count_far_call(void) { __atomic_fetch_add(&far_calls, 1, __ATOMIC_SEQ_CST); }
static uint32_t count_of_far_calls(void) { return __atomic_load_n(&far_calls, __ATOMIC_SEQ_CST); }
#endif

// Each thread has one of its own, so its address says which thread this is.
static PER_THREAD char here;
static const char *home; // that of the program, from the first function for C on

// Those that C can call, in the order of their numbers. Only the thread of the program looks here.
static mos_callback **numbered;
static uint32_t numbered_count, numbered_room;

// Where the first one is that hasn't a smaller number.
static uint32_t place_of(uint64_t number) {
  uint32_t from = 0, to = numbered_count;
  while (from < to) {
    uint32_t middle = from + (to - from) / 2;
    if (numbered[middle]->number < number) from = middle + 1;
    else to = middle;
  }
  return from;
}
static mos_callback *with_number(uint64_t number) {
  uint32_t i = place_of(number);
  return i < numbered_count && numbered[i]->number == number ? numbered[i] : NULL;
}
static void forget_number(const mos_callback *callback) {
  uint32_t i = place_of(callback->number);
  numbered_count--;
  memmove(numbered + i, numbered + i + 1, (numbered_count - i) * sizeof *numbered);
  if (numbered_count) return;
  mos_free(numbered, numbered_room * sizeof *numbered);
  numbered = NULL;
  numbered_room = 0;
}

mos_callback *mos_callback_for_c(mos_fn *fn, void (*run)(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result), bool has_result, bool is_kept, const char *name, mos_at at) {
  static uint64_t last;
  mos_callback *c = mos_callback_new(fn, run, has_result, name, at);
  if (!home) home = &here;
  c->is_kept = is_kept;
  c->far_calls = count_of_far_calls();
  c->number = ++last;
  if (numbered_count == numbered_room) {
    uint32_t room = numbered_room ? numbered_room * 2 : 8;
    mos_callback **more = (mos_callback **)mos_alloc(room * sizeof *more);
    if (numbered) {
      memcpy(more, numbered, numbered_count * sizeof *more);
      mos_free(numbered, numbered_room * sizeof *more);
    }
    numbered = more;
    numbered_room = room;
  }
  numbered[numbered_count++] = c;
  return c;
}

// The last bit says whether C keeps it, for when it is gone.
void *mos_callback_number(const mos_callback *c) { return (void *)((uintptr_t)c->number * 2 + c->is_kept); }

static void drop_callback(void *value) { mos_callback_free((mos_callback *)value); }
void mos_foreign_hold_callback(mos_foreign f, mos_callback *callback) { hold_until_closed(f, callback, drop_callback); }

static void drop_foreign(void *value) { mos_foreign_drop((mos_foreign)value); }
void mos_callback_lend(mos_callback *callback, mos_foreign f) {
  if (f && callback->number) hold(&callback->given, f, drop_foreign);
}

void mos_callback_over(mos_callback *c) {
  c->during = false;
  drop_kept(&c->given);
  // Its calls from other threads arrive first.
  if (!c->is_kept && count_of_far_calls() != c->far_calls) send_news(c, ENDED, NULL, 0);
  else mos_callback_free(c);
}

// Bytes on any thread, where a program can't stop.
typedef struct {
  uint8_t *at;
  size_t count, room;
  uint8_t first[256];
} packed;
static void add(packed *p, const void *from, size_t bytes) {
  if (bytes > p->room - p->count) {
    size_t room = p->count + bytes;
    if (room < bytes || room > SIZE_MAX / 2) abort();
    room *= 2;
    uint8_t *at = realloc(p->at == p->first ? NULL : p->at, room);
    if (!at) abort();
    if (p->at == p->first) memcpy(at, p->first, p->count);
    p->at = at;
    p->room = room;
  }
  if (bytes) memcpy(p->at + p->count, from, bytes);
  p->count += bytes;
}
// False for a value that the type doesn't have. Then the bytes end, and whoever takes them out stops the program.
static bool add_from_c(packed *p, const mos_from_c *x) {
  bool is_there = x->at != NULL;
  uint32_t position = 0;
  if (x->what == MOS_FROM_CASE) {
    memcpy(&position, x->at, sizeof position);
    is_there = position <= INT32_MAX; // -1 is for a number that no case has
  }
  if (x->what == MOS_FROM_ITEMS) is_there = x->count == 0 || (x->at && x->count > 0 && x->count <= UINT32_MAX);
  if (x->is_optional) add(p, &is_there, sizeof is_there);
  if (!is_there) return x->is_optional;
  size_t bytes = x->size;
  switch (x->what) {
    case MOS_FROM_PLAIN: add(p, x->at, bytes); break;
    case MOS_FROM_HANDLE: add(p, &x->at, sizeof x->at); break;
    case MOS_FROM_CASE: add(p, &position, sizeof position); break;
    default: {
      size_t items = x->what == MOS_FROM_TEXT ? strlen((const char *)x->at) : (size_t)x->count;
      uint32_t count = (uint32_t)items;
      if (count != items || (bytes && items > SIZE_MAX / 4 / bytes)) return false;
      add(p, &count, sizeof count);
      add(p, x->at, items * bytes);
    }
  }
  return true;
}

static MOS_NORETURN void called_too_late(const char *name, const char *function, mos_at at) {
  mos_stop_parts("extern.callback", (const char *const[]){"`", name, "` was called after `", function, "` had ended"}, 5, at);
}
static void run_from_c(mos_callback *c, const uint8_t *args, size_t count, void *result, size_t size) {
  mos_pack given;
  mos_pack_start(&given);
  mos_keep(c); // it can end itself
  c->run(c, args, count, size ? &given : NULL);
  // Before an optional handle stands whether there is one.
  if (size && given.count >= size) memcpy(result, given.at + (given.count - size), size);
  mos_pack_end(&given);
  mos_callback_free(c);
}

// A call that runs later, with what is needed if there is no such function any more.
typedef struct {
  mos_work work;
  uint64_t number;
  const char *name, *function;
  mos_at at;
  bool is_kept, has_result;
  size_t count; // of the bytes of the arguments, which follow
} news_from_c;
static void news_from_c_arrived(mos_work *work, mos_op *op) {
  news_from_c *n = (news_from_c *)(void *)work;
  mos_callback *c = with_number(n->number);
  MOS_UNUSED(op);
  if (c && n->has_result) no_result(c);
  if (c) run_from_c(c, (const uint8_t *)(n + 1), n->count, NULL, 0);
  else if (!n->is_kept) called_too_late(n->name, n->function, n->at);
  free(n);
  mos_settle();
}

void mos_callback_from_c(void *number, const char *name, const char *function, mos_at at, const mos_from_c *args, uint32_t count, void *result, size_t size) {
  uintptr_t given = (uintptr_t)number;
  bool is_here = home == &here, is_kept = given & 1;
  mos_callback *c = is_here ? with_number(given / 2) : NULL;
  if (size) memset(result, 0, size);
  if (is_here && !c) {
    if (is_kept) return; // the handle is closed
    called_too_late(name, function, at);
  }
  if (is_here && size && !c->during) no_result(c);
  packed p;
  p.at = p.first;
  p.count = 0;
  p.room = sizeof p.first;
  for (uint32_t i = 0; i < count && add_from_c(&p, &args[i]); i++) {}
  if (is_here && c->during) {
    run_from_c(c, p.at, p.count, result, size);
  } else {
    news_from_c *n = malloc(sizeof *n + p.count);
    if (!n) abort();
    memset(n, 0, sizeof *n);
    n->work.done = news_from_c_arrived;
    n->number = given / 2;
    n->name = name;
    n->function = function;
    n->at = at;
    n->is_kept = is_kept;
    n->has_result = size > 0;
    n->count = p.count;
    if (p.count) memcpy(n + 1, p.at, p.count);
    if (!is_here) count_far_call();
    mos_work_post(&n->work);
  }
  if (p.at != p.first) free(p.at);
}
