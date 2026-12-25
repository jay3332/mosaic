# The third part of the library

Status: working
Updated: 2026-12-25 08:26 UTC
Paths: `std/ui`, `std/core`, `site/previews`, `site/shots`, `assets/fonts`. For the layout of `Grid`, also `crates/mosaic_layout`, its part of `crates/mosaic_js`, chapter 11 and `docs/design/css-mapping.md`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

- **Arrow keys follow the direction of the writing** in `Slider`, `SplitPane`, `Tree`, `Calendar` and the date fields: the thumb, the line and the focus go to where the key points. `Key.leads_back(direction)` and `Key.leads_on(direction)` are there for every program.
- **Arrows that mean back and on are turned** where lines begin on the right: in `Page`, `Bar`, `Breadcrumbs`, `Pagination`, `Calendar`, `Disclosure`, `ListRow`, `Tree` and `PhotoViewer`.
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

After them: what [the entries](library-2-entries.md#what-needs-the-engine) need from the engine, and choosing several entries of a `Tree`.

## How it was tested

Not yet as a whole.

## Questions

1. **Should an icon that points along a line be turned by itself where lines begin on the right?** Today `Icon(.arrow_left)` always points left, so each program has to ask for `direction`, and most won't. On Android and in SF Symbols there are names for "back" and "forward" beside "left" and "right". My proposal: `.arrow_back`, `.arrow_forward`, `.chevron_back` and `.chevron_forward`, which are turned, and the library and the skill use them.
2. Chapter 13 says that Right still runs `increment` in a window from right to left. A `Slider` now goes by its thumb instead, so Left makes it larger there. Should the engines do the same for every `increment`?

## For others

- **A correction to my report on `library-2`.** "All crates" was wrong there: `CI` on our branches tests only the crates that `ci.yml` lists, without the checker, the generators, the tools and the tests of the interpreter that need the checker. I ran `Whole` for the state after it. Its results stand above under *How it was tested*.
- **Another correction**: the finding that a component can't ask for the direction of the writing was wrong. `direction` is there, as chapter 10 says.
- **To test all of a branch on GitHub**, push a copy of it whose `whole.yml` names its branch and that has no other workflow. That takes twelve runners for half an hour, so only before a branch is `ready`.

## Findings

Nothing new yet.
