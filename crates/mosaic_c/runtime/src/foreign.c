#include "mosaic/foreign.h"

#include <stdlib.h>

static mos_foreign mos_newest;
// `mos_work_wait`, from the first async call on: programs without any don't need this part of the library.
static void (*mos_foreign_wait)(uint64_t line);

static uint64_t mos_last_line;

// The list of open handles.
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

mos_foreign mos_foreign_new(void *handle, void (*close)(void *handle)) {
  mos_foreign f = (mos_foreign)mos_alloc(sizeof *f);
  f->owners = 1;
  f->line = MOS_WORK_LINE;
  f->handle = handle;
  f->close = close;
  f->newer = NULL;
  lock_list();
  f->older = mos_newest;
  if (mos_newest) mos_newest->newer = f;
  mos_newest = f;
  leave_list();
  return f;
}

static void *mos_foreign_unlink(mos_foreign f) { // with the list
  void *handle = f->handle;
  if (!handle) return NULL;
  f->handle = NULL;
  if (f->newer) f->newer->older = f->older;
  else mos_newest = f->older;
  if (f->older) f->older->newer = f->newer;
  return handle;
}

// Until no other thread has it. A work has the lines of all its handles.
static void wait_for_line(uint64_t line) {
  if (line && !MOS_WORK_LINE) mos_foreign_wait(line);
}

void mos_foreign_free(mos_foreign f) {
  void (*close)(void *) = f->close;
  wait_for_line(f->line); // a work can have another handle that was made with this one
  lock_list();
  void *handle = mos_foreign_unlink(f);
  leave_list();
  mos_free(f, sizeof *f);
  if (handle && close) close(handle);
}

void *mos_foreign_get(mos_foreign f, mos_at at) {
  wait_for_line(f->line); // before the look: another thread can have closed it
  if (MOS_UNLIKELY(!f->handle)) mos_stop_text("extern.closed", "a closed handle was given to a foreign function", at);
  return f->handle;
}

void *mos_foreign_take(mos_foreign f, mos_at at) {
  mos_foreign_get(f, at);
  lock_list();
  void *handle = mos_foreign_unlink(f);
  leave_list();
  return handle;
}

void mos_foreign_end(void) {
  uint64_t waited = 0;
  for (;;) {
    lock_list();
    mos_foreign f = mos_newest;
    if (!f) break;
    uint64_t line = f->line;
    if (line != waited) {
      leave_list();
      wait_for_line(line);
      waited = line;
      continue; // the thread that had it can have closed and freed it, or made others
    }
    void (*close)(void *) = f->close;
    void *handle = mos_foreign_unlink(f);
    leave_list();
    if (close) close(handle);
  }
  leave_list();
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

// Null when it isn't UTF-8.
static mos_str mos_foreign_utf8(const uint8_t *from, size_t bytes) {
  if (bytes > MOS_STR_MOST) mos_stop_memory();
  mos_bytes given = mos_bytes_new((uint32_t)bytes);
  if (bytes) memcpy(given->at, from, bytes), given->head.count = (uint32_t)bytes;
  mos_str s = mos_str_from_bytes(given);
  mos_bytes_drop(given);
  return s;
}
mos_str mos_foreign_string(const char *text) { return mos_foreign_utf8((const uint8_t *)text, strlen(text)); }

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
  return *to != NULL;
}
bool mos_unpack_handle(mos_unpack *u, mos_foreign *to, void (*close)(void *handle)) {
  void *handle;
  if (!MOS_UNPACK(u, handle) || !handle) return false;
  *to = mos_foreign_new(handle, close);
  return true;
}

mos_str mos_answer_message(const mos_answer *answer) {
  mos_str message = mos_foreign_utf8(answer->at, answer->count);
  return message ? message : mos_foreign_string("");
}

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
  return (mos_unpack){answer->at, answer->at + answer->count};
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

void *mos_foreign_lend(mos_foreign f, mos_foreign_call *call, mos_at at) {
  if (MOS_UNLIKELY(!f->handle)) mos_stop_text("extern.closed", "a closed handle was given to a foreign function", at);
  if (!f->line) f->line = ++mos_last_line;
  mos_foreign_wait = mos_work_wait;
  MOS_PACK(&call->lines, f->line);
  return f->handle;
}

#if defined(MOS_THREADS)
uint64_t mos_foreign_new_line(void) {
  mos_foreign_wait = mos_work_wait;
  return ++mos_last_line;
}
uint64_t mos_foreign_line(mos_foreign f) {
  if (!f->line) f->line = mos_foreign_new_line();
  return f->line;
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
void mos_foreign_uncopy(const char *copy) { free((void *)(uintptr_t)copy); }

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
