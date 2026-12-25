# A second look at mosaic_layout
Status: ready
Updated: 2026-12-25 01:36 UTC
Paths: this report, and corrections in `crates/mosaic_layout`

## Done
Eleven mistakes, each corrected in a commit of its own, with a test that fails without it. The first five are only about `layout`s written in Mosaic.

**Serious**

1. **A program took a time that doubles with each `layout` inside another.** If a `layout` measures a child at one width and places it at another, as every masonry does, the one inside ran twice as often. 10 inside each other: 1033 runs. 15: 32,782. 20: 1,048,595, so the window stands still. The sizes that a program asked for are now remembered for the rest of the update. 20: 230 runs. 60: 1890. Test: `a_program_that_asks_twice_does_not_run_twice_as_often_in_each_other`.
2. **Children stayed at an old place.** A `layout` whose program looks at `limits.height` was stretched, and later got its natural height again: its children stayed where they were for the larger height. After a change of the writing direction, such a program also got a height as its limit where the specification gives none. In random edits of 4000 trees, 78 ended with other boxes than a layout from scratch. Tests: `a_layout_goes_back_to_its_own_height`, `another_writing_direction_gives_no_height`, `edits_around_programs_that_look_at_heights`.
3. **Asking for a size moved what was placed.** `children.measure` after `children.place` for the same child laid out its content for the width that was asked for: a box of 99px with content for 20px in it. 100 of 4000 random trees differed. Test: `asking_for_a_size_moves_nothing`.
4. **An old width after a change.** If the width of a `layout` depends on the height of a child, and only that height changed, it kept its width until something else changed. 317 of 20,000 random trees. Test: `a_width_that_depends_on_a_height_follows_it`.

**Medium**

5. **The limit of 64 `layout`s inside each other didn't hold.** It counted those that were running at that moment. With widths that were known already, fewer were, so 80 inside each other were all shown, and what was shown depended on what was laid out before. Now the tree is counted: the 65th never runs. Test: `the_65th_layout_never_runs`.
6. **Endless sizes.** Percentages above 100% and grids that hug multiply inside each other. 40 views of 1000% gave infinite widths and places that aren't numbers. A text beside 45 grids of 8 columns stood at 0 instead of behind them. Every size is now at most 10⁹, which is what "unlimited" is. Test: `sizes_that_multiply_stop_at_the_largest`.
7. **Grids with large spans were slow.** 4000 views in 1000 columns took 1.5 s where high and wide ones alternate, and 3.8 s where spans hug. Now 0.06 s and 0.08 s. Tests: `high_and_wide_views_in_a_grid_take_no_longer_than_others`, and `cells_are_filled_in_order`, which compares with filling cell by cell.

**Small**

8. **Columns of `0fr`** counted as columns without a weight. `[0fr, 1fr]` with a child of 100px and `width: hug` was as wide as another child of 10px, because the first one gave the grid no width. Test: `a_column_without_weight_still_gives_way`.
9. **A view that a `layout` had hidden** stayed hidden when it became the outermost view. Test: `a_hidden_view_that_becomes_the_root_is_shown`.
10. **An endless baseline** of a text gave places that aren't numbers. Only a mistake in whoever measures text can cause it. Test: `an_endless_baseline_of_a_text`.
11. **More than 65,535 columns** in a list: the views after them were put on top of the first ones. The scene allows 1000, so programs can't get there. Test: `more_columns_than_can_be_counted`.

**What held**

- Nothing is worked out and no memory is taken in an update in which nothing changed (2000 random trees, five updates each, with an allocator that counts).
- Changes, moves, detached parts, changes to detached parts, other windows, writing directions and sizes that aren't numbers, all mixed: the same boxes as from scratch, in 15,000 random trees for each of six kinds, after the corrections.
- Places of layers: a million random ones agree with a second implementation, written from chapter 11. So do 2.6 million sticky views.
- The work for each view doesn't grow with the depth in 300 random trees of 300 to 1200 levels, neither from scratch nor for one change, another window or another direction.
- Sharing space takes a time in proportion to the views, also when each round stops only one (32,000 views: 4.4 ms).

## How it was tested
On a Mac with an Apple processor and ten cores, which several other tasks used heavily at the same time (load 30 to 110).

- `cargo test --release -p mosaic_layout`: 77 pass, none fails. Each new test was also run with the source from before its correction, and failed there. Exception: `cells_are_filled_in_order` also passes with the old source, because the order was right and only slow.
- `python3 spec/model/check_layout.py 30000000 20000`: 20,000 random layouts, 0 differ.
- `cargo fmt` and `cargo clippy --all-targets` have nothing to say.
- `cargo test -p mosaic_scene -p mosaic_interp -p mosaic_prove`: 711 pass, 3 fail, 2 are ignored. All of `mosaic_scene` and `mosaic_interp` pass. The three are in `mosaic_prove`: `everything_that_programs_do_is_in_the_graph`, `certain_steps_can_be_made` and `problems_are_told_in_these_words`. They fail in the same way with `mosaic_layout` as it is on the shared branch, the last one with the same text.
- `cargo test -p mosaic_js --test css`: 8 pass, but **the comparison of boxes with a browser didn't run**. It needs Playwright, which isn't installed here, and skips itself.
- Speed with `cargo run --release -p mosaic_layout --example speed`, 100,007 views, old and new in turn, four times:

| | before | after |
| --- | --- | --- |
| full layout | 6419 to 6450 µs | 6579 to 6666 µs |
| other window width | 1881 to 3572 µs | 1818 to 3328 µs |
| a text of the same height | 0.3 µs | 0.3 µs |
| one more line in the sidebar | 0.6 µs | 0.6 µs |
| one more line in the list | 198 to 199 µs | 204 to 205 µs |

A full layout is 2.6% slower and a line in the list 3%. No single commit causes it. The second row jumps between two values with both.

## Questions
All four are proposals for chapter 11. None of them is in the way of anything.

1. Say that $M$ in *Share* is at most 10⁹, and with it every size. *Recommended*: the engine does it now, and "unlimited" is already that number.
2. Say that the height of the window also limits the width of a layer with a `ratio`. The engine does it on purpose and has a test for it.
3. The promise of 1/64px can't hold beyond 16,384px, because places have 32 bits. 100,000 rows of 40.3px: an edge is 0.125px off, and two neighbors are up to 0.25px apart. A million rows: 2px and 4px. Whole heights are exact. *Recommended*: say it, and later place long lists in parts.
4. Say how many columns and rows a view can cover. The scene cuts at 1000 without a message.

One case can still double: a program whose own width depends on which of two different widths it asked for, at each level. No sensible program was found that does.

## For others
- **Rules 140, 78 and 79** of [additions.md](../../design/additions.md#18-what-eight-more-programs-asked-for): no correction changes them, and no new test holds on to the old rules. Whoever builds 79 meets two corrections in the same functions: heights are cut at 10⁹ in `finish_height`, and `place_children` runs a program again if its last run had another height as its limit (`RAN_FOR_HEIGHT`).
- **`mosaic_scene`**: nobody uses `Layout::too_deep`, so the 65th `layout` is empty without a message.
- **Terminals**, by reading and not tried: `LayoutStyle::quantized` rounds the `gap` of a layer as a width, also for `.above` and `.below`, where it is a height.
- **`spec/model/layout.py`** counts `0fr` as no weight. By the wording of the specification it is one, of 0, and the engine reads it so now. Its random trees don't have any. It also has no layers, no sticky views and no program that looks at `limits.height`, which is where the mistakes 2 to 4 were.
- **`mosaic_js`**: somebody with a browser should run `MOSAIC_BROWSER=1 cargo test -p mosaic_js --test css`. Whether browsers agree about `0fr` columns wasn't tried either.
