// What the tests share: checks, random numbers that are the same everywhere, and a running hash of everything that was seen.
#ifndef TEST_H
#define TEST_H

#include <stdio.h>
#include <stdlib.h>

#include "fake_scene.h"
#include "mosaic/program.h"

MOS_LOCAL uint64_t random_state = 1;
MOS_LOCAL uint64_t random_u64(void) { // splitmix64
  uint64_t z = random_state += UINT64_C(0x9E3779B97F4A7C15);
  z = (z ^ z >> 30) * UINT64_C(0xBF58476D1CE4E5B9);
  z = (z ^ z >> 27) * UINT64_C(0x94D049BB133111EB);
  return z ^ z >> 31;
}
MOS_LOCAL uint32_t below(uint32_t n) { return (uint32_t)((random_u64() >> 32) * n >> 32); }

MOS_LOCAL uint64_t seen = UINT64_C(0xcbf29ce484222325);
MOS_LOCAL void see(const void *data, size_t bytes) {
  for (size_t i = 0; i < bytes; i++) seen = (seen ^ ((const unsigned char *)data)[i]) * UINT64_C(0x100000001b3);
}
MOS_LOCAL void see_number(uint64_t x) {
  for (int i = 0; i < 8; i++, x >>= 8) seen = (seen ^ (x & 255)) * UINT64_C(0x100000001b3);
}
MOS_LOCAL void see_text(mos_str s) {
  see_number(s->bytes), see_number(s->chars);
  see(s->text, s->bytes);
}
// Prints what was seen since the last time, so that a difference between two targets is found close to its cause.
MOS_LOCAL void report(const char *what) {
  printf("%-28s %08x%08x\n", what, (unsigned)(seen >> 32), (unsigned)seen);
  seen = UINT64_C(0xcbf29ce484222325);
}

#define CHECK(condition, ...) \
  do { \
    if (!(condition)) { \
      printf("%s:%d: ", __FILE__, __LINE__); \
      printf(__VA_ARGS__); \
      printf("\n"), fflush(stdout); \
      exit(1); \
    } \
  } while (0)

#if defined(MOS_COUNT_BLOCKS)
#define NO_BLOCKS_LEFT() CHECK(mos_blocks == 0, "%d blocks were not freed", (int)mos_blocks)
#else
#define NO_BLOCKS_LEFT() ((void)0)
#endif

#endif
