# The second part of language-3
Status: working
Updated: 2026-12-25 10:25 UTC
Paths: this report, and those of [`language-3`](language-3.md). Also `mosaic_abi`, `mosaic_scene` and `mosaic_prove` for `self.hovered` and the limits, `docs/guide/11-async.md`, and `examples/ports/uptime`

`can_hover` and points 3 and 5 to 8 of [`language-3`](../board.md#language-3), on top of the first part. Point 4 waits for `ScenePart`.

## Done
Each with its rule, chapter and cases:

- **`can_hover` (point 2)**, `807da050`. True in tests, tools and windows with a mouse; false in terminals, on phones, and with `--touch`. `MOS_INTERFACE` is 10, because `moments-2` takes 9.
- **`self.hovered`, `self.pressed`, `self.focused` (point 3)**, `066c3615`. In the interpreter. They are ordinary `bool`s of the component, so they also stand in `if`, `computed`, `theme:` and `watch`, and not only in a `when`.
- **Groups of tokens belong to packages (point 5)**. The names did already. The rule is in `language.md` now, with a test. That two packages can both have a `color.toast` is step 6 of [`themes.md`](../../design/themes.md#16-in-which-order), after `stacks`.
- **Limits can be `50%` or `.hug` (point 6)**, `5fc9be8a`: the checker's part.
- **Point 7**: `bool?` for a `Tristate` (161) `3eb0a211`, lists beside `==` (151) `f194ce01`, functions of a service without a body (152) `2de20c4c`, names in the type of a function (156) `25c4ae9b`, a name after `case none` (153) `6da7bc2c`, components without a view (154) `415f411f`.
- **`on stop(problem)` (point 8)**, `999e593d`, in the interpreter.
- "What comes from outside" in the guide's chapter on `async`, `ea4f5ca3`.

## How it was tested

## Questions
None.

## For others
- **Limits, for the layout, the web and C.** `min_width: 50%` sets `MinWidth` to NaN and the new property `MinWidthSize` to the whole value. It counts only where the number is NaN, so a rule that sets a length replaces it. The scene doesn't look at it yet: until then such a limit does nothing. The prover takes one as any limit.
- **`self.hovered` in JavaScript and C** says that it is missing. Both can make a selector or a rule of it where it stands in a `when`; elsewhere it is a cell, `CellKind::SelfIs`.
- **`on stop` in JavaScript** says that it is missing.
- (152) made two functions of `examples/ports/uptime` wrong: they read `storage`, so the service says `needs { }` about them now. (153) made two `?.` there needless.
- `on stop` isn't `async` and doesn't run in tests.
- (153) is only for names that can't be assigned, and (154) only for components with a `mount` or a `watch`.

## To go on
Point 4, once `ScenePart` is there.
