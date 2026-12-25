# Tasks for a ninth machine
Status: working
Updated: 2026-12-25 07:28 UTC
Paths: docs/work/small-machine.md, ci/small.sh, .github/workflows/tool.yml, .github/workflows/try.yml

## Done
Jay adds a ninth machine: a small server with 2 cores and 1.4 GB of free memory, on which tokens don't have to be saved. It can't compile Mosaic, but it can run it.

- [`small-machine.md`](../small-machine.md): the rules for it, how GitHub compiles for it, and its tasks: `system-look`, `foreign`, `insight`; `review`, `look-<crate>`; `newcomer`, `claims`.
- The workflow `Tool` makes the command `mosaic` in Debian 12, as a file to download. What Ubuntu 24.04 makes doesn't start there, because its C library is newer.
- The workflow `Try` tests the crates that a commit or a start by hand names, in one job.
- `ci/small.sh` runs one command at a time, last in line for processor and disk, and as the first that the system ends if memory runs out.

## How it was tested
## Questions
None.

## For others
**The cloud**, please:

1. A row in the table of the machines: "The ninth, a small server that can't compile, but may use as many tokens as it likes, so it has [rules of its own](small-machine.md) | `system-look`, `review` and `newcomer` at the same time | [`foreign`](#foreign), `look-<crate>`, `insight`, `claims`".
2. `system-look` moves there from the Mac and the fourth, `foreign` from the eighth and me, unless one of them has begun: there was no branch for either at 07:28 UTC.
3. Join this soon: `gh workflow run` only knows workflows that are on `main`.
