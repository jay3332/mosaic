# Serious findings about text and input
Status: ready
Updated: 2026-12-25 21:43 UTC
Paths: `crates/mosaic_scene/src/{input,access,paint,present,scene,geometry}`, `crates/mosaic_interp/src/runtime/events.rs`, `crates/mosaic_interp/src/testing/hands.rs`, `crates/mosaic_check/src/body/view/text.rs`, `crates/mosaic_check/src/comps/rules/labels.rs`, tests beside them, chapter 13

From [chapter-12-13.md](../findings/chapter-12-13.md), what the list in [`attack-12-13-fixes`](attack-12-13-fixes.md) left.

## Done

Serious:

- **12-13.2: a press whose view is disabled ends for all who heard it begin.** They get `pointer_cancel`, and a drag gets `.cancelled`, at once and also without a further event.
- **12-13.4: a new press of the same pointer forgets the one before**, so `claim()` no longer takes one that ended on something disabled.
- **12-13.32: a modal layer that is `inert` itself keeps everybody from what is behind it**: the pointer, Tab, Enter and Escape. When it is no longer `inert`, it takes the focus like a new one.
- **12-13.57: a link in a `Text` shows its ring**, around its letters on each line.
- **12-13.63: `Text(color: …, text: "a") { "b" }` is an error** like `Text("a") { "b" }`.

Normal:

- **12-13.6**: `focus.to` in a gesture looks in the component that attaches the gesture.
- **12-13.33**: for `access.no_label`, what is in a layer is no name, and the `label` of something inside only counts if that is a picture.
- **12-13.34**: `offset`, `delta` and `velocity` of a drag count in the view around the dragged one, so it stays under the pointer when something around it is turned or scaled. A finger scrolls at the right speed there too.
- **12-13.35**: the secondary button and a long press close layers before their handler runs, so there is one menu at a time.
- **12-13.56**: `label: .decorative` on something that Tab goes to is an error.
- **12-13.58**: a link in a long text is scrolled into sight when it gets the focus, and a test can click it.

Each has its sentence in chapter 13 and a test: `mosaic_scene/src/tests` and `mosaic_interp/tests/library/presses.mos`.

## How it was tested

- All tests of `mosaic_check`, `mosaic_scene` and `mosaic_interp` before the shared branch was taken in: 1,080 pass, 3 fail. One was an example that the new rule about names found (`ports/sqlime`, corrected). The other two failed on the shared branch as well.
- With the shared branch of 21:30 UTC: the unit tests of the three crates, the components and `library` of `mosaic_interp`, and `library` of `mosaic_check`: all pass but `what_nobody_uses_may_be_impossible`, which `attack-fix-2` corrects. `golden` and `examples` passed with the shared branch of 20:55. Clippy says nothing about the three crates.
- Not run: `mosaic_prove`, `mosaic_js`, `mosaic_c`, `mosaic_tools`, `mosaic_cli`, `mosaic_lsp`, the ports' own tests, and anything on Linux or Windows.

Two tests of the shared branch that failed here are corrected: `names_of_files` wrote `B.md` and `b.md` into one folder, which are one file on macOS, and `stops.mos` expected texts on one line to be read as two.

## Questions

None.

## To go on

- 12-13.5 (a `Scroll` under a gesture with `on wheel` in one phase only) waits for `space-3d`, where a handler for `wheel` can answer.
- Nobody has begun 12-13.7, 9 to 13, 15, 16, 28 to 31, 51, 61, 66 and 67. For 12-13.51, `Scene::own_rect` has the letters of a `Span` now.

## For others

- `mosaic_js`: look whether pages do the same for 12-13.2, 4, 6, 32, 34 and 35. `mosaic_interp/tests/library/presses.mos` has programs for most of them.
- `std/ui`: 12-13.18, `RadioGroup` and `Segments` send `change` twice after an arrow key that did nothing.
