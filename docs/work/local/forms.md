# Checking gesture, layout, draw and effect
Status: working
Updated: 2026-12-25 00:36 UTC
Paths: this report, and in `crates/mosaic_check` modules of their own for these four, `tests/cases`, and what follows in `std/` and `examples/`

## Done
- **Gestures**: phases with their handlers, `go` with its rules, `claim`, parameters, events and `bind`, `use` at a view with handlers and conditions, unused members, unreachable phases. They are lowered as `CompKind::Gesture`, and the validator accepts them. The code is in `src/comps/gesture.rs`, `src/body/gesture.rs` and `src/body/view/gesture.rs`.

Still open: what `arrange` and `paint` may do, `pixel` and what is behind an effect, `layout.cyclic` with views that fill a `Row`.

## How it was tested
- `mosaic_check`: 23 cases in `tests/cases/gestures.txt`, two in `tests/lowered.txt`. All tests pass except `one_file_is_like_all_files` in `tests/look.rs`, which fails on the shared branch without this change too.
- `check --std` over the examples with one of the four: `sketch`, `pomodoro`, `stack`, `syncups`, `orca` have no error. `player` has one, `Router`, and `sonner` one about themes as values; both are other tasks.
- `mosaic_interp --features check --test components`: 12 pass, `examples` fails: in `sketch.mos` the drawing listens to a pointer and can't be reached with the keyboard. This is seen only now that the gesture works.

## Questions
None.

## For others
- A gesture inside `when { … }` of a component is `template.unknown` for now; the specification says nothing about it.
