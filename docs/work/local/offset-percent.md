# Offsets in parts of the view's own size

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `docs/design/additions.md` (section 4), `std/core/style.mos`, `std/ui`, `crates/mosaic_abi`, `crates/mosaic_check`, `crates/mosaic_ir/src/offsets.rs`, `crates/mosaic_scene`, `crates/mosaic_interp`, `crates/mosaic_rt`, `crates/mosaic_c/runtime`, `crates/mosaic_js`, `crates/mosaic_prove`, `crates/mosaic_tools/src/why`, `crates/mosaic_fuzz`, and the specification, guide, skills and ports

## Done

- `offset_x: 50%` and `offset_y: -100%` move a view by a part of its **own** size, as an argument, in a `set`, and in `enter` and `exit`. `width: 50%` stays a part of the parent.
- `struct Offset { length: px, part: Ratio }`. A `px` and a `Ratio` become one, and `Offset(-8px, 100%)` is the sum.
- The size is that of the moment: when the view grows, it moves along. From right to left, a part goes to the left like a length.
- The length and the part move independently, so nothing jumps between `8px` and `100%`. A rule with a length alone also ends the part.
- Two properties in the ABI, `offset_x_part` and `offset_y_part`. A program whose parts are all 0 gets neither.
- JavaScript writes percentages of `translate`. The prover knows the places, and `mosaic why` shows both numbers.
- `"-50%"` as a text is corrected, and `calc(…)` gets a note about `Offset`. There is no new code of an error.
- `Sheet`, the drawer of `SidebarLayout` and the panel of `DetailLayout` slide by `100%` of themselves, no longer by `420px`, `360px` or `288px`. So do places in the ports of Jetsnack, the drawing board and Uptime.

**Left as they are**

- `swiping.mos` in the ports of Jetsnack and Compass, `PhotoViewer`, and the toasts of Sonner: there a finger moves the view, or the distance is also needed as a number.

**What isn't exact in JavaScript**

- When a spring is interrupted by a change from a length to a part or back, it goes on from the right place, but without the speed that it had.
- A view with `rotate` whose transition has a part goes there on a way that isn't quite straight. Both ends are right.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- **None of this has run as a whole.** Compiled here: `mosaic_abi` with its tests. All other Rust and the JavaScript were only read. The C of `examples/todo.c` and `tests/fake_scene.c` was looked at by `gcc -fsyntax-only`, which said nothing.
- The new library test `own_parts.mos` can't run with a finished command. A copy with the same distances written in `px` passes its 6 tests in the interpreter, so what it expects is right for these numbers.
- `spec/check_grammar.py` accepts all 654 files, `spec/properties.py --check` and `mosaic fmt --check` on the changed Mosaic files find nothing.

To run: `mosaic_check` (cases `style`), `mosaic_ir`, `mosaic_scene`, `mosaic_interp` (library), `mosaic_rt` (layout), `mosaic_c`, `mosaic_js` (css, views, `motion.page.js`), `mosaic_prove` (cases and library), `mosaic_tools`, `mosaic_bind`, `mosaic_fuzz`, the examples in the specification, and the tests of the ports.

Expected texts may have to change where generated code has a `Transition`: its offsets are structs now, `{0, 0}` in C and `{$length, $part}` in JavaScript. Pictures taken while a sheet slides can differ.

## Questions

None.

## For others

- A program in C that fills in `mos_transition` by hand has to write its offsets as `{length, part}`.
- Two offsets can't be added with `+` yet. Nobody needed it.
