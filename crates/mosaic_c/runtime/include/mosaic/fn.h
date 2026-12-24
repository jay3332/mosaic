// Function values: one pointer to a counted block with the function and what it captured.
#ifndef MOSAIC_FN_H
#define MOSAIC_FN_H

#include "base.h"

typedef struct mos_fn {
  uint32_t owners;
  uint32_t size;        // of the whole block
  void (*drop)(void *); // releases the captures; null when they are plain
} mos_fn;

void mos_fn_free(mos_fn *fn); // it has no owner any more

// A type of functions: MOS_FN(fn_int_bool, bool, int32_t) for `(int) -> bool`, called with `f->call(f, 3)`. A closure is a struct that starts with
// `struct fn_int_bool_data` and goes on with the captures.
#define MOS_FN(Name, R, ...) \
  typedef struct Name##_data { \
    mos_fn head; \
    R (*call)(const struct Name##_data *fn, __VA_ARGS__); \
  } *Name; \
  MOS_FN_OWNERS(Name)
// `() -> R`
#define MOS_FN0(Name, R) \
  typedef struct Name##_data { \
    mos_fn head; \
    R (*call)(const struct Name##_data *fn); \
  } *Name; \
  MOS_FN_OWNERS(Name)
#define MOS_FN_OWNERS(Name) \
  MOS_INLINE Name Name##_keep(Name fn) { \
    mos_keep(fn); \
    return fn; \
  } \
  MOS_INLINE void Name##_drop(Name fn) { \
    if (mos_left(fn)) mos_fn_free(&fn->head); \
  }

// The start of a closure. Without captures it is static: `static const struct fn_int_bool_data is_even = {MOS_FN_STATIC, is_even_call};`
#define MOS_FN_STATIC {MOS_STATIC, 0, NULL}
#define MOS_FN_OWNED(Closure, drop) {1, sizeof(Closure), drop}
// A closure that the callee doesn't keep lives on the stack, and its captures stay borrowed. mos_fn_unkept checks that in test builds.
#define MOS_FN_BORROWED(Closure) {1, sizeof(Closure), NULL}
#if defined(MOS_COUNT_BLOCKS)
#define mos_fn_unkept(fn, at) ((fn)->head.owners == 1 ? (void)0 : mos_stop_text("a function on the stack was kept", at))
#else
#define mos_fn_unkept(fn, at) ((void)0)
#endif

// Moves a closure from the stack to a block of its own.
MOS_INLINE void *mos_fn_new(const void *closure, size_t size) { return memcpy(mos_alloc(size), closure, size); }

#endif
