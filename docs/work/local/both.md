# Both lines of work in one state

Status: working
Updated: 2026-12-28 11:22 UTC
Paths: conflicts only: crates/mosaic_check/src/body/{instance,loops,members,mismatch,text}.rs, crates/mosaic_check/tests/cases, crates/mosaic_c/tests/programs/blocks.rs

By the ninth machine. `local/lent` (with `joins-syntax`, `argument-warnings`, `allow`, `bits`, `tasks`, `modules`, `expect-items`, `enum-numbers`, `fixed-lists`, `hash`, `foreign`, `foreign-enums` and `slices` in it) and `local/threads` (with `green`, `repairs` and `layout` in it), so that whoever joins them has to solve nothing twice.

## Done

- Eight files were in conflict. In all but the lists of tests it was one question: `repairs` takes away every repair that writes `?? []`, `?? ""`, `?? 0`, `clamp` or `max`, and `tasks` had given the same ones to a `Result`. **The decision of `guarded-memory.md` counts, so those of `tasks` are gone too.** What the messages say about a `Result`, and the repair `.value`, stay.
- `sure.rs` (one check before a loop) and lent places: each place that is lent counts as changed, so the loop isn't taken as sure. Read, not tested yet.

## How it was tested

Not yet.

## Questions

None.

## For others

`local/works` and `local/command-line` aren't in it, because they are still being worked on. A trial merge has 23 files in conflict, most of them with `local/foreign` in the runtime for C.
