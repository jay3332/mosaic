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
  uint64_t id;    // the same words as in every other call with this number, or 0 for a list that nobody keeps
} mos_card_arg;

// Whether the card should be asked for so many items. The time until `mos_card_over` is done belongs to the card.
bool mos_card_wants(const mos_card_kernel *kernel, uint32_t count);
// Waits for the card. False if it hasn't done it: then the processor does, and finds out where the kernel stops, if it does. `is_left` says whether nobody
// waits for the work any more. The card keeps the result with the number `id`, if that isn't 0.
bool mos_card_over(const mos_card_kernel *kernel, const mos_card_arg *args, uint32_t count, uint32_t *out, uint64_t id, bool (*is_left)(void));
// A new number for a list, and the end of one: nobody has the list any more, or it is changed.
uint64_t mos_card_id(void);
void mos_card_forget(uint64_t id);
// So long it took on the processor.
void mos_card_took(const mos_card_kernel *kernel, uint32_t count, uint64_t ns);
// How many results of so many are compared with those of the processor while a program is developed.
uint32_t mos_card_checks(uint32_t count);
// The first word that is something else than the kernel allows, or UINT32_MAX.
uint32_t mos_card_differs(const mos_card_kernel *kernel, const uint32_t *made, const uint32_t *right, uint32_t count);

#ifdef __cplusplus
}
#endif

// Lists that are smaller are sent each time, and a work has so many bytes of them at most.
#define MOS_CARD_SMALL ((size_t)1 << 16)
#define MOS_CARD_MOST ((size_t)1 << 28)

MOS_LOCAL void mos_card_release(mos_holds *holds, uint32_t at) {
  mos_held held = holds->at[at];
  holds->size -= held.size;
  holds->count--;
  for (uint32_t i = at; i < holds->count; i++) holds->at[i] = holds->at[i + 1];
  mos_card_forget(held.id);
  if (!held.was_used) holds->wasted[held.is_result]++;
  if (mos_left(held.list)) mos_free(held.list, held.size);
}
// Gives up those that nobody else has any more, before a call.
MOS_LOCAL void mos_card_sweep(void) {
  mos_holds *holds = mos_on_card;
  if (!holds) return;
  for (uint32_t i = holds->count; i-- > 0;) {
    holds->at[i].is_needed = false;
    if (mos_is_only(holds->at[i].list)) mos_card_release(holds, i);
  }
}
// The number of a list with these items, each of which has so many words. 0 if it isn't kept.
MOS_LOCAL uint64_t mos_card_hold(const void *items, uint32_t words, bool is_result) {
  mos_holds *holds = mos_on_card;
  mos_list *list = (mos_list *)(uintptr_t)items - 1;
  size_t size = sizeof(mos_list) + (size_t)list->room * words * 4;
  if (!holds || size < MOS_CARD_SMALL || size > MOS_CARD_MOST) return 0;
  for (uint32_t i = 0; i < holds->count; i++) {
    mos_held *held = &holds->at[i];
    if (held->list != list) continue;
    held->was_used = held->is_needed = true, holds->wasted[held->is_result] = 0;
    return held->id;
  }
  // A list that is kept and changed is copied for nothing. Where that goes on, only few are tried.
  uint32_t *wasted = &holds->wasted[is_result];
  if (*wasted >= 3 && (*wasted)++ % 16 != 0) return 0;
  while (holds->count == sizeof holds->at / sizeof *holds->at || holds->size + size > MOS_CARD_MOST) {
    uint32_t oldest = 0;
    while (oldest < holds->count && holds->at[oldest].is_needed) oldest++;
    if (oldest == holds->count) return 0;
    mos_card_release(holds, oldest);
  }
  mos_keep(list);
  uint64_t id = mos_card_id();
  holds->at[holds->count++] = (mos_held){list, id, size, is_result, false, true};
  holds->size += size;
  holds->forget = mos_card_forget;
  return id;
}

MOS_INLINE bool mos_card_is_left(void) { return MOS_STACK_END == MOS_ALL_STACK; }
// The result of an item is something else on the card.
MOS_NORETURN MOS_COLD MOS_LOCAL void mos_card_stop(const mos_card_kernel *kernel, uint32_t item, mos_at at) {
  char text[200];
  int size = snprintf(text, sizeof text, "a graphics card gives something else than the reference of `%.80s` for item %u", kernel->name, (unsigned)item);
  mos_stop("kernel.refuted", text, (size_t)size, at);
}
#endif
#endif
