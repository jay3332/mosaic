# What stops a program, explained

Status: working
Updated: 2026-12-25 12:20 UTC
Paths: this report, `crates/mosaic_check/src/codes` (the new `stops.rs`), `crates/mosaic_tools/src/explain.rs`, and what `turn.endless` says in `mosaic_interp` and `mosaic_rt`

The task is my own: the board had no other that nobody has begun, and L 43 of the list of findings asks for it.

## Done

- **`mosaic explain` knows the 23 codes with which a running program stops**, such as `list.index`, `turn.endless` and `test.waits`. Until now it said that there is no such code, though the program had just shown it. Each has a text that says why it stops and what to do, and a wrong and a right example like the codes of the checker.
- The entries are in `codes/stops.rs`, and `codes::stops()` gives them. They aren't part of `codes::all()`, because the checker gives none of them.

- **`turn.endless` shows where it is.** A failed test named only its own first line, and "what the program does in this turn leads to more of the same". Now it shows the line with the `watch`, the handler or the `async computed` that begins again and again, and says why: "this `watch` starts again and again, because what it changes leads back to what it watches". That is the last thing that the program began by itself before the limit. Where nothing like that is known, such as for a program that asks for one operation after the other, the message is the old one. In `mosaic_interp` (`runtime/turns.rs`: `Begun`).

## How it was tested

- A test in `mosaic_check` reads all `#stop-rule`s of the specification: each has exactly one entry.
- A test in `mosaic_tools` runs the examples as `mosaic test` does. The wrong one of 16 codes stops with exactly this code, and the right one passes. For the other seven, which need a library, a graphics card or all memory, both are only checked.
- A test in `mosaic_tools` has two `watch`es that change each other, a view that grows with each `resize`, and a `watch` on an `async computed` that changes what this uses. Each is shown in its line.

From 11:28 to 12:22 on a common state of the shared branch of 11:25 (`6cefacd06`), `hunt`, `editing`, `stops`, `messages-5` and `stacks`, on Linux with x86-64 and 4 cores, while others of these tests ran:

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_check` | All pass except `every_name_is_there_once`, `certain_fixes_are_what_was_meant` and seven cases of `golden` |
| `cargo test -p mosaic_interp --features check` | All pass, with all examples |
| `cargo test -p mosaic_tools --lib` | All pass except `an_example_is_of_the_thing_itself`, `one_check_is_enough_for_many` and `what_nobody_gives_is_made_up` |
| `cargo test -p mosaic_cli` | All pass except `the_table_is_complete`, `thousands_of_fixes`, `commands_that_are_not_there_say_what_is` and `gallery::choices`. `every_example_runs` passes |
| `cargo test -p mosaic_rt --features test-host` | All pass |
| `cargo clippy … --all-targets --no-deps -- -D warnings` | For `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_play`, `mosaic_shell`, `mosaic_lsp` and `mosaic_cli`: only the closure in `mosaic_tools/src/bind.rs:121`, which another branch has corrected |

The same tests fail on the shared branch alone, in its own `Whole` of 11:25. `local/join` has corrected the first two of `mosaic_check` and `gallery::choices`.

## Questions

None.

## For others

- **`mosaic_js` and `mosaic_c`** have messages of their own for `turn.endless`. C has the place of the `watch` already, and JavaScript has none ("changes cause each other without an end", `runtime/src/tree.js`). I changed neither.

## To go on

Nothing is half done.
