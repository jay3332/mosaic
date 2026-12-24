// `Lanes<T>` of kernels: 16 values at once on every processor, and 32 on those with AVX2.
//
// `mos_lanes16_i32` are 16 numbers, also where a register has fewer: the compiler uses several then. `mos_lanes16_min_u8(x, y)` works on each lane.
// The same is there with 32 for functions with MOS_WIDE_LANES. A function on lanes is always inline, so none of these values is ever an argument.
#ifndef MOSAIC_LANES_H
#define MOSAIC_LANES_H

#include "num.h"

#if defined(MOS_BUILTINS)
#define MOS_VECTORS 1
#pragma GCC diagnostic ignored "-Wpsabi" // about functions with vectors that aren't inline: there are none
#define MOS_LANES static inline __attribute__((always_inline, unused))
#define MOS_LANES_LOOP static __attribute__((noinline))
#if defined(__x86_64__) && !defined(MOS_NARROW)
#define MOS_WIDE 1
#define MOS_WIDE_LANES static inline __attribute__((always_inline, unused, target("avx2")))
#define MOS_WIDE_LOOP static __attribute__((noinline, target("avx2")))
MOS_INLINE bool mos_has_avx2(void) { return __builtin_cpu_supports("avx2"); }
#endif
#else
#define MOS_LANES static inline
#define MOS_LANES_LOOP static
#endif

MOS_INLINE int32_t mos_lanes_shift(int32_t by, uint32_t bits, mos_at at) {
  if (MOS_UNLIKELY((uint32_t)by >= bits)) mos_stop_shift(at);
  return by;
}

#define MOS_N 16
#define MOS_L(name) mos_lanes16_##name
#define MOS_EACH_LANE MOS_LANES
#include "lanes_n.h"
#undef MOS_N
#undef MOS_L
#undef MOS_EACH_LANE

#if defined(MOS_WIDE)
#define MOS_N 32
#define MOS_L(name) mos_lanes32_##name
#define MOS_EACH_LANE MOS_WIDE_LANES
#include "lanes_n.h"
#undef MOS_N
#undef MOS_L
#undef MOS_EACH_LANE
#endif

#endif
