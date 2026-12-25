# Moments of a motion, and `Motions`
Status: working
Updated: 2026-12-25 05:10 UTC
Paths: `std`, `crates/mosaic_check`, `crates/mosaic_interp`, `crates/mosaic_scene`, `crates/mosaic_rt`, `crates/mosaic_abi`, `crates/mosaic_ir`, `crates/mosaic_fuzz`, `crates/mosaic_js/runtime`, the parts of `spec`, `docs/guide` and `skills` about this

Steps 1 and 2 of [motion.md](../../design/motion.md), section 17.

## Done

Step 1 is written and **not built yet**: no line of it has been compiled or run.

- `with { clock, motion: true }`, `view.settle()`, `found.shown` and `found.drag(by:, over:)`, in the library, the checker (`test.motion`), the interpreter and the scene (`shown`, `is_moving`, `moving_views`, `next_besides_motion`).
- Chapter 19 of the specification, the guide on tests and the skill.
- Tests in `crates/mosaic_interp/tests/library/moments.mos` and `crates/mosaic_check/tests/cases/tests.txt`. What the checker should say about the last one isn't written there yet.

## How it was tested

Not at all so far.

## Questions

1. `Transition.motion` becomes `Motions?`. `css/motion.rs` in `mosaic_js` would silently make `0s` of that, and the constants of `mosaic_c` have another layout then. May I make the smallest change in these two crates that keeps today's programs the same, as a commit of its own? Until there is an answer I prepare everything else and leave both alone.
2. The new numbers of `PropId` come after the last one. `Rows` of `local/library-2-grid` and the colors for each side of a border want the same place. Until there is an answer, whoever lands later moves up.

## For others

- `mosaic_js/src/code/testing.rs` has its own list of the settings after `with`. `motion` belongs there too, once the generator can render in a test.
- On the web, nothing can be tested with `motion: true` yet: the generator has no `render`, and `runtime/test.js` has neither `find` nor `drag`.

## To go on

1. Build step 1 and run its tests. Then `UPDATE=1 cargo test -p mosaic_check --test golden`, and read what it adds to `tests.txt`.
2. `bounds` should be the box at rest. It has the offsets and sizes of the moment today.
3. The tests 2, 3, 7 and 8 of section 16 for what exists. Test 1 is there for the scene, in `tests/motion/random.rs`. On the web, test 3 has to go through the page tests of the runtime and `getAnimations()`.
4. Hand step 1 in. Then step 2: `Motions`, `steps`, `length`, `after`, and all the numbers.
