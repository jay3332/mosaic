// Memory and stopping.
#include "mosaic/base.h"

#include <stdlib.h>

#include "mosaic.h"
#include "mosaic/num.h"

const mos_type mos_plain1 = {1, NULL, NULL}, mos_plain2 = {2, NULL, NULL}, mos_plain4 = {4, NULL, NULL};
const mos_type mos_plain8 = {8, NULL, NULL}, mos_plain16 = {16, NULL, NULL};

#if defined(MOS_THREADS)
// Stands in front of blocks from `malloc`, so that a work finds those that it has made: see own.h.
typedef struct head {
  size_t place, unused; // two, because `malloc` aligns for two
} head;
static void note_large(head *h);
static bool forget_large(head *h);
MOS_PER_THREAD mos_own *mos_mine;
#endif

#if defined(MOS_COUNT_BLOCKS)
// Test builds count blocks, and check that each is given back with the size it was made with.
typedef struct {
#if defined(MOS_THREADS)
  head head;
#endif
  size_t size;
  uint64_t mark;
} block_head;
#define MARK UINT64_C(0x6d6f736169632121)
int64_t mos_blocks, mos_block_bytes, mos_blocks_made;
#if defined(MOS_THREADS)
#define COUNT(what, by) __atomic_fetch_add(&what, by, __ATOMIC_RELAXED)
void mos_thread_ends(void) {}
static void free_head(head *h) {
  block_head *b = (block_head *)(void *)h;
  COUNT(mos_blocks, -1), COUNT(mos_block_bytes, -(int64_t)b->size);
  b->mark = 0;
  free(b);
}
#else
#define COUNT(what, by) (what += (by))
#endif

void *mos_alloc(size_t size) {
  if (size == 0) mos_stop_text("runtime.block", "a block without a size", 0); // some systems have no such thing
  block_head *b = malloc(sizeof *b + size);
  if (!b) mos_stop_memory();
  b->size = size, b->mark = MARK;
  COUNT(mos_blocks, 1), COUNT(mos_blocks_made, 1), COUNT(mos_block_bytes, (int64_t)size);
#if defined(MOS_THREADS)
  note_large(&b->head);
#endif
  return b + 1;
}
void mos_free(void *block, size_t size) {
  block_head *b = (block_head *)block - 1;
  if (b->mark != MARK) mos_stop_text("runtime.block", "a block was freed twice, or never made", 0);
  if (b->size != size) mos_stop_text("runtime.block", "a block was freed with another size", 0);
#if defined(MOS_THREADS)
  if (!forget_large(&b->head)) mos_stop_text("runtime.block", "a work freed a block that it hasn't made", 0);
#endif
  b->mark = 0;
  COUNT(mos_blocks, -1), COUNT(mos_block_bytes, -(int64_t)size);
  free(b);
}
void *mos_realloc(void *block, size_t old_size, size_t size) {
  // Always moves, so that pointers kept by mistake are found.
  void *to = mos_alloc(size);
  memcpy(to, block, old_size < size ? old_size : size);
  mos_free(block, old_size);
  return to;
}
#else
#if defined(MOS_THREADS)
static void *large_malloc(size_t size) {
  head *h = malloc(sizeof *h + size);
  if (MOS_UNLIKELY(!h)) mos_stop_memory();
  note_large(h);
  return h + 1;
}
static void free_head(head *h) { free(h); }
static void large_free(void *block) {
  head *h = (head *)block - 1;
  forget_large(h);
  free(h);
}
static void *large_realloc(void *block, size_t size) {
  head *h = (head *)block - 1;
  forget_large(h);
  h = realloc(h, sizeof *h + size);
  if (MOS_UNLIKELY(!h)) mos_stop_memory();
  note_large(h);
  return h + 1;
}
static void *large_calloc(size_t size) {
  head *h = calloc(1, sizeof *h + size);
  if (h) h->place = SIZE_MAX; // of no work
  return h ? h + 1 : NULL;
}
#else
#define large_calloc(size) calloc(1, size)
#define large_malloc malloc
#define large_realloc realloc
#define large_free free
#endif
#if !defined(MOS_PLAIN_MALLOC)
#include "pools.h"
#else
#if defined(MOS_THREADS)
void mos_thread_ends(void) {}
#endif
void *mos_alloc(size_t size) {
  void *block = large_malloc(size);
  if (MOS_UNLIKELY(!block)) mos_stop_memory();
  return block;
}
void *mos_realloc(void *block, size_t old_size, size_t size) {
  MOS_UNUSED(old_size);
  block = large_realloc(block, size);
  if (MOS_UNLIKELY(!block)) mos_stop_memory();
  return block;
}
void mos_free(void *block, size_t size) {
  MOS_UNUSED(size);
  large_free(block);
}
#endif
#endif

void *mos_alloc_aside(size_t size) {
#if defined(MOS_COUNT_BLOCKS)
  MOS_UNUSED(size);
  return NULL;
#elif !defined(MOS_PLAIN_MALLOC)
  return size > LARGEST ? large_calloc(size) : NULL; // small ones are from pools
#else
  return large_calloc(size);
#endif
}

#if defined(MOS_THREADS)
#include "own.h"
#endif

// Stopping -----------------------------------------------------------------------------------------------------------

static bool stopping;
#if !defined(__wasm__)
MOS_PER_THREAD jmp_buf *mos_trying;
#endif
MOS_PER_THREAD const char *mos_stack_end;
#if defined(MOS_THREADS)
void mos_stack_ends(const char *end) { __atomic_store_n(&mos_stack_end, end, __ATOMIC_RELAXED); }
void mos_thread_begins(const char *stack_end) { mos_stack_ends(stack_end); }
#else
void mos_stack_ends(const char *end) { mos_stack_end = end; }
void mos_thread_begins(const char *stack_end) { MOS_UNUSED(stack_end); }
#endif

#if defined(MOS_THREADS)
MOS_PER_THREAD bool mos_is_main;
MOS_PER_THREAD mos_stop_kept *mos_stop_keeps;

void mos_keep_marked(uint32_t *owners) {
  if (mos_mine) count_lent(mos_mine, owners, 1);
#if defined(MOS_WRONG_COUNTS) // for the test that has to fail
  else __atomic_store_n(owners, mos_owners(owners) + 1, __ATOMIC_RELAXED);
#else
  else __atomic_fetch_add(owners, 1, __ATOMIC_RELAXED);
#endif
}
bool mos_left_marked(uint32_t *owners) {
  if (mos_owners(owners) == MOS_STATIC) return false;
  if (mos_mine) {
    count_lent(mos_mine, owners, UINT32_MAX);
    return false; // whoever lent it has it still
  }
#if defined(MOS_WRONG_COUNTS)
  uint32_t n = mos_owners(owners);
  __atomic_store_n(owners, n - 1, __ATOMIC_RELAXED);
#else
  uint32_t n = __atomic_fetch_sub(owners, 1, __ATOMIC_RELEASE);
#endif
  if (n != (MOS_MARKED | 1)) return false;
  // What the others did with it is over before it is freed.
  (void)__atomic_load_n(owners, __ATOMIC_ACQUIRE); // not a fence, which the thread sanitizer doesn't know
  return true;
}

void mos_leave(void) {
  mos_trying = NULL; // what is tried is over, too
  mos_stop_keeps->is_left = true;
  longjmp(mos_stop_keeps->goal, 1);
}
#endif

void mos_start(const mos_app *app) {
  mos_program = app;
#if defined(MOS_THREADS)
  mos_is_main = true;
#endif
  stopping = false;
}

void mos_stop(const char *code, const char *message, size_t bytes, mos_at at) { mos_stop_giving(code, message, bytes, NULL, 0, at); }
void mos_stop_giving(const char *code, const char *message, size_t bytes, void *block, size_t size, mos_at at) {
  MOS_UNUSED(block), MOS_UNUSED(size);
#if defined(MOS_THREADS)
  MOS_LOOK(); // nobody waits for this stop
#endif
#if !defined(__wasm__)
  if (mos_trying) {
    if (block && mos_left(block)) mos_free(block, size);
    longjmp(*mos_trying, 1);
  }
#endif
#if defined(MOS_THREADS)
  if (mos_stop_keeps) {
    mos_stop_kept *kept = mos_stop_keeps;
    kept->code = code, kept->at = at, kept->bytes = bytes;
    kept->message = malloc(bytes + 1);
    if (!kept->message) abort();
    memcpy(kept->message, message, bytes);
    if (block && mos_left(block)) mos_free(block, size);
    longjmp(kept->goal, 1);
  }
#endif
  if (stopping) abort(); // while saying why it stops
  stopping = true;
  const char *file = NULL;
  if (mos_program && at) file = mos_program->files[at >> 20];
  mos_stopped(code, message, bytes, file, at & 0xFFFFF, mos_turn);
  abort();
}

void mos_stop_text(const char *code, const char *message, mos_at at) { mos_stop(code, message, strlen(message), at); }
void mos_stop_memory(void) { mos_stop_text("program.out_of_memory", "out of memory", 0); }
void mos_stop_overflow(mos_at at) { mos_stop_text("int.overflow", "the result is too large for its type", at); }
void mos_stop_zero(mos_at at) { mos_stop_text("int.divide_by_zero", "division by zero", at); }
void mos_stop_shift(mos_at at) { mos_stop_text("int.shift", "a shift by a negative amount, or by more bits than there are", at); }
void mos_stop_deep(mos_at at) { mos_stop_text("program.too_deep", "too many calls inside each other", at); }

void mos_stop_range(double x, mos_at at) {
  char text[MOS_NUMBER_ROOM + 32];
  size_t n = mos_write_f64(text, x);
  memcpy(text + n, " is not in the range of int", 27);
  mos_stop("float.to_int", text, n + 27, at);
}

void mos_stop_index(int32_t index, uint32_t count, mos_at at) {
  char text[80];
  char *p = text;
  memcpy(p, "position ", 9), p += 9;
  p += mos_write_i64(p, index);
  memcpy(p, " is outside of a list with ", 27), p += 27;
  p += mos_write_u64(p, count);
  memcpy(p, " items", 6), p += count == 1 ? 5 : 6;
  mos_stop("list.index", text, (size_t)(p - text), at);
}

void mos_stop_counts(uint32_t first, uint32_t other, mos_at at) {
  char text[100];
  char *p = text;
  memcpy(p, "`over` was given a list with ", 29), p += 29;
  p += mos_write_u64(p, first);
  memcpy(p, " items and one with ", 20), p += 20;
  p += mos_write_u64(p, other);
  mos_stop("kernel.counts", text, (size_t)(p - text), at);
}

// Deep values ---------------------------------------------------------------------------------------------------------

enum { DEEPEST = 100 };
typedef struct {
  void *block;
  const void *how;
  mos_freeing *free;
} freeing;
static MOS_PER_THREAD freeing *waiting;
static MOS_PER_THREAD uint32_t waiting_count, waiting_room, depth;

static MOS_COLD void free_later(freeing one) {
  if (waiting_count == waiting_room) {
    uint32_t room = waiting_room ? waiting_room * 2 : 16;
    waiting = waiting ? mos_realloc(waiting, waiting_room * sizeof *waiting, room * sizeof *waiting) : mos_alloc(room * sizeof *waiting);
    waiting_room = room;
  }
  waiting[waiting_count++] = one;
}

static MOS_COLD void free_waiting(void) {
  while (waiting_count) {
    freeing one = waiting[--waiting_count];
    depth = 1;
    one.free(one.block, one.how);
    depth = 0;
  }
  mos_free(waiting, waiting_room * sizeof *waiting);
  waiting = NULL, waiting_room = 0;
}

void mos_free_deep(void *block, const void *how, mos_freeing *free) {
  if (MOS_UNLIKELY(depth == DEEPEST)) {
    free_later((freeing){block, how, free});
    return;
  }
  depth++;
  free(block, how);
  if (--depth == 0 && MOS_UNLIKELY(waiting != NULL)) free_waiting();
}
