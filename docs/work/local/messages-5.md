# Messages: what the board answered to `messages-4`
Status: working
Updated: 2026-12-25 09:50 UTC
Paths: this report; in `crates/mosaic_check`: `src/problems`, `src/body/meant.rs`, `src/codes/components.rs` and `tests/cases/apps.txt`; the rows about controls in chapter 16 and `docs/design/proving.md`

On [the third machine](machine-3.md). It has the two answers to [`messages-4`](messages-4.md), and its proposal about the table in `proving.md`.

## Done

- **A control of 16px is high enough only where `terminal` is the only target.** Beside other targets it gets a warning, `access.line_height`. It names the other targets and proposes `height: control.target`, which the library already has: 16px in a terminal, 24px elsewhere. What is lower than 16px, or too narrow, is `access.small_target` or `access.small_view`, as before. An `app` with a `terminal_theme` and without `targets` counts as one for all of them.
- **`examples/ports/jless`** had such a button, "F1 for help", and has both sizes now. Its last line is as high with a message as with the button, so nothing above it moves.
- **`better.rs` and `meant.rs` are one file**, `body/meant.rs`. Nothing in the functions has changed.
- **`docs/design/proving.md`** says which of the sizes the checker looks at. Chapter 16 has a rule for the new code, `mosaic explain access.line_height` an example, and `skills/mosaic/references/targets.md` a sentence.

## How it was tested

It runs now, and what it says follows here.

## Questions

None.

## For others

- `crates/mosaic_interp/tests/library/seams.mos` had buttons of 20px, which `messages-4` refuses since 09:21. So `--test library` was red on the shared branch. They have 28px now: with less, their words make them higher than the test counts on.
- `examples/ports/jless/src/view.mos` and `skills/mosaic/references/targets.md`: one place in each, as above.

## To go on

Nothing is half done. The tests of `mosaic_check` have to pass, then those that go through all examples (`mosaic_interp --features check --test blocks`, `mosaic_cli --test everything`).
