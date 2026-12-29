// Everything that generated code needs.
#ifndef MOSAIC_PROGRAM_H
#define MOSAIC_PROGRAM_H

#include "../mosaic.h"
#include "fn.h"
#include "foreign.h"
#include "inst.h"
#include "json.h"
#include "map.h"
#include "work.h"
#if defined(MOS_LIBRARY)
#include "library.h"
#endif
#if defined(MOS_TESTS)
#include "test.h"
#endif

// What a program says on purpose, such as `x == x` or a constant that isn't used, is no mistake in its C.
#if defined(__clang__)
#pragma clang diagnostic ignored "-Wtautological-compare"
#pragma clang diagnostic ignored "-Wunused-const-variable"
#pragma clang diagnostic ignored "-Wtautological-constant-compare"
#pragma clang diagnostic ignored "-Wtautological-constant-out-of-range-compare"
#elif defined(__GNUC__) && __GNUC__ >= 6
#pragma GCC diagnostic ignored "-Wtautological-compare"
#pragma GCC diagnostic ignored "-Wunused-const-variable"
#pragma GCC diagnostic ignored "-Wbool-compare"
#pragma GCC diagnostic ignored "-Wtype-limits"
#pragma GCC diagnostic ignored "-Wstringop-overflow" // for a push to `mos_no_items`, which never has room: GCC doesn't see that
#endif

typedef mos_canvas *mos_canvas_at; // what the program passes on while it paints

#if defined(MOS_COUNT_BLOCKS)
extern int64_t mos_blocks, mos_block_bytes, mos_blocks_made;
#endif

#endif
