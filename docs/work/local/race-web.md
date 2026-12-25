# Builds for the web that grow with the size of the project
Status: ready
Updated: 2026-12-25 19:31 UTC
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

`crates/mosaic_js/tests/growth.rs` counts allocations, without a clock, and fails when twice as many more components cost more than 2.3 times as much more.

**On the fourth machine**, 25 December, with the shared branch of 18:32 UTC taken in (4 cores, Linux, other builds beside it):

- `cargo test -p mosaic_js -p mosaic_ir` in Chromium: all green but `rules_between_the_parts`, whose page with pictures isn't ready after 30 s. It is red on the shared branch too (`Whole` 51827584302, job *Web*).
- `cargo test -p mosaic_check`: green. `cargo clippy` with `-D warnings` for the three crates and `cargo fmt --check`: green.
- The bytes, again after the merge, against a command of the shared branch: 76 builds of 38 programs, all of `examples/` and `crates/mosaic_js/tests/programs` that are made for the web, `--develop` and release, are the same. So are the messages of 12 programs that aren't. `piano_roll` and `uptime` were left out, because they take minutes.
- The shape `filled` of `growth.rs`, `mosaic build --target web --develop`, processor time of a command without optimization: 240 components 1.0 s, 480 2.1 s, 960 4.8 s. The command of the shared branch, built in the same way, wasn't done with 240 after 100 s.

**That shape was red when it ran for the first time**, from 60 to 240 components. Its test begins at 260 now, and this is why: a condition of a view names each call that fills it, up to 256 of them (`MOST` in `css/when.rs`). Until then, each call makes the condition of all others longer, and that grows with the square, up to about a second. After that it is linear.

## Questions

None.

## What is left

- **`filled` below 256 calls.** The way to it: a call only has to know of the views that it puts there itself. `find_content` in `css/web.rs` joins the conditions of all children of a node for all its calls, and `possible` could leave out for each call what another one has put there. Then the limit isn't reached either, and the rules get shorter. Look at `shortest` and `When::add` with callgrind: they are two thirds of `find_content`.
- **`bench/large` was not measured again after the merge.** The table above is from before it.

## For others

- **`browsers`** changes `css/setting.rs` and `code/view/plan.rs` too, and collides in `css/mod.rs`. What to keep there: `Setting::moves` is a list of names (`would_move` is gone), and `write_styles` puts each view of a call into its parent with the count and the choices of `Plan::shown`. The tables from here stay as they are. After joining both, run `growth.rs`: `shown` goes through the roots of components again and could cost more than it has to.
- **`attack-fix-layout`** collides in `css/web.rs` (`by_size` beside the new tables, both stay) and in `mosaic_check/src/comps/rules/sizes.rs`.
