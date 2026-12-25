# The third part of the library

Status: ready
Updated: 2026-12-25 09:03 UTC
Paths: `std/ui`, `std/core`, `site/previews`, `site/shots`, `assets/fonts`. For the layout of `Grid`, also `crates/mosaic_layout`, its part of `crates/mosaic_js`, chapter 11 and `docs/design/css-mapping.md`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

- **Three mistakes of `library-2` are corrected**, which my tests didn't show, because they run without the checker's own tests. A distance of `100px` in a test of `std/ui/overlays.mos` made 47 tests of the checker fail, and 11 in the tools, the previews and the random programs. The words that `mosaic docs` knows weren't sorted. The checker left out the code of a `gesture` of the library if only a part of the library was checked, so `PhotoViewer` couldn't be shown with `mosaic tree`: it is the first component of the library that has one.
- **Arrow keys follow the direction of the writing** in `Slider`, `SplitPane`, `Tree`, `Calendar` and the date fields: the thumb, the line and the focus go to where the key points. `Key.leads_back(direction)` and `Key.leads_on(direction)` are there for every program.
- **Arrows that mean back and on are turned** where lines begin on the right: in `Page`, `Bar`, `Breadcrumbs`, `Pagination`, `Calendar`, `Disclosure`, `ListRow`, `Tree` and `PhotoViewer`.
- **Several entries of a `Tree` can be chosen**: `chosen: bind picked`, with a box before each and the keys of `RowList`. Control+A takes all that can be seen. What is chosen in a folder stays so when the folder is closed. `Tree` stands in `lists.mos` now, with what it shares with the other lists.
- **Inter shows what is written** (L 62): `->`, `=>` and `5x5` stay as they are. The colon in 12:30 and the signs between capitals stand higher, as before, drawn point for point the same. `crates/mosaic_text/tools/subset_fonts.py` makes the files.
- **The site has pictures** of `Countdown`, `PhotoViewer`, `SelectionBar` and `TileList`, light and dark, and new ones of `Steps`. They showed a mistake: at the corners of a chosen tile, the picture was seen between the two edges. The inner edge is rounder now.
- The painter of the site knows the fields that keys, windows and apps have now.

## To go on

The four large parts come as `library-4`, so that this one can be joined soon.

| Branch | What | How far |
| --- | --- | --- |
| `local/library-2-grid` | `rows`, `.fill`, `most`, `column_span: .all`, what `align` means in a `Grid` | Built, being fitted to the newest shared branch |
| `local/library-2-core` | Rounding, sets, `Random(seed:)`, `Url`, HTTP, base64, formats of dates | Built, being tested |
| `local/library-2-platform` | `font.body.measure(…)`, `storage.problem`, `clipboard.write_text`, `notifications.ask()`, `PointerKind`, tests | Built, being tested |
| `local/library-2-asset` | `asset.text`, `asset.names`, all icons, the colors of charts | Built, being fitted to the newest shared branch |

After them: what [the entries](library-2-entries.md#what-needs-the-engine) need from the engine.

## How it was tested

| What | Result |
| --- | --- |
| All tests, as `Whole` runs them, on GitHub: run 51756133103 for `76292d9a` | 59 tests that fail on the shared branch `8d041192` (run 51754207011) pass here: 47 of the checker, 4 of the tools, 4 of the previews and 4 of the random programs. The other 48 fail there, too, and [`whole`](whole.md) has them in hand. One more is chance: in `javascript_calls_functions_of_the_program`, `gcc` itself breaks off while it links, as it does in 4 of 11 earlier runs of other branches; see [Findings](#findings) |
| `CI` on GitHub, run 51756137612 for `76292d9a` | All tests pass. `Format and lint` and `Browser runtime` fail, as they do on the shared branch (run 51754207073): the first at `crates/mosaic_solver/src/near.rs:186`, the second at an `svg` with `display: block;` in `examples.node.mjs` |
| The tests of `lists.mos`, `panes.mos`, `dates.mos` and `overlays.mos` | 23, 21, 12 and 5 pass. New are three for choosing in a tree, and four from right to left: for the tree, the split pane, the calendar and, in `fields.mos`, the slider |
| Inter, each new letter against the old one | `12:30`, `A-B`, `(AB)` and `<3` are drawn point for point the same; `->`, `=>` and `5x5` are drawn as they are written |
| The site, built with this branch | 1,211 pages, 284,805 links, no problems |
| A picture from right to left of `Page`, `Pagination`, `Breadcrumbs`, `Calendar` and `Slider`, looked at | Arrows, days and the thumb go the right way |

`local/join` has corrected the distance in `overlays.mos` in the same way at `ff336b14`. Both branches merge without a conflict.

## Questions

1. **Should an icon that points along a line be turned by itself where lines begin on the right?** Today `Icon(.arrow_left)` always points left, so each program has to ask for `direction`, and most won't. On Android and in SF Symbols there are names for "back" and "forward" beside "left" and "right". My proposal: `.arrow_back`, `.arrow_forward`, `.chevron_back` and `.chevron_forward`, which are turned, and the library and the skill use them.
2. Chapter 13 says that Right still runs `increment` in a window from right to left. A `Slider` now goes by its thumb instead, so Left makes it larger there. Should the engines do the same for every `increment`?
3. For item 11 of [additions, 20](../../design/additions.md) a property was planned that tells assistive technology that several can be chosen. It needs none: a `.list_box`, a `.tree` or a `.table` whose entries have `checked` lets people choose several, so all runtimes can say so by themselves. Shall I do that in the scene, with the two generators for the cloud?

## For others

- **A correction to my report on `library-2`.** "All crates" was wrong there: `CI` on our branches tests only the crates that `ci.yml` lists, without the checker, the generators, the tools and the tests of the interpreter that need the checker. `Whole` has run for this branch, and its results stand above.
- **Another correction**: the finding that a component can't ask for the direction of the writing was wrong. `direction` is there, as chapter 10 says.
- **To test all of a branch on GitHub**, push a copy of it whose `whole.yml` names its branch and that has no other workflow. That takes twelve runners for half an hour, so only before a branch is `ready`.

## Findings

- **`gcc` 15 breaks off by chance in one of the native tests**, `javascript_calls_functions_of_the_program`: "lto1: internal compiler error: resolution sub id 0xfff5ac856d2d71b3 not in object file", with another number each time. I looked at 14 runs of `Whole`: it happened in 6 of them, and in two of those the shared branch itself was tested (51750425669, 51734817071). The number is random in `gcc`, so `-frandom-seed=` with the name of the file could help. I haven't tried it.
