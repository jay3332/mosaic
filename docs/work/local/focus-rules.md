# Rules about the focus

Status: working
Updated:
Paths: crates/mosaic_scene/src/input, crates/mosaic_rt/src/{runtime.rs,services}, crates/mosaic_c/runtime/include, crates/mosaic_js/{src/code/view,runtime/src/focus.js}, crates/mosaic_interp/src/runtime/events.rs, crates/mosaic_check/src/problems/focus.rs

## Done

- `focus.to` (66, L 3) goes on in the components around the one that calls, one after the other, and never looks inside of others. The warning `focus.no_view` knows the `id`s of all components that can be around.
- `focusable: false` (L 8) on a control leaves it out for Tab and for the arrows of a `focus_group`, whatever its `tab_index`. A press and `focus.to` still reach it.
- This branch has `local/service-generics` in it.

Still to do: `blur` of what is around (76, 169), `focus.is_typing` (169), `focus.back()` (43).

## How it was tested

Nothing has run yet. `crates/mosaic_interp/tests/library/focus.mos` fails with the command from before, in both tests.
