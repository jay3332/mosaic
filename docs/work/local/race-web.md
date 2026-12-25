# Builds for the web that grow with the size of the project
Status: working
Updated: 2026-12-25 18:25 UTC
Paths: `crates/mosaic_js/src/css`, `crates/mosaic_js/src/code`, `crates/mosaic_js/src/small`, `crates/mosaic_js/src/first`, `crates/mosaic_js/src/js`, `crates/mosaic_js/tests/growth.rs`, `crates/mosaic_ir/src/uses`, `crates/mosaic_check/src/comps/rules/sizes.rs`

*Taken over by the fourth machine on 25 December, 18:05 UTC.*

## Done
`mosaic build --target web` takes time in proportion to the project now, and writes the same bytes as before. The projects of `bench/large` (branch `local/race`), `--develop`, processor time, rough (measured under limits, times vary):

| components | before | now |
|---|---|---|
| 100 | 0.24 s | 0.25 s |
| 300 | 0.84 s | 0.42 s |
| 1,000 | 7.8 s | 1.0 s |
| 2,000 | 31 s | 1.8 s |
| 5,000 | 179 s | 4.4 s |

What grew too fast, and what it is now:
- `asks_height` went through everything below each scroll. Now it is found once for all views, from the views that ask by themselves up to those around them (`css/height.rs`). Views that contain themselves need care: what a view says when the way comes back to it was "no" for that way only, so those few are still searched one by one, as before.
- What is around a view (its place, the classes and the conditions of its parents) was worked out again for each child, and compared for each pair of calls. A view in N calls of one component cost N³. Now it is found once for each view around, and calls that differ only in their name are looked at once (`css/cascade.rs`).
- Roots of components, calls of a component, owners of tasks, properties that can change, names of classes and variables, rules with the same selector, sizes that the checker looks at: each was a search through all of them for each of them. Now there are tables.
- Release builds: values of constants were put in one after the other, each on a way through the whole function. Now all of them go in on one way. Each page that is tried gives its memory back, so a program with many routes doesn't need memory for all pages at once.

## How it was tested
Byte for byte against the command of the shared branch, `--develop` and release, with the printed text and the exit codes:
- all of `examples/` but `ports/piano_roll` and `ports/uptime`, which need more than five minutes with both,
- `crates/mosaic_js/tests/programs`, the projects of `bench/large` with 100 to 5,000 components, 23 kinds of large programs,
- 760 random programs, in which components are in themselves through lists, conditions and slots, or a few components with conditions about their layout are used in up to 80 places.

`crates/mosaic_js/tests/growth.rs` counts allocations, without a clock, and fails when four times the components cost more than linear growth allows.

Not yet: the tests of the crates, and the comparison after the last merge.

## Questions
None.

## For others
Is written when the rest is done.
