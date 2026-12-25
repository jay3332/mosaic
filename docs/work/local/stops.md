# What stops a program, explained

Status: ready
Updated: 2026-12-25 12:57 UTC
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

From 12:23 to 12:57 on a common state of the shared branch of 12:20 (`6fc7bc77e`), `hunt`, `editing`, `stops`, `messages-5` and `stacks`, on Linux with x86-64 and 4 cores, while others of these tests ran:

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_check` | All pass except seven cases of `golden`, which wait for the checker's engineer, as `whole.md` says, and `kernels, over with something else than lists`, where only the place of a fix differs by a character |
| `cargo test -p mosaic_interp --features check` | All pass, with all examples |
| `cargo test -p mosaic_tools --lib` | All pass except `an_example_is_of_the_thing_itself` |
| `cargo test -p mosaic_cli` | All pass |
| `cargo test -p mosaic_rt --features test-host` | All pass |
| `cargo clippy … --all-targets --no-deps -- -D warnings` | Nothing, for `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_play`, `mosaic_preview`, `mosaic_shell`, `mosaic_lsp` and `mosaic_cli` |

What fails there fails on the shared branch alone too, in its own `Whole` of 12:21.

## Questions

None.

## For others

- **`mosaic_js` and `mosaic_c`** have messages of their own for `turn.endless`. C has the place of the `watch` already, and JavaScript has none ("changes cause each other without an end", `runtime/src/tree.js`). I changed neither.

## To go on

Nothing is half done.
