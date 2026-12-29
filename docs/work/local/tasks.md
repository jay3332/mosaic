# `std.tasks`: the first of several, a limit, and waiting until something holds

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/tasks.mos, crates/mosaic_interp/src/{exec/first,task}.rs, crates/mosaic_js/runtime/src/task.js, crates/mosaic_c/runtime/src/task.c, crates/mosaic_check/src/{library,suggest}

Steps 1 to 3 of [async.md 10](../../design/async.md#10-how-it-is-built), on top of `local/bits`.

## Done

- `first` with two to four works, and `within`, for the interpreter, web pages and C. The runtime has one function that takes a list of works; the rest is Mosaic.
- When a work ends, whoever waits is put into the queue, and then the others are cancelled, newest first. In C, they are taken from the list of the waiting task before that, because a `defer` could cancel it.
- `until(holds)`: a condition that is asked whenever no task is ready. One goes on at a time, so it is a lock. `async.until_constant` for a condition that nothing can change.
- `async let` gets a certain fix, and `for await`, `select!`, `launch { }` and `withTimeout(5s) { }` say what is written here.
- Messages for `waitUntil`, `Promise.race`, `withTimeout`, `asyncio`, `debounce`, `AbortController`, `clearTimeout`, `Task<T>` in a state, and `task.abort()`. `within(5s, load(1))` gets a certain fix, `() => load(1)`, where `await` was proposed before.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

The runtime for C: 4,000 random programs with `first` in `first`, and 4,000 with `until`, against models, with five builds of gcc, here. One planted mistake (the newest goes on first) was found. Runs on GitHub aren't finished yet.

## Questions

None.

## For others

Not done: waiting for a cancelled task ([section 7](../../design/async.md#7-a-small-rule-to-change-waiting-for-a-cancelled-task)), and the prover's model of `first`.
