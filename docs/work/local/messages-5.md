# Messages: what the board answered to `messages-4`
Status: working
Updated: 2026-12-25 12:20 UTC
Paths: this report; in `crates/mosaic_check`: `src/problems`, `src/body/meant.rs`, `src/codes/components.rs` and `tests/cases/apps.txt`; the rows about controls in chapter 16 and `docs/design/proving.md`

It is built on [`hunt`](hunt.md) and holds all of it, so please take in `hunt` first. On [the third machine](machine-3.md). It has the two answers to [`messages-4`](messages-4.md), and its proposal about the table in `proving.md`.

## Done

- **A control of 16px is high enough only where `terminal` is the only target.** Beside other targets it gets a warning, `access.line_height`. It names the other targets and proposes `height: control.target`, which the library already has: 16px in a terminal, 24px elsewhere. What is lower than 16px, or too narrow, is `access.small_target` or `access.small_view`, as before. An `app` with a `terminal_theme` and without `targets` counts as one for all of them.
- **`examples/ports/jless`** had such a button, "F1 for help", and has both sizes now. Its last line is as high with a message as with the button, so nothing above it moves.
- **`better.rs` and `meant.rs` are one file**, `body/meant.rs`. Nothing in the functions has changed.
- **`docs/design/proving.md`** says which of the sizes the checker looks at. Chapter 16 has a rule for the new code, `mosaic explain access.line_height` an example, and `skills/mosaic/references/targets.md` a sentence.

## How it was tested

From 11:28 to 12:22 on a common state of the shared branch of 11:25 (`6cefacd06`), `hunt`, `editing`, `stops`, `messages-5` and `stacks`, on Linux with x86-64 and 4 cores, while others of these tests ran:

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_check` | All pass except `every_name_is_there_once`, `certain_fixes_are_what_was_meant` and seven cases of `golden` |
| `cargo test -p mosaic_fuzz` | All pass |
| `cargo test -p mosaic_interp --features check` | All pass, with all examples |
| `cargo test -p mosaic_cli` | All pass except `the_table_is_complete`, `thousands_of_fixes`, `commands_that_are_not_there_say_what_is` and `gallery::choices`. `every_example_runs` passes |
| `cargo test -p mosaic_tools --lib` | All pass except `an_example_is_of_the_thing_itself`, `one_check_is_enough_for_many` and `what_nobody_gives_is_made_up` |
| `cargo clippy … --all-targets --no-deps -- -D warnings` | For `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_play`, `mosaic_shell`, `mosaic_lsp` and `mosaic_cli`: only the closure in `mosaic_tools/src/bind.rs:121`, which another branch has corrected |

The same tests fail on the shared branch alone, in its own `Whole` of 11:25. `local/join` has corrected the first two of `mosaic_check` and `gallery::choices`.

## Questions

None.

## For others

- `crates/mosaic_fuzz/src/mistake/rules_whole.txt` has a rule for the new code, because each code needs one there.
- `examples/ports/jless/src/view.mos` and `skills/mosaic/references/targets.md`: one place in each, as above.

## To go on

Nothing is half done.
