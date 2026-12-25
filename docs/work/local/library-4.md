# The fourth part of the library

Status: working
Updated: 2026-12-25 10:42 UTC
Paths: `std/ui`, `std/core`, `std/icons`, `tools/icons.py`, `site/previews`, `site/shots`. For what the library needs from the engine: `crates/mosaic_scene`, `mosaic_layout`, `mosaic_abi`, `mosaic_rt`, `mosaic_tui`, and their parts of `mosaic_interp`, `mosaic_js` and `mosaic_c`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

- **An `Image` can stay at an edge**: `align: .top` shows the upper end of a picture that is cut, and `.bottom_end` puts a small one into the corner. `.center` is the default, as before. The web does it with `object-position`.
- **Lines have joins**: `Stroke(join: .round)` and `.bevel` beside `.miter`, which is the default everywhere now. Before, the web drew round corners and all others pointed ones. `dash_offset` lets dashes move. The charts of the library use round corners and no longer look for sharp ones themselves.
- **Two pointers for corners**: `.resize_diagonal_up` and `.resize_diagonal_down`.
- **Entries of a menu that can be checked** have a role of their own for assistive technology, in windows and on the web: a screen reader says "checked" and "not checked".
- **Icons that mean "back" and "on" follow the line** (question 1 of [`library-3`](library-3.md#questions)): `.arrow_back`, `.arrow_forward`, `.chevron_back` and `.chevron_forward`. `IconData` has `mirrors: true` for that, also for own icons. The library no longer asks for the direction to choose an arrow, and eleven files of the examples use the new names where they mean "back". The documentation of `.arrow_left` and the other three says that they always point to their side, and `mosaic icons back` finds `.arrow_back` first.
- **Lists say that several entries can be chosen** (question 3): a `.list_box`, a `.tree` or a `.table` where an entry says that it isn't `checked`, or two are. My rule in the report was too simple: the list of a `Combobox` marks its one chosen entry with `checked`, too, and leaves the others unset. On the web a `.table` doesn't say it, because ARIA doesn't allow it there.

`MOS_INTERFACE` is 12 on this branch, because `moments-2` takes 11.

## To go on

The four large parts come next, one after the other. Each is built, and brought up to the newest shared branch now.

| Branch | What |
| --- | --- |
| `local/library-2-grid` | `rows`, `.fill`, `most`, `column_span: .all`, what `align` means in a `Grid` |
| `local/library-2-core` | Rounding, sets, `Random(seed:)`, `Url`, HTTP, base64, formats of dates |
| `local/library-2-platform` | `font.body.measure(…)`, `storage.problem`, `clipboard.write_text`, `notifications.ask()`, `PointerKind`, tests |
| `local/library-2-asset` | `asset.text`, `asset.names`, all icons, the colors of charts |

## How it was tested

The part for the engine, with the shared branch of 10:25 taken in: eleven of the twelve jobs of `Whole` ran ([51771029502](https://github.com/jay3332/mosaic/actions/runs/51771029502)). Compared with the shared branch itself ([51768051227](https://github.com/jay3332/mosaic/actions/runs/51768051227)), nothing new fails, and two tests of `Native`, `blocks_of_the_examples` and `library`, pass again. 24 others fail in both. The prover was stopped before it had finished, so that others get the machines. The four large parts aren't in it yet.

Somebody who hadn't written the part for the engine read it, and found ten mistakes. Eight are corrected, with tests for the four that mattered: icons that follow the line never turned in a real page, because the rules for right to left were only written for programs with a context `direction`, which only tests have; an icon that differs from the one before only in following the line kept the old answer; a list went on saying that several can be chosen when that was over; and it counted checkboxes and the entries of inner lists. The other two are under *Findings*.

## Questions

None.

## For others

- For the engineers of `crates/mosaic_js/src` and `crates/mosaic_c/src`: this branch changes `css/look.rs`, `css/cascade.rs`, `css/finish.rs`, `code/view/meaning.rs`, `code/view/special.rs` and `code/view/start.rs` in the first, and `runtime/include/mosaic.h` with its tests in the second.
- For `phone`: `site/lib/icons.mjs` knows icons that have `mirrors: true`.
- For the engineer of `mosaic_c`: `crates/mosaic_c/src/whole/library.rs` builds the library of the runtime one at a time now, in a commit of its own. The file for it had a name for each process, but tests build in several threads of one, so they took it away from each other. That is why two tests of `Native` have failed in every run of `Whole`. The other 14 have other reasons.
- For the cloud: `whole.yml` runs the tests of `mosaic_scene` with the feature `accesskit` now, in a commit of its own. Without it, all of `crates/mosaic_scene/src/tests/kit.rs` was left out, and it could stop compiling without anybody seeing it.

## Findings

- On the web, `offset_x`, gradients from `.start` and the `align` of an `Image` only change their side in programs that ask for `direction`, or have an icon that follows the line. If somebody puts another program into a page with `dir="rtl"`, its rows are mirrored and these aren't. I would write these rules whenever a program uses one of them; it costs some 60 letters. That is for the engineer of `mosaic_js` to decide.
- On the web, an entry of a menu whose role is calculated (`role: if a { .menu_item } else { .button }`) and that can be checked stays a `menuitem`, for which ARIA has no `aria-checked`. In the scene it is right.
- "⌘+" is written as "+⌘" from right to left. Texts that always run from left to right would need a way to say so.
