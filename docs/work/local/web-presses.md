# Presses on pages end as in the scene

Status: working
Updated: 2026-12-28 10:44 UTC
Paths: crates/mosaic_js (`runtime/src/{event,layer,hands,tree}.js`, `src/code/view`)

By the ninth machine, on top of `local/joins-syntax`. The programs are in `crates/mosaic_interp/tests/library/presses.mos`.

## Done

Written, not compiled yet:

- **A press ends when something in it becomes `disabled` or `inert`** (`checkPresses`, at the end of a turn). Who has heard of its beginning gets `pointer_cancel`, and a drag `.cancelled`. Only programs with a press and with something that can become so have the code (part `LOST`).
- An `inert` dialog isn't closed by Escape, the button to go back, or a click beside it.
- `focus.to` in a gesture finds the views of the component that attaches it, also inside of `if` and `for`. Those views weren't marked before.
- A test that presses Tab tells a `Scroll` that it has moved, as it does for the arrow keys.

## How it was tested

Not yet.

## Questions

None.

## For others

Nothing yet.
