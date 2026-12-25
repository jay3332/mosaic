# Work in the background, on all targets
Status: ready
Updated: 2026-12-25 21:40 UTC
Paths: `docs/design/cores.md`, `mosaic_js`, `mosaic_c`, `mosaic_rt` (`testing`, `abi.rs`), `mosaic_fuzz`, `mosaic_interp`

## Done
Programs with `in_background` can be built for the web and natively. Works run in place, each in a turn of its own. Threads and workers aren't there yet, so a long work still stops the window while it runs.

- **`cores.md`** describes what is there, also the 250 ms, the 50 values, `reload()` and the warning. `clock.time_zone()` is written into it and isn't built.
- **Web:** `runtime/src/work.js`, `code/background.rs`, the part `LATE`, and `load(…, late, wraps)`. `func.once` remembers its value.
- **Native:** `src/background.rs` makes each work a call of an async function with a function value before anything else sees the program, so little else had to change. `work.h` and `work.c` run it. `func.once` gives back `work` and `Known` gives `none`: right, but a value that is needed twice is computed twice.
- **Tests with `TestClock(work: …)`** go by that clock on both targets. `MOS_INTERFACE` has to go up, see *For others*.
- **`mosaic_fuzz`** no longer leaves works out where `js` or `c` is asked for.
- `blocks_of_a_file` and the new `test_blocks_of_a_file` take a folder too.

Four mistakes from before are corrected:

1. **Native: views in the wrong place.** What was new in the last item of a `for` landed behind the first item of the *next* `for`, with ordinary programs and without any works. It is one line in `views/remove.rs`, with a test in `blocks.mos`. `golden/views.c` has that one line more.
2. **Web:** the last value of an `async computed` whose value can be `none` was shown wrongly.
3. **Web:** loads of a removed component weren't cancelled if the program had no other tasks.
4. **Interpreter:** in a test, works arrived before `mount`. Pages and native programs do it after, as `cores.md` says: works come after everything else that is known at once. A random program found it, and `arrivals.mos` has a test for all targets.

## How it was tested
On a Mac. `mosaic_js`, `mosaic_c`, `mosaic_interp`, `mosaic_fuzz` and `mosaic_rt` ran completely at `9ca3741ad`, which is this branch without the report, with the shared branch up to `0b6718bac`:

| | |
| --- | --- |
| `cargo test -p mosaic_js -p mosaic_c -p mosaic_interp -p mosaic_fuzz --features mosaic_interp/check` | everything passes but `numbers`, in `tests/library.rs` of both `mosaic_interp` and `mosaic_js`, see *For others* 2 |
| `cargo test -p mosaic_rt --features test-host --lib --test core --test layout --test programs` | passes. `fronts` opens windows and wasn't run |
| `cargo clippy --all-targets --no-deps` on these five | two unused imports of `left_out`, in `mosaic_rt/tests/fronts.rs` and `mosaic_c/tests/whole.rs`, not from here |
| 200 random programs with works as pages, both builds | all do what the fuzzer says |
| 2,000 random programs with interfaces in the interpreter | differences of three kinds, first with the seeds 515, 895 and 1414. The shared branch at `883400047` has them too, see *For others* 3, 8 and 9 |

The C was compiled with Apple's `clang`, because sanitized links with another one hung on this computer.

**Only before the last join and the last correction**, at `dbaaf95cd` with the shared branch at `883400047`: `mosaic_tools`, `mosaic_bind` and `mosaic_play` pass, and `mosaic_cli` with `--skip without_a_terminal` but for `gallery::marked_things`, see *For others* 1.

**Earlier still:** 142 small random programs with works, by hand. In Node all did what the interpreter does. Natively one differed, by mistake 1 above, but it wasn't run again after the correction, which has a test of its own.

**Not run:** the tests of `mosaic_js` in a browser, which count as passed above but left themselves out because Playwright wasn't found (`a_page_and_its_history`, `a_view_knows_why_it_goes`, `boxes::boxes_are_where_the_engine_puts_them`, `drawings_look_the_same`, `effects_follow`, `effects_see_the_page`, `effects_see_words`, `examples_start`, `first_screens`, `glass_looks_the_same`, `keys_scroll_in_tests`, `links_find_a_router_that_nothing_else_uses`, `platform_views`, `played::views_come_and_go_as_the_specification_says`, `rules_between_the_parts`, `scenarios`, `shows_the_same`, `source::every_style_sheet_is_right`, `state_stays_where_it_has_a_place`, `states::states_look_as_if_written_down`, `test_blocks`, `views_from_a_function_start`), `blocks_of_the_ports`, Linux and Windows, and random programs without an interface in `js` and `c` with works allowed.

## Questions
1. Natively, a provided value that nobody reads is never computed, so `provide level = 2.modulo(n) { … }` with `n` = 0 doesn't stop there, and does in the interpreter. Which is right? I have left it as it is.

## For others
**For whoever joins this:** `MOS_INTERFACE` is 20 on this branch, which is taken: it is 18 on the shared branch, 19 is for `moments-2` and 20 for step 1 of `programs` in `gpu.md`. Take the next free number, in `mosaic_c/runtime/include/mosaic.h` and `mosaic_rt/src/abi.rs`. The shared branch is taken in up to `0b6718bac`. What came after that isn't in here and wasn't tested with it.

1. `gallery::marked_things` in `mosaic_cli` fails, "a thumb" in `gallery.rs:471`, also alone. It fails the same way on the shared branch at `883400047` without this work.
2. `numbers` in `tests/library.rs` of `mosaic_interp` and `mosaic_js` fails. It wasn't run on the shared branch alone, but neither `numbers.mos` nor the function that reads it is changed here: `5c7a5af2f` broke one `expect` in `numbers.mos` over two lines, and both tests read that file line by line.
3. `mosaic_ir`: "constant `int.pow`: a closure has more type parameters than the code around it", for a `pow` in a `computed` of a struct. The shared branch says the same about the same text. Random program: `show ui 410 --size 30 --parts page`.
4. Page, only the development build: a `let` in a component that nobody reads and that stops, `let n = yew<uint64>(0) - yew<uint64>(106)`, stops the program. The interpreter never computes it. No work is in that program (`ui 126`, same options).
5. Page: the character U+0000 in a text comes out as U+FFFD (`ui 55`, same options).
6. The line that was wrong in `views/remove.rs` is in a commit of its own, `2dac982b1`.
7. Stops have other words natively: "0 is outside of a list" instead of "position 0 is outside of a list". `blocks_of_a_file` counts that as a difference, and also a `view.duplicate_key` that is only reported.
8. Interpreter: in a narrow window a click on a checkbox does nothing, and the model of the fuzzer says that it is pressed. `mosaic-fuzz shrink ui 515 --size 20 --parts interp --kind prints` gives a program of 50 lines without any work. The shared branch does the same.
9. Checker: `const.stops` for the program `ui 895 --size 20`, which the fuzzer takes for right. The shared branch does the same.

## To go on
1. Threads natively, first on paper and measured (row 11 of `cores.md`), then typed arrays (12) and workers (13).
2. `func.once` in C with a memory, so that a value isn't computed twice.
3. Random programs with interfaces natively as a part of `mosaic_fuzz`. Pages are one since `hunt-2`, and native programs were run by hand.
