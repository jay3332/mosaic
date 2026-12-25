# Moments of a motion, and `Motions`
Status: working
Updated: 2026-12-25 05:31 UTC
Paths: `std`, `crates/mosaic_check`, `crates/mosaic_interp`, `crates/mosaic_scene`, `crates/mosaic_rt`, `crates/mosaic_abi`, `crates/mosaic_ir`, `crates/mosaic_fuzz`, `crates/mosaic_js/runtime`, the parts of `spec`, `docs/guide` and `skills` about this

Steps 1 and 2 of [motion.md](../../design/motion.md), section 17.

## Done

Step 1 is written and **not built yet**: no line of it has been compiled or run.

- `with { clock, motion: true }`, `view.settle()`, `found.shown` and `found.drag(by:, over:)`, in the library, the checker (`test.motion`), the interpreter and the scene (`shown`, `is_moving`, `moving_views`, `next_besides_motion`).
- `found.bounds` is the box at rest, also while something moves: `Scene::at_rest` lays the window out as it is without motion, looks, and puts everything back. Only in windows with `motion: true`.
- The web does the same: the browser's animations stand still, and the clock of the test puts them to where they are by then (`hands.js`, `test.js`).
- Chapter 19 of the specification, the guide on tests and the skill.

The tests of section 16:

| | For the scene | For the web |
| --- | --- | --- |
| 1, the end is that without motion | `tests/motion/random.rs`, and now also at each step on the way, with `at_rest` | open |
| 2, nothing jumps | `nothing_jumps` in `tests/motion/moments.rs` | open |
| 3, both runtimes show the same moments | `moments.mos` for the interpreter | `moments.page.js`, by hand. Nothing compares the two by itself yet |
| 7, less motion | `less_motion_leaves_only_opacities` | one case in `moments.page.js` |
| 8, rest is rest | at the end of each run of `random.rs` | one case in `moments.page.js` |

Step 2 is written as far as it goes without a compiler. It is in commits that aren't pushed before step 1 is `ready`, and **not built either**:

- `Motions` in the library, with a motion for each of `place`, `size`, `color` and `opacity`; a `Motion` becomes one by itself. `steps(8, 800ms)`, `after` for motions, `Motions` and transitions, and `length`.
- The scene moves each number with the motion of its part, also in `enter` and `exit`. The interpreter and the library for C know both.
- The error `motion.part`: `Motions(background: …)`, and `Motion(…)` with parts.
- `PropId::{Loop, Stagger, SharedAt}`, `ValueKind::Loop` and `Cue`, only as numbers: no view takes them yet.
- Chapters 4 and 9 and appendix B, with the part of each property, the guide on motion and the skill.

### What is known to differ on the web

- A CSS transition that turns around half way takes only half of its time. The scene takes all of it.
- Repeating views begin at the end of their way in a test without motion, and at its start in the scene.
- `shown.rotate` comes from a matrix, so it is between -180° and 180° while an `enter` or `exit` turns a view.
- With several windows in one test, those that aren't in front are not displayed, and their transitions end.
- The parts of `Motions` don't move by themselves on the web: the whole view has the motion for `all`, or else the first one that is given. So it never becomes 0s, but the color of `Motions(motion.settle, color: motion.quick)` takes as long as the rest, and with `Motions(color: motion.quick)` the size moves too. See *For others*.
- With several `TestClock`s, motion goes by each of them, and not only by that of the window.
- How far something is scrolled doesn't take time in a test.

## How it was tested

Not at all so far.

## Questions

None. The three from before are answered: small commits in the generators are fine; the numbers after `Theme`; the second layout for `bounds`.

## For others

**Changes outside of my paths:** "Give the web's tests motion, settle and shown" in `crates/mosaic_js/src` (seven lines: names of functions, and `motion` in the two lists of settings).

**Where this is not what motion.md says**, for whoever decides about it:

- `settle` fails with `test.waits` after 10s, and names what still moves. Section 11 doesn't say what happens; this is the code for a test that waits for something that never comes.
- Views that repeat their motion get a frame only at the end of an `advance`, not each 16ms. Where they are follows from the time alone, and a spinner would otherwise make each `advance(1h)` render 225,000 frames.
- `test.motion` is also reported for a `clock` that is given and isn't a `TestClock`. The clock may stand after the `with` of the test itself.
- `Rect` has `x` and `y`, not `left` and `top`, so the example in section 11 needs `shown.box.x`.
- In `bounds`, conditions about widths hold as they do at the moment. To know what they are at rest would take as many layouts as there are conditions that depend on each other.

**Numbers of `PropId`:** `Loop`, `Stagger` and `SharedAt` take the three after `Theme`. `local/library-2-grid` wants the first of them for `Rows`. Whoever lands later moves up.

**What `Motions` still need on the web**, in `crates/mosaic_js/src/css`: `look.rs` writes `transition` with the names of the properties that change, so a constant `Motions` can write each name with the motion of `PropId::part`. `Motion::new` in `css/motion.rs` and `oneMotion` in `runtime/src/motion.js` are the two places that choose one for all. `el._motion`, which moves places and `shared`, then has to be that of `place`, and `playNow` needs one animation for each part of a transition.

**The interface for C** changes, so `MOS_INTERFACE` is 6 here. `local/core-2` has 6 too, and `local/pictures` 7: whoever lands later takes the next one. New: `MOS_MOTION_STEPS`, `mos_motions`, `mos_set_motions` and `MOS_PROP_MOTIONS`, and `mos_transition.motion` is a `mos_opt_motions`.

**Probably wrong on the shared branch**, found by reading and not tried: the generator for C writes a `Transition` whose `motion` is a value and a `bool` after it, but `mos_transition` had only the value and wanted `MOS_NO_CASE` for `none`. So all that comes after `motion` stood 8 bytes further than the library looks, and a transition without a motion was `.instant` and not that of the theme. With the new header both are the same. A test that compares the size of the two would have found it.

**Where step 2 is not what motion.md says:**

- `length` is written in Mosaic and isn't an intrinsic. The functions that it needs give the same bits on every target, and so no generator has to know it.
- There is no conversion of its own in the IR. A `Motion` becomes `Motions(m)` as a `Color` becomes a `Border`. For `animate`, the checker takes one with the same motion for every part apart again, so a token stays a token in the styles, and what the generators write for the programs of today should stay the same.
- `motion.settle` and the other tokens of the theme stay a `Motion`.

**Small changes outside of my paths for step 2:** `crates/mosaic_c/src/views` (the setter and the macro for `Motions`), `crates/mosaic_js/src/css/motion.rs`, `crates/mosaic_c/runtime`, `crates/mosaic_lsp` (tokens for `animate`), `crates/mosaic_bind` and `crates/mosaic_tools` (the name), `spec/properties.py`.

**`Transition.after`** adds to the delay in step 2, where it replaces it today. No program in the repository changes: it is only used in chapter 5, in the skill and in its own comment, always as `.slide_up.after(30ms * …)`, and `.slide_up` has no delay.

## To go on

1. Build step 1 and run its tests. Then `UPDATE=1 cargo test -p mosaic_check --test golden`, and read what it adds to `tests.txt`. The runtime's own tests: `crates/mosaic_js/runtime/tests/run.mjs moments`.
2. Hand step 1 in, from the last commit that is pushed. Step 2 comes after it on this branch and isn't pushed.
3. Build step 2 and run its tests. New ones: `tests/motion/parts.rs` in the scene, the end of `moments.mos`, `motion.page.js`, `tests/layout.rs` in `mosaic_rt`. No case for `motion.part` is in `crates/mosaic_check/tests/cases` yet. Run `spec/diagnostics.py` and `spec/properties.py` again after a merge.
4. A test that `sizeof` a generated `Transition` is that of `mos_transition`.
