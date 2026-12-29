# Leaving works that nobody waits for

Status: ready
Updated: 2026-12-29 06:35 UTC
Paths: crates/mosaic_c, docs/design/{cores,low-level}.md

By the eighth machine, on top of `local/joined`. **Taken from the list:** "Leaving a work" in [works.md](works.md#to-do) and [pieces.md](pieces.md#open).

## Done

- **A work that is cancelled is left at its next loop round or call**, and everything that it made is freed. So are its pieces and sorts on other threads. A work that stops after it was cancelled is left in the same way, and nobody hears of the stop.
- **Leaving is a `longjmp` to the beginning of the work**, as a stop already was. The window writes the highest address into the end of the stack of the work's threads. Functions that call themselves compare that anyway, so they pay nothing. Loops got `MOS_LOOK()`:
  - Loops with a call or another loop in them look in each round.
  - Short `while` loops, and short `for` loops over 64-bit numbers, look every 1024 rounds.
  - Short `for` loops with at most 2^31 rounds don't look, because the C compiler can do several of their rounds at once.
- **What a work made** is known by its `mos_own` (`runtime/src/own.h`). The pool of the thread is empty when a work begins, so it is enough to know which chunks and batches it got since then. Large blocks have a head of 16 bytes and are listed.
- **Owners of what a work was given** aren't counted at once. The work adds up the changes, with a number for each place in the pages of memory where such blocks lie, and tells the blocks at its end. If it is left, there is nothing to take back. Its function value holds everything that it was given until then.
- **Functions of C are never jumped over.** A work never gives C a function, so C is never between the beginning of a work and a place that looks. Handles that a work made are closed when it is left, the newest first.
- **Constants that are computed when they are first needed** are now made on the window's thread before a work begins that can reach them. Before, by reading the code, two works could make one at the same time. It would also have been freed with the work that made it.
- `mosaic.h` and `MOS_INTERFACE` are as they were.

**Why no arena,** as [cores.md 4](../../design/cores.md) had it: the pools already are one. They only had to be told apart from what the thread had before. A second allocator would have made each block of a work slower or the core larger, and the result would have had to be copied out of it or keep it.

**Found on the way:**

- With threads, a pool that found the store of free memory busy got a new chunk each time. In the new test, memory grew from 14 to 41 MB. Works now wait for the store. The window still never does.
- A program with lists of two types of handles of C (`List<Store>` and `List<Page>`) doesn't compile: `mos_foreign_keep_all`, `mos_foreign_drop_all` and `mos_foreign_type` are defined twice. That is older than this branch, and not repaired.

## Measured

Finished programs, `-O2` with optimization at linking, the least of 9 runs (7 for the last four), on four threads. "Before" is the core of `local/joined` with the same C and no looking:

| | Clang before | after | GCC before | after |
| --- | --- | --- | --- | --- |
| `while` with a few instructions, 200 million rounds | 317 ms | 334 ms | 361 ms | 361 ms |
| `fib(40)` | 397 ms | 430 ms | 436 ms | 338 ms |
| Sieve to 20 million | 108 ms | 110 ms | 107 ms | 105 ms |
| Mandelbrot | 116 ms | 117 ms | 68 ms | 67 ms |
| Game of life | 99 ms | 99 ms | 77 ms | 74 ms |
| 2 million texts made | 109 ms | 106 ms | 118 ms | 119 ms |
| 2 million given rows put into new lists | 123 ms | 126 ms | 124 ms | 129 ms |
| 30 million times one of 100 given rows | 834 ms | 440 ms | 802 ms | 432 ms |
| 60 million numbers pushed | 90 ms | 77 ms | 74 ms | 72 ms |
| 200,000 given rows sorted and filtered | 161 ms | 93 ms | 164 ms | 109 ms |
| `map` with 40,000 heavy items, then `filter` | 68 ms | 68 ms | 65 ms | 66 ms |
| 300,000 rows sorted by a text | 266 ms | 176 ms | 255 ms | 182 ms |
| 3,000 works that do nothing | 54 ms | 56 ms | 52 ms | 55 ms |

- **The first two rows with Clang depend on where the code lies.** With six other alignments, without optimization at linking, `fib` before took 347 to 436 ms, and before and after were at most 2.2 % apart in the same one. The `while` loop was at most 1.5 % apart in five of them, and 6 % slower in the sixth, which is Clang's own choice.
- **Putting given rows into new lists is 3 to 4 % slower**, and a work that does nothing 3 to 6 %, about 1 µs. All else is even or faster.
- Looking in each round had cost up to 10 % in short loops. Counting owners in a list that was summed up now and then had made handing on rows twice as slow. Both were replaced.
- **From cancelling to the end** (40 times each, Clang): 0.01 ms in a loop or recursion, at most 0.02 ms. 0.8 ms in a work that has made up to 2 million texts, at most 6.4 ms. 11 to 12 ms while 300,000 rows are sorted, at most 21 ms.

## How it was tested

- `tests/tasks.rs`, `leaves_works`, with `tests/leave.mos`: 11 cases that never end, end, or stop, each cancelled after a random time of up to 1 ms, with every block counted. **10,000 rounds of each case with Clang, and 10,000 with GCC and everything in pieces: no block is left.** In a normal run it is 300 rounds.
- The same test has three works that stop after they were cancelled (cases 8 to 10), and a constant that several works share (case 7).
- `tests/later.rs`, `works_call_functions_in_c`: works with functions and handles of C, 2,500 rounds of each of 6 cases with GCC. No handle stays open.
- `runtime/tests/works.c`, new, runs the real pools, which the counting builds don't have: 9,000 works with blocks of many sizes that are signed and checked, with pieces, cancelled at random. No block is given out twice, all owners are right afterwards, and memory stays at 3 to 6 MB.
- **Programs without works don't change:** without `MOS_THREADS`, all files of the core compile to the same machine code as before, with Clang and GCC in four builds each (128 comparisons). Loops only look in functions that a work can reach.
- The other tests of `mosaic_c` without sanitizers: `tasks`, `later`, `blocks`, `callbacks`, `externs`, `driver`, `inline_lists`, `kernels`, `locale`, `random` with Clang and GCC, `std` and `rust_js` with Clang, `programs` (nine tests, `THREADS=1`), and the golden files without a change. The 23 programs of the core in its five `-O2` builds. `cargo check --workspace --tests` has no warnings.
- **Failed here, because of the machine:** `works_in_pieces` passes with GCC and then can't start its build with the sanitizer for races. `no_compiler_warns` only complains about an option that the Clang of this machine adds itself; there is no warning about the C of its 22 programs. MinGW was left out.
- **Not run:** `whole.rs` (`works_run_beside_the_window` builds the library with windows), the `ports`, and compilers for other processors.

## Open

- `works_run_beside_the_window` should run once with this branch, with the real library.
- **The sanitizers for addresses and races haven't run on this branch.** They can't reserve their memory on the machine used here. GitHub has to say it.
- C in the middle of a call goes on to its end. `cancel:` of a handle isn't called for a work.
- `defer` doesn't run in a work that is left, as with a stop.
- A long function of the core, such as joining or comparing long texts, and one level of a sort, end before the work is left.
- If a work stops between the return of a C function and the making of its handle, that handle stays open.
- When the program ends, it still doesn't cancel works or wait for them (rule 12 of [cores.md](../../design/cores.md)).
- The two definitions of `mos_foreign_type`, see above.
