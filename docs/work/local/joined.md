# The joined state, with threads and the command line

Status: working
Updated: 2026-12-28 12:30 UTC
Paths: conflicts only

By the eighth machine. `local/both` with `local/works` (works in the background on threads), `local/command-line` and `local/reads` in it. Begun at 12:02 UTC from `local/both` at 0f674aaa9; what comes to that branch later is taken in here. Whoever works on `local/both` needn't do this.

## Where the two lines met
- **Handles of libraries** (`foreign.c`): one that keeps others open has the lines of those at its top. A work on another thread takes all lines of its handles, and never waits while it runs. The list of open handles and what is closed change only with a lock, and `close` of a library is never called with it. At its end a program waits for the calls that have a line before it closes anything.
- `mos_work_wait(0)` waits for all lines, in the library and in the stand-in of the tests.
- Kinds of values that a work can take are named one by one in `types/mark.rs`, so the compiler asks about each new one.
- 15 codes had no wrong program in `mosaic_fuzz`; they have one now. Two old wrong programs had become right (`case a = 1`, `out a: string`) and are others now. `int.shift` is a stop and an error, and has one explanation for both.

## Tested here
The core programs in three ways, all tests of handles, callbacks, works and tasks with Clang and GCC, the checker, the binder and the tables of wrong programs. *Whole* on GitHub is running.
