# `std.tasks`: the first of several, and a limit

Status: working
Updated: 2026-12-28 08:03 UTC
Paths: std/core/tasks.mos, crates/mosaic_interp/src/{exec/first,task}.rs, crates/mosaic_js/runtime/src/task.js, crates/mosaic_c/runtime/src/task.c, crates/mosaic_check/src/{library,suggest}

Steps 1 and 2 of [async.md 10](../../design/async.md#10-how-it-is-built), on top of `local/bits`.

## Done

- `first` with two to four works, and `within`, for the interpreter, web pages and C. The runtime has one function that takes a list of works; the rest is Mosaic.
- When a work ends, whoever waits is put into the queue, and then the others are cancelled, newest first. In C, they are taken from the list of the waiting task before that, because a `defer` could cancel it.
- Messages for `Promise.race`, `withTimeout`, `asyncio`, `debounce`, `AbortController`, `clearTimeout`, `Task<T>` in a state, and `task.abort()`. `within(5s, load(1))` gets a certain fix, `() => load(1)`, where `await` was proposed before.

## How it was tested

The runtime for C: 4,000 random programs with `first` in `first` against a model, with address and undefined behaviour checks, here. Runs on GitHub aren't finished yet.

## Questions

None.

## For others

Not done: `until`, waiting for a cancelled task (section 7), the prover's model of `first`, and messages about syntax (`select!`, `async let`, `for await`, a list of works).
