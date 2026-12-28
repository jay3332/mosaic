# The prover decides more of the library
Status: working
Updated: 2026-12-28 19:28 UTC
Paths: `crates/mosaic_prove`

## Done
`everything_in_the_library_fits` decides 176 of 290 components (61 %), 168 before. In `std` alone it is 154 of 224, 146 before.

The reason "how many lines the line breaks in a text make" was misleading: a message lists everything in the whole component that isn't known exactly, not what the failing part depends on. Of the 78 components of `std` that were unknown, 33 failed at a `layout`, whose children could be anywhere. That was only the model: `arrange` never ran in it. Now it does (`boxes/custom.rs`, `exec/arrange.rs`), as often as in `mosaic_layout`: without limits for the natural width, at its width for the height, and once more if its height isn't the one that it asked for.

- A child is laid out for each width that `arrange` measures. Which children it places decides what is on the screen.
- Up to three children may be there or not: it runs once for each possibility.
- An example with a `layout` runs too, so there are refutations now, always from a run of `mosaic_layout`.
- Where the number of children isn't known (a slot, a list), where the code isn't followed or a property is more than numbers and conditions, children can be anywhere, as before.

## How it was tested
`tests/honest/layouts.mos` has twelve components with proved, refuted and unknown statements. `agree` lays out each of them in random runs, and everything that was proved holds in them.

The library test needs 3.4 GB on four cores and 2.6 GB on one, with and without this change.

## Questions
None yet.

## For others
- `Bar` (`std/ui/navigation.mos`): where it is lower than `control.bar` and `max_lines` is more than 1, `TextAfter` measures the title at its natural width and places it with less, so that it gets higher than the bar. It is in `MISTAKES` of `tests/library.rs`.
- `Pagination` (`std/ui/panes.mos`): with very large numbers not even "x of y" has room at 320 px, and it is cut without a sign. In `MISTAKES` too.
- `docs/design/proving.md` says about custom layouts that children are anywhere. It should say: "**Custom layouts**: `arrange` runs on the sizes of the model, if it is known which children there can be. Otherwise they are anywhere, with any size within their limits."
