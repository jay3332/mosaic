# The second part of language-3
Status: ready
Updated: 2026-12-25 14:55 UTC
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
On top of the shared branch at `ab4539ea9` (14:01 UTC).

- **"Whole" on GitHub** at `c9ba67cc5`, compared with the shared branch's own run at `ab4539ea9`: every job but "Native", which was still running when GitHub took no more questions. Before the last merge, at `5e0ccf44f`, it failed as on the shared branch, and in two more: `self_hovered.mos`, which is left out there now because C says that it is missing, and once in a crash of GCC itself at `-Oz` (`javascript_calls_functions_of_the_program`). Two tests failed here and not there, and both are corrected since: the list of types in `mosaic_bind` lacked `Problem`, and `can_hover.mos`, which shows views, stood among the web's programs without views. I ran both here afterwards. The other 13 fail on the shared branch too: `golden` and `certain_fixes_are_what_was_meant` of the checker, `gallery::choices`, six of the prover and four of the tools. "Prover on the library and the examples" was ended by the runner after a few minutes, as on the shared branch at 13:00 UTC and on three others.
- **Cases of the checker**: in `golden`, seven cases of others differ, in six files, and none of mine.
- **Here**: `can_hover`, `arms`, `background`, `tristate` and `json` as native programs, the C runtime with everything that is installed, 90 of 90 tests of tree-sitter and 653 of 653 sources, `check_grammar.py`, the guide (81 programs), the skills (36 examples), `mosaic fmt --check` over 663 files, `cargo fmt --check`, and clippy as CI runs it, all without problems.
- **Two things that I can't explain fully.** `examples_give_their_code` and `right_examples_have_nothing_wrong` failed once here, both at `language.form`, and then passed at least four times in a row, and on GitHub. And before the last merge, `nothing_makes_it_fail` found a program for which `check` and `diagnose` differ about `language.unused`: `check` counts the texts in the library's own tests, such as `"Save"`, and `diagnose` doesn't. It draws other programs with each new case, so it is green now, but the difference is still there. It is for whoever has the languages.
- The first merge had undone three things, which the tests found: the name behind `case none` in views, the number of the interface in `mosaic_rt`, and room for `can_hover` in the tables of generated C.
- Not tried: a window on a screen, a phone, and `can_hover` in a browser (the CSS for it has tests).

## Questions
None.

## For others
- **Limits, for the layout, the web and C.** `min_width: 50%` sets `MinWidth` to NaN and the new property `MinWidthSize` to the whole value. It counts only where the number is NaN, so a rule that sets a length replaces it. The scene doesn't look at it yet: until then such a limit does nothing. The prover takes one as any limit.
- **`self.hovered` in JavaScript and C** said that it was missing when this was written. Both have it now: see [`native-states`](native-states.md). Both could still make a selector or a rule of it where it stands in a `when`; now it is a cell everywhere, `CellKind::SelfIs`.
- **`on stop` in JavaScript and C** says that it is missing.
- (152) made two functions of `examples/ports/uptime` wrong: they read `storage`, so the service says `needs {}` about them now. (153) made two `?.` there needless.
- `on stop` isn't `async` and doesn't run in tests.
- (153) is only for names that can't be assigned, and (154) only for components with a `mount` or a `watch`.

- **The runner ends "Prover on the library and the examples"** with a shutdown signal, on every branch where I looked at it since 13:00 UTC. It may need more memory than there is.

## To go on
Point 4, once `ScenePart` is there.
