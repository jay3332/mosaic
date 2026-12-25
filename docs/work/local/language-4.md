# The second part of language-3
Status: ready
Updated: 2026-12-25 14:20 UTC
Paths: this report, and those of [`language-3`](language-3.md). Also `mosaic_abi`, `mosaic_scene` and `mosaic_prove` for `self.hovered` and the limits, `mosaic_c` and `mosaic_rt` for `can_hover`, `docs/guide/11-async.md`, and `examples/ports/uptime`

`can_hover` and points 3 and 5 to 8 of [`language-3`](../board.md#language-3), on top of the first part. Point 4 waits for `ScenePart`.

## Done
Each with its rule, chapter and cases:

- **`can_hover` (point 2)**, `807da050`. True in tests, tools and windows with a mouse; false in terminals, on phones, and with `--touch`. `MOS_INTERFACE` is 16, in `mosaic.h` and in `mosaic_rt/src/abi.rs`: the shared branch has 15.
- **`self.hovered`, `self.pressed`, `self.focused` (point 3)**, `066c3615`. In the interpreter. They are ordinary `bool`s of the component, so they also stand in `if`, `computed`, `theme:` and `watch`, and not only in a `when`.
- **Groups of tokens belong to packages (point 5)**. The names did already. The rule is in `language.md` now, with a test. That two packages can both have a `color.toast` is step 6 of [`themes.md`](../../design/themes.md#16-in-which-order), after `stacks`.
- **Limits can be `50%` or `.hug` (point 6)**, `5fc9be8a`: the checker's part.
- **Point 7**: `bool?` for a `Tristate` (161) `3eb0a211`, lists beside `==` (151) `f194ce01`, functions of a service without a body (152) `2de20c4c`, names in the type of a function (156) `25c4ae9b`, a name after `case none` (153) `6da7bc2c`, components without a view (154) `415f411f`.
- **`on stop(problem)` (point 8)**, `999e593d`, in the interpreter.
- **`self.width` and `self.height` in a `draw`, a `layout` or a `gesture`** are the error `layout.no_component`, from the board's row of 13:12. In `paint` and `pixel` it offers the parameter with the size, whatever that is called; in `arrange` it names the limits, and in a gesture `p.view_size`. Chapter 11 and `language.md` say so, and completion no longer offers them there.
- "What comes from outside" in the guide's chapter on `async`, `ea4f5ca3`.

## How it was tested
After taking in the shared branch of 13:27 UTC (`de9f80a08`).

- **"Whole" on GitHub** at `5e0ccf44f`, compared with the shared branch's own run at `de9f80a08`: @@NATIVE@@ Every other test that fails there fails on the shared branch too, 15 in all: `golden` of the checker (ten cases of others), `json`, `list` of the web, six of the prover, `types_of_the_library`, two of the tools, and `programs_do_what_is_known_about_them`. "Prover on the library and the examples" was ended by the runner after a few minutes. That happens on the shared branch and on three others too, so it says nothing about my changes.
- **`nothing_makes_it_fail` fails here and not there**, in one of 600 random programs. `check` counts the texts in the library's own tests (`"Save"`) as texts of the program, and `diagnose` doesn't, so they differ about `language.unused`. My cases only change which programs are drawn; nothing of mine is in `src/language` but one line for `on stop`. I left it to whoever has the languages.
- Here: `mosaic_check` but for those two, `library` of the interpreter 40 of 41 (`json`), the C runtime with everything that is installed, `check_grammar.py` without problems, tree-sitter 90 of 90. @@CLIPPY@@
- The merge had undone three things, which the tests found: the name behind `case none` in views, the number of the interface in `mosaic_rt`, and room for `can_hover` in the tables of generated C.
- Six blocks of `docs/design/typing.md` don't parse with tree-sitter. They show syntax that is only proposed.
- Not tried: a window on a screen, and a phone.

## Questions
None.

## For others
- **Limits, for the layout, the web and C.** `min_width: 50%` sets `MinWidth` to NaN and the new property `MinWidthSize` to the whole value. It counts only where the number is NaN, so a rule that sets a length replaces it. The scene doesn't look at it yet: until then such a limit does nothing. The prover takes one as any limit.
- **`self.hovered` in JavaScript and C** says that it is missing. Both can make a selector or a rule of it where it stands in a `when`; elsewhere it is a cell, `CellKind::SelfIs`.
- **`on stop` in JavaScript and C** says that it is missing.
- (152) made two functions of `examples/ports/uptime` wrong: they read `storage`, so the service says `needs { }` about them now. (153) made two `?.` there needless.
- `on stop` isn't `async` and doesn't run in tests.
- (153) is only for names that can't be assigned, and (154) only for components with a `mount` or a `watch`.

- **The runner ends "Prover on the library and the examples"** with a shutdown signal, on every branch that I looked at since 13:00 UTC. It may need more memory than there is.

## To go on
Point 4, once `ScenePart` is there.
