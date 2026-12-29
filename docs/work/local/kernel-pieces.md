# Kernels on several threads

Status: working
Updated: 2026-12-29 16:42 UTC
Paths: crates/mosaic_c/src/code/kernel.rs, crates/mosaic_c/runtime/{src/work.c,include/mosaic/work.h}, crates/mosaic_c/tests/threads.mos

By the eighth machine, on top of `local/joined`. **Taken from the list:** what was left of step 14 of [cores.md](../../design/cores.md#19-order-of-building): kernels with `over` in a native work use all processors that are free.

## Done

- `f.over(…)` makes its list first, and a function `f_over_part` fills it from one index on. In a work, `mos_run_apart` cuts that like any loop: the first items are done in the work for up to 1 ms, and if the rest takes longer than about 4 ms, it is cut into pieces of 1 ms.
- Pieces have a multiple of 64 items, so only the last one has lanes that aren't full.
- The first stop, with its message and line, is that of one thread. A work that nobody waits for is left between two pieces.
- Only kernels that a work can reach have this, and only if nothing in their items has owners that are counted. In a turn, a kernel runs on one thread as before.
- The interface (`MOS_INTERFACE`) is unchanged.

## Measured

Finished programs, GCC, Linux, 8 threads of a processor with 32, ms for each call:

| | Before | Now |
| --- | --- | --- |
| Mixing 20 million bytes with lanes | 11.4 | 4.8 |
| 100,000 items of about 0.2 µs, without lanes | 21.4 | 4.2 |
| 200,000 kernels for a list with one item | 5.9 | 6.1 |

The first is limited by the memory: the list that it makes is new each time. The last differs by about as much as two runs do.

## How it was tested

- Three cases in `tests/threads.mos`: two kernels after each other with lanes, compared with the same in a turn; kernels inside of a `map` that is cut too; and one that stops in the middle. `works_on_threads` runs them as they are, `works_in_pieces` cut as finely as it can be.
- The tests of kernels, the golden files and the tests of the C core, without the sanitizers of Clang.
- **Only GitHub can say** whether the sanitizers for addresses and races are content.

## Open

- Pages: a kernel in a work of a page runs in one web worker.
- The GPU for kernels in works is [gpu.md](../../design/gpu.md), and not begun.
