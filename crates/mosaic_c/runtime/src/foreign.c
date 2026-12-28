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
  if (handle && f->close) f->close(handle);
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

void mos_foreign_end(void) {
  if (mos_foreign_wait) mos_foreign_wait(0); // from now on there is only this thread
  while (mos_newest) mos_foreign_close(mos_newest);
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

// Rust and JavaScript -------------------------------------------------------------------------------------------------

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
  if (!above) *to = mos_foreign_new(handle, close);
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
  return (mos_unpack){answer->at, answer->at + answer->count, NULL};
}

// Async functions -----------------------------------------------------------------------------------------------------

mos_foreign_call *mos_foreign_call_new(uint32_t size, void (*run)(mos_work *work), void (*done)(mos_work *work, mos_op *op), mos_at at) {
  mos_foreign_call *c = (mos_foreign_call *)mos_alloc(size);
  c->work.run = run;
  c->work.done = done;
  c->size = size;
  c->at = at;
  mos_pack_start(&c->lines);
  return c;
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
  mos_work_start(op, &call->work);
  return op;
}

void mos_foreign_call_free(mos_foreign_call *call) {
  mos_pack_end(&call->lines);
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
  *c = (mos_callback){fn, run, name, at, has_result, true, false, 0};
  return c;
}

static void mos_callback_free(mos_callback *c) {
  mos_fn *fn = c->fn;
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
