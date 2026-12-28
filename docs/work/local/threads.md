# A runtime that survives a second thread
Status: working
Updated: 2026-12-28 09:10 UTC
Paths: crates/mosaic_c/runtime, crates/mosaic_scene/src/str.rs, crates/mosaic_rt/src/{core,events,host}.rs, crates/mosaic_rt/src/front/mod.rs

By the eighth machine, on top of `local/layout`. **Taken from the list:** step 8 of [low-level.md 10](../../design/low-level.md#10-order-of-building). Nothing uses it yet: that is step 9.

## Done

All of it is behind `MOS_THREADS` in the C core. Without it the machine code of the core is the same as before, but for one new function (compared, x86-64, Clang -O2).

- **Marks.** The highest bit of `owners` says that several threads know a block. Unmarked blocks count as today, marked ones with atomics. Nobody changes a marked block in place, not even an only owner. `mos_mark` marks one block and says whether what is in it has to be marked too.
- **Two places counted on being the last owner:** copying a list and copying a map before a change. If the others have gone meanwhile, the copy now frees the old one.
- **Pools.** Each thread has its own. It keeps at most two batches of 64 free blocks of each size, and the rest goes to a common store, for which nobody waits. 30 million blocks of 48 bytes, made by one thread and freed by another, need 1.5 MB in all.
- **What was one for the program and is now one for each thread:** the end of the stack, where a stop goes on, and the row of deep values that are freed later. Texts of one character are there from the start, in place of being made at first use. A text gets the zero that C wants when it is marked, because nobody can write to it later.
- **Rust** counts by the same rules: `keep` and `left` in `mosaic_scene`, in place of three copies in `mosaic_rt`.

## How it was tested

- `runtime/tests/threads.c`: four threads copy, change, join, give up and free the same lists and texts at the same moment, 3,000 times. The same without threads has to give the same.
- All 21 programs of the runtime's tests, with and without `MOS_THREADS` (Clang -O2). Unit tests of `mosaic_scene` and `mosaic_rt`.
- `MOS_WRONG_COUNTS` counts marked blocks without atomics. It crashes, and `tests/run.py` demands that.
- New builds in `tests/run.py`: threads with the address sanitizer, with the thread sanitizer, and for aarch64. `tests/core.rs` runs them with `cargo test -p mosaic_c`, because only CI ran that program so far, and CI doesn't run for branches like this one. The sanitizers don't fit into the limit for memory here, so GitHub has to do it.

## To do

- A function for each type that marks what is in it, made by the generator: with step 9.
- Two threads that stop at the same moment. Images that another thread gives up.
- Compilers other than GCC and Clang: `MOS_THREADS` is refused there.
