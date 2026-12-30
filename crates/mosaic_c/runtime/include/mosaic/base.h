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
#define MOS_ALIASES __attribute__((may_alias)) // of a struct: can be in the place of anything
#define MOS_NORETURN __attribute__((noreturn))
#define MOS_LIKELY(x) __builtin_expect(!!(x), 1)
#define MOS_UNLIKELY(x) __builtin_expect(!!(x), 0)
#define MOS_UNREACHABLE() __builtin_unreachable()
#elif defined(_MSC_VER)
#define MOS_INLINE static __inline
#define MOS_LOCAL static
#define MOS_COLD __declspec(noinline)
#define MOS_NOINLINE __declspec(noinline)
#define MOS_ALIASES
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
#define MOS_ALIASES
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
// A block of zeros for something large, which every thread can make, also where the core has only one. Null when there is no memory, and in tests
// that count blocks. `mos_free` takes it back, on the thread of the program.
void *mos_alloc_aside(size_t size);
void *mos_realloc(void *block, size_t old_size, size_t size);
void mos_free(void *block, size_t size);

// Owners -------------------------------------------------------------------------------------------------------------
// Everything counted starts with a `uint32_t`: how many owners it has. MOS_STATIC is never counted or freed.

#define MOS_STATIC UINT32_MAX

#if defined(MOS_THREADS)
// For programs with several threads. A block belongs to one thread, which counts as below, until `mos_mark` marks it. From then on any thread
// can have owners of it, they count with atomics, and nobody changes the block, not even an only owner. What a marked block reaches is marked
// too, or static. Counts up to 2^31 are possible, also without a mark.
#if !defined(__GNUC__) && !defined(__clang__)
#error "MOS_THREADS needs the atomics of GCC or Clang"
#endif
#define MOS_PER_THREAD _Thread_local
#define MOS_MARKED (UINT32_C(1) << 31)

MOS_INLINE uint32_t mos_owners(const void *block) { return __atomic_load_n((const uint32_t *)block, __ATOMIC_RELAXED); }

void mos_keep_marked(uint32_t *owners);
MOS_INLINE void mos_keep(const void *block) {
  uint32_t *owners = (uint32_t *)block, n = mos_owners(block);
  if (MOS_LIKELY(n < MOS_MARKED)) __atomic_store_n(owners, n + 1, __ATOMIC_RELAXED);
  else if (n != MOS_STATIC) mos_keep_marked(owners);
}
bool mos_left_marked(uint32_t *owners); // for a block that is marked or static
MOS_INLINE bool mos_left(const void *block) {
  uint32_t *owners = (uint32_t *)block, n = mos_owners(block);
  if (MOS_LIKELY(n - 2 < MOS_MARKED - 2)) {
    __atomic_store_n(owners, n - 1, __ATOMIC_RELAXED);
    return false;
  }
  return n == 1 || mos_left_marked(owners);
}

// What a work has made that runs on this thread, or a thread that helps one; null for the window. See own.h.
typedef struct mos_own mos_own;
extern MOS_PER_THREAD mos_own *mos_mine;
void mos_own_marked(const void *block);
mos_own *mos_own_begin(mos_own *helps); // from now on, this thread makes blocks for a new one: of a work, or of a thread that helps one
void mos_own_rest(void); // and now it doesn't any more
void mos_own_helped(mos_own *own, mos_own **helped); // puts one that rests to the others, on any thread
void mos_own_join(mos_own **helped); // this thread takes over what they have
void mos_own_unmark(void); // nobody helps any more: what was marked for that belongs to this thread alone again
void mos_own_keep(mos_own *own); // for a work that has run: all that it has made stays, and what it was given gets its new owners
void mos_own_drop(mos_own *own); // or everything goes, as if it had never run

// Marks a block, before another thread gets to know it. True if it wasn't marked or static, and the caller has to mark what is in it.
MOS_INLINE bool mos_mark(const void *block) {
  uint32_t n = mos_owners(block);
  if (n >= MOS_MARKED) return false;
  __atomic_store_n((uint32_t *)block, n | MOS_MARKED, __ATOMIC_RELAXED);
  if (MOS_UNLIKELY(mos_mine != NULL)) mos_own_marked(block);
  return true;
}

// The thread that called `mos_start`.
extern MOS_PER_THREAD bool mos_is_main;

// Gives the free blocks of a thread to the others. A thread calls it before it ends or rests, and can go on afterwards.
void mos_thread_ends(void);
#else
#define MOS_PER_THREAD

MOS_INLINE uint32_t mos_owners(const void *block) { return *(const uint32_t *)block; }

// Adds an owner.
MOS_INLINE void mos_keep(const void *block) {
  uint32_t *owners = (uint32_t *)block, n = *owners;
  if (n != MOS_STATIC) *owners = n + 1;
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
#endif

MOS_INLINE void mos_keep_some(const void *block) {
  if (block) mos_keep(block);
}
// Whether the caller, who is an owner, is the only one and may change the block.
MOS_INLINE bool mos_is_only(const void *block) { return mos_owners(block) == 1; }

// Gives up an owner of a block that had others a moment ago, and was copied for that reason. With threads they can have gone since then.
#if defined(MOS_THREADS)
#define mos_others_have(block, how, free) (mos_left(block) ? free(block, how) : (void)0)
#else
#define mos_others_have(block, how, free) (mos_left(block) ? MOS_UNREACHABLE() : (void)0)
#endif

// How a list, map or box handles what is in it: the size, and functions that add or remove an owner for `count` neighbors.
// Without functions the bytes are all there is.
typedef struct mos_type {
  uint32_t size;
  void (*keep)(const void *items, uint32_t count);
  void (*drop)(void *items, uint32_t count);
} mos_type;

// A type made of others has `T_keep(const T *)` and `T_drop(T *)`, which do the same for each part. This makes `T_type` out of them.
#define MOS_TYPE(T) \
  MOS_LOCAL void T##_keep_all(const void *items, uint32_t count) { \
    for (const T *x = (const T *)items; count > 0; count--) T##_keep(x++); \
  } \
  MOS_LOCAL void T##_drop_all(void *items, uint32_t count) { \
    for (T *x = (T *)items; count > 0; count--) T##_drop(x++); \
  } \
  static const mos_type T##_type = {sizeof(T), T##_keep_all, T##_drop_all};

// For the same types: `T_copy(&x)` gives another owner of everything in a value, and `T_set(&slot, value)` stores one that is given.
#define MOS_COPIES(T) \
  MOS_INLINE T T##_copy(const T *x) { \
    T##_keep(x); \
    return *x; \
  } \
  MOS_INLINE void T##_set(T *slot, T value) { \
    T old = *slot; \
    *slot = value; \
    T##_drop(&old); \
  }

// `T?` for a type that is a pointer, where null is `none`. Declare T_keep and T_drop before.
#define MOS_SOME(Name) \
  MOS_INLINE Name Name##_keep_some(Name x) { \
    mos_keep_some(x); \
    return x; \
  } \
  MOS_INLINE void Name##_drop_some(Name x) { \
    if (x) Name##_drop(x); \
  } \
  MOS_INLINE void Name##_set_some(Name *slot, Name value) { \
    Name old = *slot; \
    *slot = value; \
    Name##_drop_some(old); \
  }

// Frees a block whose contents can lead to others of its kind, however deep they are inside each other: calls `free(block, how)` at once, or later when
// too many such calls are active already, because each needs a piece of the stack.
typedef void mos_freeing(void *block, const void *how);
void mos_free_deep(void *block, const void *how, mos_freeing *free);

// A counted box for a part of a type that contains itself, such as `indirect` cases of an enum. Declare T_keep and T_drop before.
#define MOS_BOX(Name, T) \
  typedef struct Name##_data { \
    uint32_t owners; \
    T value; \
  } *Name; \
  MOS_INLINE Name Name##_new(const T *given) { \
    Name b = (Name)mos_alloc(sizeof *b); \
    b->owners = 1; \
    b->value = *given; \
    return b; \
  } \
  MOS_INLINE Name Name##_keep(Name b) { \
    mos_keep(b); \
    return b; \
  } \
  MOS_LOCAL void Name##_free(void *block, const void *how) { \
    MOS_UNUSED(how); \
    T##_drop(&((Name)block)->value); \
    mos_free(block, sizeof(struct Name##_data)); \
  } \
  MOS_INLINE void Name##_drop(Name b) { \
    if (mos_left(b)) mos_free_deep(b, NULL, Name##_free); \
  } \
  MOS_INLINE void Name##_set(Name *slot, Name value) { \
    Name old = *slot; \
    *slot = value; \
    Name##_drop(old); \
  } \
  /* What is in it, to change, after making the slot its only owner. */ \
  MOS_INLINE T *Name##_change(Name *slot) { \
    Name b = *slot; \
    if (!mos_is_only(b)) { \
      T##_keep(&b->value); \
      *slot = Name##_new(&b->value); \
      Name##_drop(b); \
    } \
    return &(*slot)->value; \
  }

// Stopping -----------------------------------------------------------------------------------------------------------
// Each ends the program with a code of appendix E of the specification, a message, the place in the source, and the number of the turn. Checks
// jump to them, so a check costs one compare, one branch and a call that never returns.

MOS_NORETURN MOS_COLD void mos_stop(const char *code, const char *message, size_t bytes, mos_at at);
// The same for a message in a block of its own, whose owner this ends. It makes a difference where a stop is caught, and the program goes on.
MOS_NORETURN MOS_COLD void mos_stop_giving(const char *code, const char *message, size_t bytes, void *block, size_t size, mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_text(const char *code, const char *message, mos_at at); // for messages known when compiling
MOS_NORETURN MOS_COLD void mos_stop_memory(void);
MOS_NORETURN MOS_COLD void mos_stop_overflow(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_zero(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_shift(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_range(double x, mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_deep(mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_index(int32_t index, uint32_t count, mos_at at);
MOS_NORETURN MOS_COLD void mos_stop_counts(uint32_t first, uint32_t other, mos_at at); // lists for a kernel that aren't equally long

// At the start of functions that can call themselves, also through others: stops before the stack is full. The library sets the lowest address that
// may be used, with some room left for itself; without it nothing is checked. In WebAssembly this is the stack in memory, which starts at `__stack_low`
// and is for arrays and what has an address: the engine keeps the rest and stops the program itself. Link with `--stack-first`, because otherwise
// calls that are too deep and not checked write over the data of the program.
extern MOS_PER_THREAD const char *mos_stack_end;
void mos_stack_ends(const char *end); // says it for the thread that calls
// The first call of a new thread. Without MOS_THREADS only functions of C run there, and `mos_stack_end` stays that of the program.
void mos_thread_begins(const char *stack_end);
#if defined(MOS_THREADS)
// When nobody waits for a work any more, the window says to its threads that their stacks end here. So each check of the depth fails, too.
#define MOS_ALL_STACK ((const char *)UINTPTR_MAX)
#define MOS_STACK_END __atomic_load_n(&mos_stack_end, __ATOMIC_RELAXED)
MOS_NORETURN MOS_COLD void mos_leave(void); // goes back to where the work began, or the piece of one
// In loops that works can reach: leaves a work for which nobody waits any more.
#define MOS_LOOK() \
  do { \
    if (MOS_UNLIKELY(MOS_STACK_END == MOS_ALL_STACK)) mos_leave(); \
  } while (0)
#else
#define MOS_STACK_END mos_stack_end
#define MOS_LOOK() ((void)0)
#endif
#if defined(__GNUC__) || defined(__clang__)
#define MOS_CHECK_DEPTH(at) \
  do { \
    if (MOS_UNLIKELY((const char *)__builtin_frame_address(0) < MOS_STACK_END)) mos_stop_deep(at); \
  } while (0)
#elif defined(_MSC_VER)
#define MOS_CHECK_DEPTH(at) \
  do { \
    char here; \
    if ((const char *)&here < mos_stack_end) mos_stop_deep(at); \
  } while (0)
#else
#define MOS_CHECK_DEPTH(at) ((void)0)
#endif

// A condition of a refinement type that could stop: then the value isn't of the type, and the program goes on. Makes `Name(x)` out of `condition(x)`.
#if defined(__wasm__)
#define MOS_TRY(Name, T, condition) \
  MOS_LOCAL bool Name(T x) { return condition(x); }
#else
#include <setjmp.h>
#if defined(MOS_THREADS)
// A stop on another thread is kept, and the program stops when the work arrives.
typedef struct mos_stop_kept {
  jmp_buf goal;
  const char *code;
  char *message; // made with malloc
  size_t bytes;
  mos_at at;
  bool is_left; // it was no stop: nobody waits any more
} mos_stop_kept;
extern MOS_PER_THREAD mos_stop_kept *mos_stop_keeps; // null where a stop ends the program
#endif
extern MOS_PER_THREAD jmp_buf *mos_trying; // where a stop goes on; null when it ends the program
#define MOS_TRY(Name, T, condition) \
  MOS_LOCAL bool Name(T x) { \
    jmp_buf here, *outer = mos_trying; \
    volatile bool is_true = false; \
    mos_trying = &here; \
    if (setjmp(here) == 0) is_true = condition(x); \
    mos_trying = outer; \
    return is_true; \
  }
#endif
// Around code that could stop: then the program goes on behind it, and what the code would have set stays as it was.
#if defined(__wasm__)
#define MOS_ATTEMPT_BEGIN {
#define MOS_ATTEMPT_END }
#else
#define MOS_ATTEMPT_BEGIN { jmp_buf attempt, *around = mos_trying; mos_trying = &attempt; if (setjmp(attempt) == 0) {
#define MOS_ATTEMPT_END } mos_trying = around; }
#endif

// Optionals of plain values ------------------------------------------------------------------------------------------

// `T?` when T has no spare value.
#define MOS_OPTIONAL(Name, T) \
  typedef struct Name { \
    T value; \
    bool has; \
  } Name

MOS_OPTIONAL(mos_opt_i8, int8_t);
MOS_OPTIONAL(mos_opt_i16, int16_t);
MOS_OPTIONAL(mos_opt_i32, int32_t);
MOS_OPTIONAL(mos_opt_i64, int64_t);
MOS_OPTIONAL(mos_opt_u8, uint8_t);
MOS_OPTIONAL(mos_opt_u16, uint16_t);
MOS_OPTIONAL(mos_opt_u32, uint32_t); // `char?` and `Color?` too
MOS_OPTIONAL(mos_opt_u64, uint64_t);
MOS_OPTIONAL(mos_opt_f64, double);
// `bool?` is a `uint8_t` with 2 for `none`, and enums without payloads use MOS_NO_CASE.
#define MOS_NO_BOOL 2
#define MOS_NO_CASE UINT8_MAX

// Two types that were written by hand after the same declaration in Mosaic.
#define MOS_SAME_LAYOUT(A, B) _Static_assert(sizeof(A) == sizeof(B), #A " and " #B " must be the same")

// Hashes -------------------------------------------------------------------------------------------------------------
// 32 bits, the same on every target. Never 0, which maps use for removed entries. Keys that are the same have the same hash.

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
  if (x != x) return 1; // every NaN is the same key
  x += 0.0; // -0.0 equals 0.0
  memcpy(&bits, &x, sizeof bits);
  return mos_hash_u64(bits ^ bits >> 32);
}

#endif
