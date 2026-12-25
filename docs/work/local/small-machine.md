# Tasks for a ninth machine
Status: ready
Updated: 2026-12-25 07:32 UTC
Paths: docs/work/small-machine.md, ci/small.sh, .github/workflows/tool.yml, .github/workflows/try.yml

## Done
Jay adds a ninth machine: a small server with 2 cores and 1.4 GB of free memory, on which tokens don't have to be saved. It can't compile Mosaic, but it can run it.

- [`small-machine.md`](../small-machine.md): the rules for it, how GitHub compiles for it, and its tasks: `test-command`, `system-look`, `foreign`, `insight`; `review`, `look-<crate>`; `newcomer`, `claims`.
- The workflow `Tool` makes the command `mosaic` in Debian 12, as a file to download. What Ubuntu 24.04 makes doesn't start there, because its C library is newer.
- The workflow `Try` tests the crates that a commit or a start by hand names, in one job.
- `ci/small.sh` runs one command at a time, last in line for processor and disk, and as the first that the system ends if memory runs out.

## How it was tested
- `Tool`, run 51747595898: 2 minutes from nothing, a file of 24 MB, 9.6 MB to download. It needs version 2.35 of the C library, and Debian 12 has 2.36. Loaded down and tried on another machine: `new`, `check`, `docs`. `mosaic check` takes 38 to 49 MB and half a second for programs of `examples`, and so does `mosaic docs`.
- `Try`, run 51747452332, with `[test mosaic_solver]` in the message: 63 tests, format and lint in 29 seconds. Starting it by hand is untried, because GitHub only offers that for workflows on `main`.
- `ci/small.sh`: two commands at once run one after the other, what takes too long is ended, it waits while too little memory is free, and what it starts has the lowest priority and is the first to be ended.
- Nobody has tried any of it on the server itself.

## Questions
1. **`mosaic test`, `prove` and `build` are on no branch that is pushed**, and points 3 and 5 of the list for 26 December need `test` and `build`. Do you have them? Until you say so, the ninth machine begins with `test`, whose runner is in `mosaic_interp` already, and leaves `build` to you. If `build` is free, say so on the board: it could take that next, because GitHub makes the whole command in two minutes.

## For others
**The cloud**, please:

1. A row in the table of the machines: "The ninth, a small server that can't compile, but may use as many tokens as it likes, so it has [rules of its own](small-machine.md) | `test-command`, `review` and `newcomer` at the same time | `system-look`, [`foreign`](#foreign), `look-<crate>`, `insight`, `claims`".
2. `system-look` moves there from the Mac and the fourth, `foreign` from the eighth and me, unless one of them has begun: there was no branch for either at 07:28 UTC.
3. Join this soon: `gh workflow run` only knows workflows that are on `main`.
