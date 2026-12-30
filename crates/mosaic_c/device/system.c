// What programs ask of a system, where a chip has a short answer or none. Only what a program uses gets into its flash.
#include <math.h>
#include <string.h>

#include "board.h"
#include "mosaic/program.h"

double mos_time(void) { return board_ms(); }
double mos_clock_now(void) { return board_ms(); } // no clock on the wall

// SplitMix64. Without a seed of the board, only the time at which a number is asked for makes it another one after each start.
static uint64_t chance;
void mcu_random(uint32_t seed) { chance = (chance ^ seed) * UINT64_C(0xD1342543DE82EF95) + 1; }
double mos_random_float(void) {
  chance += UINT64_C(0x9E3779B97F4A7C15) + board_ms();
  uint64_t z = chance;
  z = (z ^ z >> 30) * UINT64_C(0xBF58476D1CE4E5B9);
  z = (z ^ z >> 27) * UINT64_C(0x94D049BB133111EB);
  return (double)((z ^ z >> 31) >> 11) / 9007199254740992.0;
}

// Another window covers the first one, and nobody closes that.
bool mos_window_of_app(int32_t number) { return MOS_UNUSED(number), false; }
void mos_window_closing(mos_op *op, mos_node inside) { MOS_UNUSED(op), MOS_UNUSED(inside); }
void mos_window_set_title(mos_node inside, mos_str title) { MOS_UNUSED(inside), MOS_UNUSED(title); }
void mos_haptics_tap(uint8_t tap) { MOS_UNUSED(tap); } // nothing to feel
mos_str mos_system_platform(void) { return mos_str_ascii("device", 6); }
mos_str mos_system_language(void) { return mos_str_ascii("en", 2); }
bool mos_page_is_on_apple(void) { return false; }
void mos_print(mos_str line) { MOS_UNUSED(line); }
void mos_warned(const char *code, const char *message, const char *file, uint32_t line) { MOS_UNUSED(code), MOS_UNUSED(message), MOS_UNUSED(file), MOS_UNUSED(line); }
void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn) {
  MOS_UNUSED(file), MOS_UNUSED(line), MOS_UNUSED(turn);
  board_stop(code, message, bytes);
}

#ifdef MCU_ALONE
void abort(void) { board_stop("abort", "the core gave up", 16); }

// Those of the small C library go byte by byte.
typedef uint32_t MOS_ALIASES word;
void *memset(void *to, int with, size_t bytes) {
  char *p = to;
  for (; (uintptr_t)p & 3 && bytes; bytes--) *p++ = (char)with;
  for (uint32_t four = (uint8_t)with * 0x01010101u; bytes >= 4; bytes -= 4, p += 4) *(word *)(void *)p = four;
  while (bytes--) *p++ = (char)with;
  return to;
}
void *memcpy(void *restrict to, const void *restrict from, size_t bytes) {
  char *p = to;
  const char *q = from;
  if (!(((uintptr_t)p | (uintptr_t)q) & 3)) {
    for (; bytes >= 4; bytes -= 4, p += 4, q += 4) *(word *)(void *)p = *(const word *)(const void *)q;
  }
  while (bytes--) *p++ = *q++;
  return to;
}
#endif

// Nothing is kept: a board would bring a place in its flash.
mos_str mos_storage_get(mos_str key) { return MOS_UNUSED(key), NULL; }
void mos_storage_set(mos_str key, mos_str value) { MOS_UNUSED(key), MOS_UNUSED(value); }
void mos_storage_remove(mos_str key) { MOS_UNUSED(key); }

// Letters beyond ASCII stay as they are.
mos_str mos_unicode_upper(mos_str s) { return mos_str_keep(s); }
mos_str mos_unicode_lower(mos_str s) { return mos_str_keep(s); }
bool mos_unicode_is_letter(mos_char c) { return c >= 0xC0; }
void mos_image_free(mos_image image) { MOS_UNUSED(image); }
void mos_op_dropped(mos_op *op) { MOS_UNUSED(op); }
