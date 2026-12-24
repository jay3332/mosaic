// Memory and stopping.
#include "mosaic/base.h"

#include <stdlib.h>

#include "mosaic.h"
#include "mosaic/num.h"

const mos_type mos_plain1 = {1, NULL, NULL}, mos_plain2 = {2, NULL, NULL}, mos_plain4 = {4, NULL, NULL};
const mos_type mos_plain8 = {8, NULL, NULL}, mos_plain16 = {16, NULL, NULL};

static MOS_NORETURN MOS_COLD void no_memory(void) {
  static const char message[] = "out of memory";
  mos_stop(message, sizeof message - 1, 0);
}

#if defined(MOS_COUNT_BLOCKS)
// Test builds count blocks, and check that each is given back with the size it was made with.
typedef struct {
  size_t size;
  uint64_t mark;
} block_head;
#define MARK UINT64_C(0x6d6f736169632121)
int64_t mos_blocks, mos_block_bytes, mos_blocks_made;

void *mos_alloc(size_t size) {
  block_head *b = malloc(sizeof *b + size);
  if (!b) no_memory();
  b->size = size, b->mark = MARK;
  mos_blocks++, mos_blocks_made++, mos_block_bytes += (int64_t)size;
  return b + 1;
}
void mos_free(void *block, size_t size) {
  block_head *b = (block_head *)block - 1;
  if (b->mark != MARK) mos_stop_text("a block was freed twice, or never made", 0);
  if (b->size != size) mos_stop_text("a block was freed with another size", 0);
  b->mark = 0;
  mos_blocks--, mos_block_bytes -= (int64_t)size;
  free(b);
}
void *mos_realloc(void *block, size_t old_size, size_t size) {
  // Always moves, so that pointers kept by mistake are found.
  void *to = mos_alloc(size);
  memcpy(to, block, old_size < size ? old_size : size);
  mos_free(block, old_size);
  return to;
}
#elif defined(MOS_POOLS)
#include "pools.h"
#else
void *mos_alloc(size_t size) {
  void *block = malloc(size);
  if (MOS_UNLIKELY(!block)) no_memory();
  return block;
}
void *mos_realloc(void *block, size_t old_size, size_t size) {
  MOS_UNUSED(old_size);
  block = realloc(block, size);
  if (MOS_UNLIKELY(!block)) no_memory();
  return block;
}
void mos_free(void *block, size_t size) {
  MOS_UNUSED(size);
  free(block);
}
#endif

// Stopping -----------------------------------------------------------------------------------------------------------

void mos_stop(const char *message, size_t bytes, mos_at at) {
  static bool stopping;
  if (stopping) abort(); // while saying why it stops
  stopping = true;
  const char *file = NULL;
  if (mos_program && at) file = mos_program->files[at >> 20];
  mos_stopped(message, bytes, file, at & 0xFFFFF, mos_turn);
  abort();
}

void mos_stop_text(const char *message, mos_at at) { mos_stop(message, strlen(message), at); }
void mos_stop_overflow(mos_at at) { mos_stop_text("the result is too large for its type", at); }
void mos_stop_zero(mos_at at) { mos_stop_text("division by zero", at); }
void mos_stop_shift(mos_at at) { mos_stop_text("shift by a negative amount or by more bits than there are", at); }
void mos_stop_range(mos_at at) { mos_stop_text("the number is out of range for `int`", at); }

void mos_stop_index(int32_t index, uint32_t count, mos_at at) {
  char text[80] = "index ";
  char *p = text + 6;
  p += mos_write_i64(p, index);
  memcpy(p, " is out of range: there are ", 28), p += 28;
  p += mos_write_u64(p, count);
  memcpy(p, " items", 6), p += 6;
  mos_stop(text, (size_t)(p - text), at);
}
