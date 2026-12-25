# Corrections, second part
Status: working
Updated: 2026-12-25 02:04 UTC
Paths: as on the board for `corrections`, and for the watching of sizes `mos_node_watch_size` in `mosaic_rt`, the C in `mosaic_c` that calls it, and `MOS_INTERFACE`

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
| `f5ebf70` | A component was told of a height that it doesn't use, which ran its turn at another time than the model does | `Scene::watch_size(node, width, height)`, `mos_node_watch_size(node, cx, width, height)`, `MOS_INTERFACE` 3, the plans of the interpreter, `uses_width` and `uses_height` in `mosaic_ir` | `frames.rs`, `only_directions_that_are_used_are_told`; program 1000632 of the model |

About some of them:

- **The name of a theme is a value** (`std/core/style.mos`, chapter 10, and the port of `sonner` uses it so). So it isn't `name.not_a_value`, but has the type `Theme` now, and fits nowhere else.
- **Still silent**: kernels and the functions of `extern`. Their uses are right, and nothing in the checker looks at them yet. A message would be wrong for `examples/kernels.mos`.
- With 101, the scene's list of problems says when a page reaches beyond the bottom of its window. Before, the column around it was as high as the page, and the list had nothing to say. That is probably what 58 of the ports and 59 of the site are about, but I tried neither.
- 104: `read["a"]` isn't `none` for a `null`, and that is right. It is an `int??`, and what is there is `none` (chapter 4).
- 83: if a type parameter stands for a refinement type and the function belongs to the type that it narrows, there is an error now, `generic.missing`: that function doesn't know the condition.

**`pictures_are_the_right_way_up_and_waiting_costs_nothing` in `shell.yml`** isn't new and doesn't fail there now. I read the logs of the last 30 runs that weren't cancelled. It failed in the first two after it was written (`47cc5ca` and `ec86d8a`, 12:26 and 12:41 UTC), with 50 and 70 ms of work, because macOS measures the start of a program. `7b270cc` lets the test wait for that. In all 28 runs since then it passed, with 0 to 1.02 ms of work and at most 3 wake-ups in 4 seconds, where 5 ms and 8 are allowed. Runs that failed after that did so for other reasons. No run has `9001e18` of `one-picture` yet, because that commit isn't on the shared branch at `d339584`. On that branch the test failed here in 2 of 9 runs, with 10 to 11 ms and 6 wake-ups, each time while something else on the desktop hid and showed the window about six times. So the first run with it is worth a look, and if it fails, the reason is probably a window that is covered.

## How it was tested
Each test failed before its correction and passes with it. The whole list follows with `ready`.

## Questions
None.

## For others
- `mosaic_js/src/css/layout.css` needs the new line of the style sheet in `css-mapping.md`: `.limit > :empty { display: none; }`, below `.limit { … }`. Its test `is_the_sheet_of_the_document` compares the two.
