// Kernels with `impl gpu` on a graphics card. Only programs that have one in a work include this. The functions are in `kernels.rs` of `mosaic_rt`, with
// its feature `kernels`.
#ifndef MOSAIC_CARD_H
#define MOSAIC_CARD_H

#include <stdio.h>

#include "work.h"

#if defined(MOS_THREADS)
#ifdef __cplusplus
extern "C" {
#endif

// One of these for each kernel and each choice of parameters that are lists. Values are words with 32 bits, in the order of `mosaic_shader::Kernel`.
typedef struct mos_card_kernel {
  const void *code; // SPIR-V, or a text for Metal
  uint32_t size;    // of that, in bytes
  uint32_t within;  // how many units in the last place a number may be off, or 0 if all results have to be the same
  uint64_t floats;  // which words of a result are of type `float32`: bit 0 is the first one
  const char *name;
  uint8_t result; // how many words a result has
  uint8_t args;
} mos_card_kernel;

enum { MOS_CARD_EACH, MOS_CARD_SAME, MOS_CARD_WHOLE };
typedef struct mos_card_arg {
  const uint32_t *words;
  uint32_t count; // of items
  uint8_t size;   // words of an item
  uint8_t kind;   // MOS_CARD_…
} mos_card_arg;

// Whether the card should be asked for so many items. The time until `mos_card_over` is done belongs to the card.
bool mos_card_wants(const mos_card_kernel *kernel, uint32_t count);
// Waits for the card. False if it hasn't done it: then the processor does, and finds out where the kernel stops, if it does. `is_left` says whether nobody
// waits for the work any more.
bool mos_card_over(const mos_card_kernel *kernel, const mos_card_arg *args, uint32_t count, uint32_t *out, bool (*is_left)(void));
// So long it took on the processor.
void mos_card_took(const mos_card_kernel *kernel, uint32_t count, uint64_t ns);
// How many results of so many are compared with those of the processor while a program is developed.
uint32_t mos_card_checks(uint32_t count);
// The first word that is something else than the kernel allows, or UINT32_MAX.
uint32_t mos_card_differs(const mos_card_kernel *kernel, const uint32_t *made, const uint32_t *right, uint32_t count);

#ifdef __cplusplus
}
#endif

MOS_INLINE bool mos_card_is_left(void) { return MOS_STACK_END == MOS_ALL_STACK; }
// The result of an item is something else on the card.
MOS_NORETURN MOS_COLD MOS_LOCAL void mos_card_stop(const mos_card_kernel *kernel, uint32_t item, mos_at at) {
  char text[200];
  int size = snprintf(text, sizeof text, "a graphics card gives something else than the reference of `%.80s` for item %u", kernel->name, (unsigned)item);
  mos_stop("kernel.refuted", text, (size_t)size, at);
}
#endif
#endif
