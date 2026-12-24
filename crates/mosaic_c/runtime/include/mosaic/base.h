// What every other header needs: compiler differences, memory, counting owners, and stopping.
#ifndef MOSAIC_BASE_H
#define MOSAIC_BASE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

// MOS_NO_BUILTINS makes GCC and Clang use the code meant for other compilers, so that it can be tested.
#if (defined(__GNUC__) || defined(__clang__)) && !defined(MOS_NO_BUILTINS)
#define MOS_BUILTINS 1
#endif

#if defined(__GNUC__) || defined(__clang__)
#define MOS_INLINE static inline __attribute__((unused))
#define MOS_LOCAL static __attribute__((unused))
#define MOS_COLD __attribute__((cold, noinline))
#define MOS_NOINLINE __attribute__((noinline))
#define MOS_NORETURN __attribute__((noreturn))
#define MOS_LIKELY(x) __builtin_expect(!!(x), 1)
#define MOS_UNLIKELY(x) __builtin_expect(!!(x), 0)
#define MOS_UNREACHABLE() __builtin_unreachable()
#elif defined(_MSC_VER)
#define MOS_INLINE static __inline
#define MOS_LOCAL static
#define MOS_COLD __declspec(noinline)
#define MOS_NOINLINE __declspec(noinline)
#define MOS_NORETURN __declspec(noreturn)
#define MOS_LIKELY(x) (x)
#define MOS_UNLIKELY(x) (x)
#define MOS_UNREACHABLE() __assume(0)
#pragma warning(disable : 4100 4127 4200 4204 4505 4702) // unused parameters, constant conditions, `x[]`, …
#else
#define MOS_INLINE static inline
#define MOS_LOCAL static
#define MOS_COLD
#define MOS_NOINLINE
#define MOS_NORETURN
#define MOS_LIKELY(x) (x)
#define MOS_UNLIKELY(x) (x)
#define MOS_UNREACHABLE() ((void)0)
#endif

// `case` labels that are entered from above on purpose.
#if defined(__clang__) && __clang_major__ >= 10
#define MOS_FALLTHROUGH __attribute__((fallthrough))
#elif defined(__GNUC__) && __GNUC__ >= 7 && !defined(__clang__)
#define MOS_FALLTHROUGH __attribute__((fallthrough))
#else
#define MOS_FALLTHROUGH ((void)0)
#endif

#define MOS_UNUSED(x) ((void)(x))

// Sources ------------------------------------------------------------------------------------------------------------

// A place in the source: the number of a file in `mos_app.files`, and a line.
typedef uint32_t mos_at;
#define MOS_AT(file, line) ((mos_at)(file) << 20 | (mos_at)(line))

// Memory -------------------------------------------------------------------------------------------------------------
// Everything that programs and the runtime library share is allocated here. Sizes are given back when freeing, so an
// allocator needs no headers of its own. Blocks are aligned for `double` and pointers.

void *mos_alloc(size_t size); // never null: stops the program when there is no memory
void *mos_realloc(void *block, size_t old_size, size_t size);
void mos_free(void *block, size_t size);

// Owners -------------------------------------------------------------------------------------------------------------
// Everything counted starts with a `uint32_t`: how many owners it has. MOS_STATIC is never counted or freed.

#define MOS_STATIC UINT32_MAX

// Adds an owner.
MOS_INLINE void mos_keep(const void *block) {
  uint32_t *owners = (uint32_t *)block, n = *owners;
  if (n != MOS_STATIC) *owners = n + 1;
}
MOS_INLINE void mos_keep_some(const void *block) {
  if (block) mos_keep(block);
}
// Takes an owner away. True when it was the last one, and the caller must free the block.
MOS_INLINE bool mos_left(const void *block) {
  uint32_t *owners = (uint32_t *)block, n = *owners;
  if (MOS_LIKELY(n - 2 < MOS_STATIC - 2)) { // more than one owner, and counted
    *owners = n - 1;
    return false;
  }
  return n == 1;
}

// How a list, map or box handles what is in it: the size, and functions that add or remove an owner for `count` neighbors.
// Without functions the bytes are all there is.
typedef struct mos_type {
  uint32_t size;
  void (*keep)(const void *items, uint32_t count);
  void (*drop)(void *items, uint32_t count);
} mos_type;

// Stopping -----------------------------------------------------------------------------------------------------------
// Each ends the program with a message, the place in the source, and the number of the turn. Checks jump to them, so a
// check costs one compare, one branch and a call that never returns.

MOS_NORETURN MOS_COLD void mos_stop(const char *message, size_t bytes, mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_overflow(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_zero(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_shift(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_range(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_index(int32_t index, uint32_t count, mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_text(const char *message, mos_at at); // for messages known when compiling

// Optionals of plain values ------------------------------------------------------------------------------------------

// `T?` when T has no spare value.
#define MOS_OPTIONAL(Name, T) \
  typedef struct Name { \
    T value; \
    bool has; \
  } Name

MOS_OPTIONAL(mos_opt_i32, int32_t);
MOS_OPTIONAL(mos_opt_i64, int64_t);
MOS_OPTIONAL(mos_opt_u32, uint32_t); // `char?` and `Color?`
MOS_OPTIONAL(mos_opt_f64, double);
// `bool?` is a `uint8_t` with 2 for `none`, and enums without payloads use MOS_NO_CASE.
#define MOS_NO_BOOL 2
#define MOS_NO_CASE UINT8_MAX

// Hashes -------------------------------------------------------------------------------------------------------------
// 32 bits, the same on every target. Never 0, which maps use for removed entries.

MOS_INLINE uint32_t mos_hash_u64(uint64_t x) {
  x *= UINT64_C(0x9E3779B97F4A7C15);
  uint32_t h = (uint32_t)(x >> 32) ^ (uint32_t)(x >> 15);
  return h + (h == 0);
}
MOS_INLINE uint32_t mos_hash_u32(uint32_t x) { return mos_hash_u64(x); }
// The hash of several things in a row, starting from any hash.
MOS_INLINE uint32_t mos_hash_and(uint32_t h, uint32_t next) {
  return mos_hash_u64((uint64_t)h << 32 | next);
}
MOS_INLINE uint32_t mos_hash_f64(double x) {
  uint64_t bits;
  x += 0.0; // -0.0 equals 0.0
  memcpy(&bits, &x, sizeof bits);
  return mos_hash_u64(bits ^ bits >> 32);
}

#endif
