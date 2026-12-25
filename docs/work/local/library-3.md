# The third part of the library

Status: working
Updated: 2026-12-25 08:34 UTC
Paths: `std/ui`, `std/core`, `site/previews`, `site/shots`, `assets/fonts`. For the layout of `Grid`, also `crates/mosaic_layout`, its part of `crates/mosaic_js`, chapter 11 and `docs/design/css-mapping.md`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

- **Three mistakes of `library-2` are corrected**, which my tests didn't show, because they run without the checker's own tests. A distance of `100px` in a test of `std/ui/overlays.mos` made 51 tests of the checker fail, and others in the tools, the previews and the random programs. The words that `mosaic docs` knows weren't sorted. The checker left out the code of a `gesture` of the library if only a part of the library was checked, so `PhotoViewer` couldn't be shown with `mosaic tree`: it is the first component of the library that has one.
- **Arrow keys follow the direction of the writing** in `Slider`, `SplitPane`, `Tree`, `Calendar` and the date fields: the thumb, the line and the focus go to where the key points. `Key.leads_back(direction)` and `Key.leads_on(direction)` are there for every program.
- **Arrows that mean back and on are turned** where lines begin on the right: in `Page`, `Bar`, `Breadcrumbs`, `Pagination`, `Calendar`, `Disclosure`, `ListRow`, `Tree` and `PhotoViewer`.
- **Several entries of a `Tree` can be chosen**: `chosen: bind picked`, with a box before each and the keys of `RowList`. Control+A takes all that can be seen. What is chosen in a folder stays so when the folder is closed. `Tree` stands in `lists.mos` now, with what it shares with the other lists.
- **Inter shows what is written** (L 62): `->`, `=>` and `5x5` stay as they are. The colon in 12:30 and the signs between capitals stand higher, as before, drawn point for point the same. `crates/mosaic_text/tools/subset_fonts.py` makes the files.
- The painter of the site knows the fields that keys, windows and apps have now.

## To go on

| Branch | What | How far |
| --- | --- | --- |
| `local/library-2-grid` | `rows`, `.fill`, `most`, `column_span: .all`, what `align` means in a `Grid` | Built, being fitted to the newest shared branch |
| `local/library-2-core` | Rounding, sets, `Random(seed:)`, `Url`, HTTP, base64, formats of dates | Built, being tested |
| `local/library-2-platform` | `font.body.measure(…)`, `storage.problem`, `clipboard.write_text`, `notifications.ask()`, `PointerKind`, tests | Built, being tested |
| `local/library-2-asset` | `asset.text`, `asset.names`, all icons, the colors of charts | Built, being fitted to the newest shared branch |
| here | Pictures of `selection_bar`, `tile_list`, `countdown`, `photo_viewer`, `steps` for the site | The painter is being built |

After them: what [the entries](library-2-entries.md#what-needs-the-engine) need from the engine.

## How it was tested

Not yet as a whole.

## Questions

1. **Should an icon that points along a line be turned by itself where lines begin on the right?** Today `Icon(.arrow_left)` always points left, so each program has to ask for `direction`, and most won't. On Android and in SF Symbols there are names for "back" and "forward" beside "left" and "right". My proposal: `.arrow_back`, `.arrow_forward`, `.chevron_back` and `.chevron_forward`, which are turned, and the library and the skill use them.
2. Chapter 13 says that Right still runs `increment` in a window from right to left. A `Slider` now goes by its thumb instead, so Left makes it larger there. Should the engines do the same for every `increment`?

3. For item 11 of [additions, 20](../../design/additions.md) a property was planned that tells assistive technology that several can be chosen. It needs none: a `.list_box`, a `.tree` or a `.table` whose entries have `checked` lets people choose several, so all runtimes can say so by themselves. Shall I do that in the scene, with the two generators for the cloud?

## For others

- **A correction to my report on `library-2`.** "All crates" was wrong there: `CI` on our branches tests only the crates that `ci.yml` lists, without the checker, the generators, the tools and the tests of the interpreter that need the checker. I ran `Whole` for the state after it. Its results stand above under *How it was tested*.
- **Another correction**: the finding that a component can't ask for the direction of the writing was wrong. `direction` is there, as chapter 10 says.
- **To test all of a branch on GitHub**, push a copy of it whose `whole.yml` names its branch and that has no other workflow. That takes twelve runners for half an hour, so only before a branch is `ready`.

## Findings

Nothing new yet.
