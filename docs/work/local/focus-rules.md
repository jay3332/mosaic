# Rules about the focus

Status: ready
Updated:
Paths: crates/mosaic_scene/src/input, crates/mosaic_rt/src/{runtime.rs,services}, crates/mosaic_c/runtime/include, crates/mosaic_js/{src/code/view,runtime/src/focus.js}, crates/mosaic_interp/src/runtime/events.rs, crates/mosaic_check/src/problems/focus.rs

## Done

- `focus.to` (66, L 3) goes on in the components around the one that calls, one after the other, and never looks inside of others. The warning `focus.no_view` knows the `id`s of all components that can be around.
- `focusable: false` (L 8) on a control leaves it out for Tab and for the arrows of a `focus_group`, whatever its `tab_index`. A press and `focus.to` still reach it.
- This branch has `local/service-generics` in it.

- `blur` of what is around (76): if the view with the focus goes away, the views around it get no `blur` before the focus goes somewhere else. `focused` holds for none of them meanwhile, as in browsers.
- `focus.is_typing` (169): whether a `TextInput` has the focus, a value that views can read. The scene tells its host (`Host::typing_changed`), before `focus` and `blur`. With several windows it is about the one that has the keyboard. In C, `focus` is an instance since then, and `focus.to` looked for views in it, so it did nothing there (Try 52411557751). It asks the component that calls again.

- `focus.back()` (43): to what had the focus last outside of the component that calls, also if that goes away in this turn. The scene and the runtime of pages remember the last 32 views.
- After `focus.to`, native programs and the interpreter showed the ring also when a pointer was used last. Now it is as the specification says.

- Arrow keys in a grid (L 32): in a `focus_group: .both`, each arrow goes where it points, by the boxes of the items. Right at the end of a line goes on in the order, and Down after the last line begins again in the first one.
- Who has the last word (L 54): `focus.to` in the handler that closes a layer counts, before or after the change, with and without a motion. It was so already, and has tests now.

Still to do: `blur` of a field that is removed with the focus while the component with the handler stays (169).

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). `crates/mosaic_interp/tests/library/focus.mos` runs in all three. In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).
