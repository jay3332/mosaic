# Moments of a motion, and `Motions`
Status: working
Updated: 2026-12-25 05:12 UTC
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

1. The generators have landed in the shared branch. Are `crates/mosaic_js/src` and `crates/mosaic_c/src` free now for small commits? What I need there is under *For others*. Until there is an answer I leave both alone.
2. `Rows` of `local/library-2-grid` wants the next number of `PropId`, as `Loop`, `Stagger` and `SharedAt` do. I take the ones after `Theme`, and whoever lands later moves up.
3. `bounds` as the box at rest needs a second layout with all sizes at their end when a size is on its way. I would do that, only for windows with `motion: true`. The other way is to say that `bounds` has the sizes of the moment.

## For others

What `mosaic_js/src` needs for step 1:

- `in_test` in `code/view/values.rs`: `testview.settle` and `found.shown`, with the names of functions that I add to `runtime/src/hands.js`.
- `motion` in the two lists of settings, in `code/testing.rs` and `code/view/values.rs`.

What both generators need for step 2: `Transition.motion` becomes `Motions?`. `Motion::new` in `mosaic_js/src/css/motion.rs` would silently make `0s` of a `Motions`, and constants of `Transition` have another layout in C. Both should read `all` of it until they know the parts.

## To go on

1. Build step 1 and run its tests. Then `UPDATE=1 cargo test -p mosaic_check --test golden`, and read what it adds to `tests.txt`.
2. `bounds` should be the box at rest. It has the offsets and sizes of the moment today.
3. The tests 2, 3, 7 and 8 of section 16 for what exists. Test 1 is there for the scene, in `tests/motion/random.rs`. For test 3, `prepareTest` in `hands.js` turns all movement off; with `motion: true` it has to pause the animations and set their `currentTime` instead.
4. Hand step 1 in. Then step 2: `Motions`, `steps`, `length`, `after`, and all the numbers.
