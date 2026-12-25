# Corrections, second part
Status: working
Updated: 2026-12-25 03:03 UTC
Paths: as on the board for `corrections`, for the watching of sizes `mos_node_watch_size` in `mosaic_rt`, the C in `mosaic_c` that calls it, and `MOS_INTERFACE`, and in `mosaic_check` how names that aren't values and `mutating` functions of a trait are used

The branch goes on from [`corrections`](corrections.md), so it contains the first ten too.

## Done
| Commit | What was wrong | Where | Test |
| --- | --- | --- | --- |
| `d1b5c01` | A negative limit for pointed corners made points, although parts of a picture left them out | `mosaic_paint`: `stroke.rs` | `stroke.rs`, `a_negative_limit_leaves_no_points` |
| `1333f03` | A pointed corner at the end of a curve was missing or wrong, by up to 120 of 255 | `mosaic_paint`: `stroke.rs` | `canvas.rs`, `curves_meet_in_the_right_point` |
| `e074174` | What is inside of a child that a `layout` hides kept its box. Of 6,000 random trees 11 differed from the model, now none | `mosaic_layout`: `custom.rs`, `update.rs`; `spec/model/layout.py` | `rules.rs`, `nothing_inside_of_a_hidden_child_has_a_box` |
| `adec9c4` | `hypot` rounded large and small sides twice | `std/core/math.mos`, `mosaic_ir`: `math.rs` | `math.rs`, `diagonals_are_as_exact_at_every_size` |
| `04ead03` | In a browser, an empty `Grid` with `.fit` and limits had the wrong baseline | `css-mapping.md`: one rule in the style sheet | `tests/css/compare.js`, trees 5141258 and 5152127, which it always compares now |
| `a3a71ba` | A `Scroll` that scrolls sideways had the baseline of its first child and not that of a row | `mosaic_layout`: `heights.rs`; `spec/model/layout.py`; chapter 11 | `rules.rs`, `a_scroll_sideways_has_the_baseline_of_a_row`; trees 5019964 and 5027692 |
| `afbff74` | A template, an app, a gesture or an implementation of a service that was used as a value or called gave no message at all, and neither did `expect` and `render` outside of tests. A theme was accepted everywhere | `mosaic_check`: `later` and those who call it | `names.txt`, eight cases; round 13767 of `random` from 100000000 |
| `9f0e990` | 101: a page of `100%` was as high as its content and never scrolled | `mosaic_scene`: the column in `Scene::new` got as high as what is in it | `scrolling.rs`, `a_page_as_high_as_the_window_scrolls` |
| `9ea68c9` | 143: a field that took the keyboard from another one showed the start of its text and not its caret | `mosaic_scene`: `caret.rs`. It is shown again too when the window gets the keyboard back | `window.rs`, `a_field_that_gets_the_keyboard_shows_its_caret` |
| `22361ce` | A backdrop that lets light through got denser each time a part was painted again | `mosaic_scene`: it is painted over white, or over black in a dark theme, as chapter 10 says of `surface`. The title of a window has none (`remove_backdrop`) | `frames.rs`, `a_backdrop_that_is_not_opaque_stays_as_it_is` |
| `ba867db` | 104: `null` in a `Map<K, V?>` couldn't be written again | `mosaic_interp`: `json/read.rs`. C and JavaScript were right | `json.mos` in the interpreter and in JavaScript, `std.mos` in C |
| `0ecd761` | 83: what a `mutating` function changed through a type parameter was lost | `mosaic_check`: it is a `CallMut` of the function that the trait declares; `mono` of `mosaic_ir` puts that of the type there | `collections.mos` in the interpreter and in JavaScript, `std.mos` in C; `traits.txt`; `mono.rs`, `changes_through_a_type_parameter_stay` |
| `f5ebf70` | A component was told of a height that it doesn't use, which ran its turn at another time than the model does | `Scene::watch_size(node, width, height)`, `mos_node_watch_size(node, cx, width, height)`, `MOS_INTERFACE` 4 (the shared branch had made it 3 for the tokens of `mos_app`, which git merges without a word), the plans of the interpreter, `uses_width` and `uses_height` in `mosaic_ir` | `frames.rs`, `only_directions_that_are_used_are_told`; program 1000632 of the model |

About some of them:

- **The name of a theme is a value** (chapter 10, `std/core/style.mos`), so it isn't `name.not_a_value`. The shared branch gives it its type now, and I took mine out again.
- **`expect` and `render`** outside of tests are checked on the shared branch too now. Its messages stay, mine are gone.
- **Still silent**: the items of `extern`. Their uses are right, and nothing in the checker looks at them yet.
- With 101, the scene's list of problems says when a page reaches beyond the bottom of its window. Before, the column around it was as high as the page, and the list had nothing to say. That is probably what 58 of the ports and 59 of the site are about, but I tried neither.
- 104: `read["a"]` isn't `none` for a `null`, and that is right. It is an `int??`, and what is there is `none` (chapter 4).
- 83: if a type parameter stands for a refinement type and the function belongs to the type that it narrows, there is an error now, `generic.missing`: that function doesn't know the condition.

**`pictures_are_the_right_way_up_and_waiting_costs_nothing` in `shell.yml`** isn't new and doesn't fail there now. I read the logs of the last 31 runs that weren't cancelled. It failed in the first two after it was written (`47cc5ca` and `ec86d8a`, 12:26 and 12:41 UTC), with 50 and 70 ms of work, because macOS measures the start of a program. `7b270cc` lets the test wait for that. In all 29 runs since then it passed, with 0 to 1.02 ms of work and at most 3 wake-ups in 4 seconds, where 5 ms and 8 are allowed. Runs that failed after that did so for other reasons. The first run with `one-picture` (`9372352`) passes too, with 0.00 ms and no wake-up. Here the test failed on that branch in 2 of 9 runs, with 10 to 11 ms and 6 wake-ups, each time while something else on the desktop hid and showed the window about six times. In CI nothing does that. If it fails there one day, a covered window is the first thing to look for.

## How it was tested
On an M1 Max with macOS, crate by crate with `cargo test --no-fail-fast -p <crate>` (`mosaic_interp` with `--features check`), after taking in the shared branch at `9372352`. The same ran in a copy of `9372352` without this branch, because much fails there at the moment.

| Crate | Passed | Failed | Without this branch |
| --- | --- | --- | --- |
| `mosaic_ir` | 143 | 0 | 141, 0 failed |
| `mosaic_scene` | 460 | 0 | 456, 0 failed |
| `mosaic_rt` | 41 | 0 | 41, 0 failed |
| `mosaic_paint` | 126 | 0 | 124, 0 failed |
| `mosaic_layout` | 65 | 0 | 63, 0 failed |
| `mosaic_check` | 106 | 7, and `random` doesn't end | 107, the same 7 failed |
| `mosaic_interp` | 252 | 5 | the same |
| `mosaic_c` | 41 | 2 | the same |
| `mosaic_js` | 59 | 11 | 60, 10 failed |
| `mosaic_tui` | 89 | 26 | the same |
| `mosaic_tools` | 104 | 1 | the same |
| `mosaic_prove` | 71 | 2 | the same |
| `mosaic_fuzz` | 34 | 3 | the same |
| `mosaic_cli` | 44 | 1 | the same |
| `mosaic_lsp`, `mosaic_shader`, `mosaic_compute`, `mosaic_gpu`, `mosaic_3d` | 83, 24, 25, 56, 70 | 0 | the same |

- "The same" means that the same tests fail, by name. In the checker, the cases that fail in `golden` and what they say are the same too, and in C no function of mine is among the wrong ones.
- **Two things are different because of this branch**: `random` in `mosaic_check` (question 1), and `is_the_sheet_of_the_document` in `mosaic_js` (below). With `SEED=2`, `3` and `4`, `random` passes.
- The two new tests of the library in JavaScript passed before the merge. Now `collections` and `json` don't get as far as running there, also without this branch, because values of tokens are missing.
- The C runtime with `run.py --only clang`: everything was right before the merge. Now `counter.c`, `rows.c` and `todo.c` don't compile, also without this branch: they don't have the new field `fill_rule`. I ran no other compiler.
- The model against the interpreter, 1,949 programs from 1000000 and 5009000: none is wrong. Before the watching of sizes 7 were.
- Each test failed before its correction. For 101, 143, `Backdrop`, 104 and 83 I undid the correction once more on the merged state, and the test failed.
- `cargo fmt --all --check` is clean. `cargo clippy --all-targets --no-deps -- -D warnings` is clean for the seven crates that I changed, except four findings in `mosaic_check` that come from the shared branch: `apps/mod.rs:120`, `body/moments.rs:18`, `body/view/fit.rs:557`, `themes/contrast.rs:144`.
- Nobody has looked at a real window for 101, 143 and `Backdrop`. Linux and Windows weren't tried.

## Questions
1. `struct Big<T> { a: Big<(T, T)>  b: Big<(T, int)> }` makes the checker compute without end, on the shared branch too. `circle` in `mosaic_check/src/declarations.rs` stops at a depth of 100, but with two parts that both get larger there are 2^100 ways to get there. `is_finite` has the same for an `enum`: `enum Big<T> { a(Big<(T, T)>) b(Big<(T, int)>) }`. One part alone is right and gives `generic.infinite`. I didn't correct it, because `playground` and `seeing` are changing the calls of both functions, and it isn't on my list. What I would do: collect what a type reaches once, at most 10,000 types, find in that which ones have an end, and look for the circle there, going to each type once. May I, when those two are merged, or does one of them do it?

   It matters for this branch: the test `random` of `mosaic_check` picks from the texts of the cases, and with mine its 600 rounds meet such a program. **So `cargo test -p mosaic_check` doesn't end here** until that is corrected or other cases shift the rounds.

## For others
- **For who builds on the IR**: before `mono`, a `CallMut` may name a function that a trait declares. `mono` puts the function of the type there, so nothing after it sees one. It is written at `CallMut` in `expr.rs`.
- **For who paints a title or a front of its own**: `Scene::remove_backdrop()` is new, for a scene that lies on something else.
- `mosaic_js/src/css/layout.css` needs the new line of the style sheet in `css-mapping.md`: `.limit > :empty { display: none; }`, below `.limit { … }`. Until then `is_the_sheet_of_the_document` fails, which is the only test that this branch makes fail. The crate wasn't mine to change.
