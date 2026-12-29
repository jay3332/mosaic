# Large tables

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `std/ui/lists.mos`, `docs/design/additions.md`, `docs/design/cores.md`, `docs/guide/06-lists.md`, `skills/mosaic/references/components.md` and its copy in `editors/agents`

Entry 2 of [what is still missing](../../design/additions.md#what-is-still-missing). Written and tried in the interpreter. Nothing was compiled, and no browser has shown it.

## Done

**Was there already**, and is used as it is: `Column(lazy: true)`, `sticky`, and a `focus_group` with Up, Down, Home and End around the rows that can be pressed or chosen. `ScrollPosition.item` is of no use here: it finds no row that isn't made, and the table doesn't own the scroll that it would have to move.

**New**, for a `Table` that has, or has had, more than 200 rows. A smaller one is made as before.

- Only the rows near the visible part exist. That goes by the page or by the `Scroll` around the table, so there is no new property. The `RowList` that a table with `row:` becomes on narrow screens does the same. A `RowList` alone still makes all rows.
- The head sticks to the top of that scroll, and goes sideways with the rows. It has a horizontal scroll of its own, because `sticky` goes by the nearest scroll.
- Up, Down, Page Up, Page Down (ten rows), Home and End go to every row, also with Shift and Up or Down where rows are chosen. For a row that doesn't exist yet, something empty at its place gets the focus for a moment. That scrolls there, the row is made, and takes the focus.
- A table that gets short again keeps this form, so that the row with the focus isn't made anew.

A component in a cell loses its state when its row is scrolled far away, as in every lazy column. The documentation of `Table` says so.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).

On the small machine (2 cores, Debian 12), with a finished command `mosaic` and `std/ui/lists.mos` as a module of a program. It needed nothing newer than that build.

- `mosaic check`, `mosaic fmt --check`, and `mosaic test`: the 29 tests of the file and 5 new ones pass.
- Seven pictures of a table with 8 rows, before and after: wide, narrow, as a list, in a card, dark, empty, from right to left, after sorting, choosing and keys. All are the same, byte by byte.
- Pictures of 1,000 rows, looked at: chosen, sorted, in a card, dark, as a list, from right to left, with rows of different heights, short again, empty.

`mosaic profile` in the interpreter, 900 × 700, three columns, without `chosen`. A program that is built is faster, so only compare the columns:

| Rows | First frame before | after | Sort before | after |
| --- | --- | --- | --- | --- |
| 10 | 5 ms | 5 ms | 1.1 ms | 1.1 ms |
| 1,000 | 86 ms | 10 ms | 73 ms | 19 ms |
| 10,000 | 1,048 ms | 27 ms | 895 ms | 196 ms |

Three runs each, but one for 10,000 before. What is left of a sort is the sorting itself.

**It costs size on the web.** The `app.js` of a program with a `Table` of changing rows grows from 39.9 to 58.3 kB, packed with gzip from 16.1 to 21.1 kB, whether the table is long or not. A program with a `RowList` and no `Table` grows by 0.1 kB packed.

Not tried: terminals, screen readers.

## Questions

1. [cores.md, section 12](../../design/cores.md#12-millions-of-rows) wants a property `lazy`, with which a table scrolls by itself. This does without: it begins by itself with 200 rows, and also works in a page that scrolls. The property can still come later. Is that fine?
2. Are 5 kB on the web for each program with a `Table` fine? Otherwise it has to be a component of its own, or a property that is written out.

## For others

- **`mosaic_scene`, `input/wheel.rs`, `offset_to_see`: a view that gets the focus is scrolled behind what sticks.** With a head of 40px and `sticky: .top` in a `Scroll` of 200px, Down 30 times and Up 20 times leaves the row with the focus at 0px, behind the head. So Up, Page Up and Home in a long table end at a row that nobody sees, until this is corrected. `offset_for_item` in `wish.rs` already counts what is `covered`; the same is needed here. In `mosaic_js`, `giveFocus` in `runtime/src/focus.js` calls `el.focus()` and leaves the scrolling to the browser, which knows nothing of the head either. That was read, not tried.
- **`mosaic_js`, `runtime/src/scroll.js`, `fillLazy`**: chapter 9 says that the items before and after the one with the focus stay too, because Tab goes there. `isHeld` keeps only the item itself. Read, not tried.
- **No property says how many rows there are** (`aria-rowcount`, `aria-rowindex`). A screen reader hears only of the rows that exist. Section 12 of `cores.md` wants it.
- Without anything that scrolls around the table, End leads to a row that is never made, and the focus stays at the empty place for it.
