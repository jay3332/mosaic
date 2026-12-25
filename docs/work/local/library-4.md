# The fourth part of the library

Status: working
Updated: 2026-12-25 09:38 UTC
Paths: `std/ui`, `std/core`, `std/icons`, `tools/icons.py`, `site/previews`, `site/shots`. For what the library needs from the engine: `crates/mosaic_scene`, `mosaic_layout`, `mosaic_abi`, `mosaic_rt`, `mosaic_tui`, and their parts of `mosaic_interp`, `mosaic_js` and `mosaic_c`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

- **An `Image` can stay at an edge**: `align: .top` shows the upper end of a picture that is cut, and `.bottom_end` puts a small one into the corner. `.center` is the default, as before. The web does it with `object-position`.
- **Lines have joins**: `Stroke(join: .round)` and `.bevel` beside `.miter`, which is the default everywhere now. Before, the web drew round corners and all others pointed ones. `dash_offset` lets dashes move. The charts of the library use round corners and no longer look for sharp ones themselves.
- **Two pointers for corners**: `.resize_diagonal_up` and `.resize_diagonal_down`.
- **Entries of a menu that can be checked** have a role of their own for assistive technology, in windows and on the web: a screen reader says "checked" and "not checked".
- **Icons that mean "back" and "on" follow the line** (question 1 of [`library-3`](library-3.md#questions)): `.arrow_back`, `.arrow_forward`, `.chevron_back` and `.chevron_forward`. `IconData` has `mirrors: true` for that, also for own icons. The library no longer asks for the direction to choose an arrow, and eleven files of the examples use the new names where they mean "back". The documentation of `.arrow_left` and the other three says that they always point to their side, and `mosaic icons back` finds `.arrow_back` first.
- **Lists say that several entries can be chosen** (question 3): a `.list_box`, a `.tree` or a `.table` where an entry says that it isn't `checked`, or two are. My rule in the report was too simple: the list of a `Combobox` marks its one chosen entry with `checked`, too, and leaves the others unset. On the web a `.table` doesn't say it, because ARIA doesn't allow it there.

`MOS_INTERFACE` is 10 on this branch.

## To go on

The four large parts come next, one after the other. Each is built, and brought up to the newest shared branch now.

| Branch | What |
| --- | --- |
| `local/library-2-grid` | `rows`, `.fill`, `most`, `column_span: .all`, what `align` means in a `Grid` |
| `local/library-2-core` | Rounding, sets, `Random(seed:)`, `Url`, HTTP, base64, formats of dates |
| `local/library-2-platform` | `font.body.measure(…)`, `storage.problem`, `clipboard.write_text`, `notifications.ask()`, `PointerKind`, tests |
| `local/library-2-asset` | `asset.text`, `asset.names`, all icons, the colors of charts |

## How it was tested

Not yet as a whole.

## Questions

None.

## For others

- For the engineers of `crates/mosaic_js/src` and `crates/mosaic_c/src`: this branch changes `css/look.rs`, `css/cascade.rs`, `css/finish.rs`, `code/view/meaning.rs`, `code/view/special.rs` and `code/view/start.rs` in the first, and `runtime/include/mosaic.h` with its tests in the second.
- For `phone`: `site/lib/icons.mjs` knows icons that have `mirrors: true`.
- For the cloud: `whole.yml` runs the tests of `mosaic_scene` with the feature `accesskit` now, in a commit of its own. Without it, all of `crates/mosaic_scene/src/tests/kit.rs` was left out, and it could stop compiling without anybody seeing it.

## Findings

- "⌘+" is written as "+⌘" from right to left. Texts that always run from left to right would need a way to say so.
