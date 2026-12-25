# `page-state-2`: a new field has its default while a program changes

Status: ready
Updated: 2026-12-25 18:17 UTC
Paths: `crates/mosaic_js/runtime/src/again.js`, `crates/mosaic_js/src/code/{again,json,members}.rs`, `crates/mosaic_js/tests/again.rs`, `defaults` in `crates/mosaic_ir/src/mono.rs`, `to_value` in `crates/mosaic_interp/src/data.rs`, one test in `crates/mosaic_preview`, one option each in `mosaic_tools` and `mosaic_play`, and this

What the board asked for when it joined `page-state`.

## Done
- **Whoever adds a field or a part of a case with a default while a program runs keeps everything**, in a window, on a page and in the playground. The same goes for cases in another order and for another condition of a type, if the old value still meets it.
- Without a default nobody knows the new value, so that one state starts again, and all others stay.
- **In windows this never worked**, although the code for it was there: the defaults of fields were only kept in a program that reads JSON itself. `MonoOptions::defaults` keeps them now, for `mosaic run` and the playground only. What `mosaic build` makes is the same as before.
- On a page, a type that hasn't changed is copied exactly, as before. If it has, the state is read from JSON by its names. That can't be done for functions, and for maps whose keys aren't texts, whole numbers or cases without parts: those start again.

## How it was tested
- `tests/again.rs` in Chromium with seven versions of a program, three of them new, and a new test in `mosaic_preview`, which failed before.
- All tests of `mosaic_ir`, `mosaic_interp`, `mosaic_js` (with a browser), `mosaic_play`, `mosaic_tools` and `mosaic_preview`, and clippy. Only `rules_between_the_parts` in `mosaic_js/tests/seams.rs` fails: its program gives an `Icon` a `float?` as `stroke_width`, and the library takes a `float` on the shared branch.

## Questions
None.

## To go on
Web components, after `attack-16-17-fixes`.

## For others
Nothing.
