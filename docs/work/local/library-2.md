# The second part of the library
Status: working
Updated: 2026-12-25 04:49 UTC
Paths: `std/ui`, and `std/core` for what isn't in `core-2`. For the layout of `Grid`, also `crates/mosaic_layout`, its part of `crates/mosaic_js`, chapter 11 and `docs/design/css-mapping.md`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

Nothing is joined into this branch yet. Four of the five parts are being built at the same time, each on a branch of its own.

## To go on

This machine may be switched off at any time. What there is then:

| Branch | What | How far, when this was written |
| --- | --- | --- |
| `local/library-2-grid` | `rows`, `.fill`, `most`, `column_span: .all`, what `align` means in a `Grid` | The rules are in chapter 11, in the model and in `mosaic_layout`. Next come `mosaic_prove`, the generator of CSS, the values from the library to the engine, and the programs with `Grid(align:)` |
| `local/library-2-core` | Rounding, sets, `Random(seed:)`, `Url`, HTTP, base64 | Rounding, `std/core/bytes.mos` and most of `std/core/url.mos`. Next come `Random(seed:)` and HTTP |
| `local/library-2-platform` | `font.body.measure(…)`, `storage.problem`, `clipboard.write_text`, `notifications.ask()`, `PointerKind`, tests | `measure` is in all runtimes, with its first tests. The rest isn't begun |
| `local/library-2-asset` | `asset.text`, `asset.names`, all icons, the colors of charts | Only read so far |
| none | `ui`: the components | Not begun |

These branches are saved every ten minutes as they are, also in the middle of a change. So the newest commit of one may not compile. Each has all of its work in its last commit: `git diff local/library-2 origin/local/library-2-grid` shows it.

To join them: one after the other into `local/library-2`. They were kept apart by paths, but some of them add a number to the same lists for C (`mosaic_abi`, `mosaic.h`, the intrinsics of `mosaic_ir`). There the later one takes the next number.

After the parts: `ui`, and the list for the library in [additions 21](../../design/additions.md#21-what-the-third-round-of-the-look-asked-for), first choosing several rows of a `Table`, a `RowList` and a `Grid`.

## How it was tested

Nothing yet beyond the tests in the parts.

## Questions

## For others
