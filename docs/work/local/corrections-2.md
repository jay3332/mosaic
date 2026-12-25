# Corrections, second part
Status: working
Updated: 2026-12-25 01:10 UTC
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

Next: 101, 143, 104 and 83 of the ports, `Backdrop`, a template that is used as a value, and the watching of sizes.

## How it was tested
Each test failed before its correction and passes with it. The whole list follows with `ready`.

## Questions
None.

## For others
- `mosaic_js/src/css/layout.css` needs the new line of the style sheet in `css-mapping.md`: `.limit > :empty { display: none; }`, below `.limit { … }`. Its test `is_the_sheet_of_the_document` compares the two.
