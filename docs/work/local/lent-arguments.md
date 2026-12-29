# Functions get parts of lists without a copy

Status: working
Updated: 2026-12-29 06:45 UTC
Paths: crates/mosaic_c (new `src/lent.rs`, `src/code/{flow,parts,call,function,intrinsic}.rs`, `src/analysis.rs`, `tests/lent.rs`), crates/mosaic_fuzz/corpus, docs/design/low-level.md

The rest of step 5 of [low-level.md 10](../../design/low-level.md#10-order-of-building), on top of `local/joined` (f67293329).

## Done

- **A parameter that is only looked at becomes two in C**, the first item and the count, if the function gets a part somewhere: `sum(xs.slice(a, b))`, `xs.drop(1)`, `xs[a..<b]`, a `let` with a part, or a list `T[4]` that lies in a struct. Then nothing is copied.
- **That holds through calls:** a function may hand its list, or a part of it, to others that only look, and to itself. So functions that halve their list don't copy half of it each time.
- **Copied as before** where a function keeps the list, changes it, or puts it into a function value, and where the part comes from the list that the same call changes.
- `xs.get(i)` of a part doesn't need the list any more either, and several `let` parts of one list are all lent (before, only one was).
- Only in finished native programs. Nothing in the runtime or its interface has changed.

## Measured

A finished native program on one processor, in ms:

| | Before | Now |
| --- | --- | --- |
| A function that gets 100 of 1,000 numbers of a row, a million times | 178 | 109 |
| The largest of a million numbers by halving the list, 50 times | 215 | 33 |
| 200 binary searches in 100,000 words, with `take` and `drop` | 26 | 1 to 5 |

## How it was tested

- `tests/lent.rs`: random functions that read, hand on, keep and change lists of five types, with parts of parts, recursion, `defer` and function values, against the interpreter. Memory that stays is counted.
  2,560 calls are the same with GCC and Clang, seeds 1 to 60, 100 to 229 and 300 to 429.
- The other tests of `mosaic_c`: unit tests, `blocks`, `callbacks`, `inline_lists`, `kernels`, `random`, `random_tasks`, `works_on_threads`, `whole`. The address sanitizer can't run on the machine used here, so the job *Native* has to say whether memory is only used while it is there.
- `golden/lent.mos` shows the C, and `corpus/lent_arguments.mos` runs everywhere.
