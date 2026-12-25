# Moments of a motion, and `Motions`
Status: ready
Updated: 2026-12-25 15:05 UTC
Paths: `std`, `crates/mosaic_check`, `crates/mosaic_interp`, `crates/mosaic_scene`, `crates/mosaic_rt`, `crates/mosaic_abi`, `crates/mosaic_ir`, `crates/mosaic_fuzz`, `crates/mosaic_js/runtime`, the parts of `spec`, `docs/guide` and `skills` about this

Steps 1 and 2 of [motion.md](../../design/motion.md), section 17.

## Done

Step 1 is joined. Step 2 is on `local/moments-2`.

### Step 1

- `with { clock, motion: true }`, `view.settle()`, `found.shown` and `found.drag(by:, over:)`, in the library, the checker (`test.motion`), the interpreter and the scene (`shown`, `is_moving`, `moving_views`, `next_besides_motion`).
- `found.bounds` is the box at rest, also while something moves: `Scene::at_rest` lays the window out as it is without motion, looks, and puts everything back. Only in windows with `motion: true`.
- The web does the same: the browser's animations stand still, and the clock of the test puts them to where they are by then (`hands.js`, `test.js`).
- Chapter 19 of the specification, the guide on tests and the skill.
- **Native tests, which were missing when step 1 was joined and which its report didn't say:** `shown`, `settle` and `motion: true` couldn't be translated to C at all, and `drag(over:)` with a clock that nobody had used yet failed. Somebody else added them to the shared branch at the same time as step 2 did here. The shared version stays, and this branch has no other.

The tests of section 16:

| | For the scene | For the web |
| --- | --- | --- |
| 1, the end is that without motion | `tests/motion/random.rs`, and now also at each step on the way, with `at_rest` | open |
| 2, nothing jumps | `nothing_jumps` in `tests/motion/moments.rs` | open |
| 3, both runtimes show the same moments | `moments.mos` for the interpreter, and as a native program compared with it | `moments.page.js`, by hand. Nothing compares it with the interpreter by itself yet |
| 7, less motion | `less_motion_leaves_only_opacities` | one case in `moments.page.js` |
| 8, rest is rest | at the end of each run of `random.rs` | one case in `moments.page.js` |

### Step 2

- `Motions` in the library, with a motion for each of `place`, `size`, `color` and `opacity`; a `Motion` becomes one by itself. `steps(8, 800ms)`, `after` for motions, `Motions` and transitions, and `length`.
- The scene moves each number with the motion of its part, also in `enter` and `exit`. The interpreter, the library for C and the web know both.
- The error `motion.part`: `Motions(background: …)`, and `Motion(…)` with parts.
- `PropId::{Loop, Stagger, SharedAt}`, `ValueKind::Loop` and `Cue`, only as numbers: no view takes them yet.
- Chapters 4 and 9 and appendix B, with the part of each property, the guide on motion and the skill.

### What is known to differ on the web

- A CSS transition that turns around half way takes only half of its time. The scene takes all of it.
- Repeating views begin at the end of their way in a test without motion, and at its start in the scene.
- `shown.rotate` comes from a matrix, so it is between -180° and 180° while an `enter` or `exit` turns a view.
- With several windows in one test, those that aren't in front are not displayed, and their transitions end.
- With several `TestClock`s, motion goes by each of them, and not only by that of the window.
- How far something is scrolled doesn't take time in a test.

## How it was tested

On this Mac, with the shared branch at `ab4539ea9` in it. "As on the shared branch" means that the same tests ran there on this Mac too: the checker at `ab4539ea9`, the web at `de9f80a08`.

| | |
| --- | --- |
| Runtime in C, runtime library (`--lib`, `core`, `layout`, `programs`), scene, ABI, interpreter | all pass |
| Native | `moments` and `rest` pass. The other programs were not run again after this merge |
| Checker | `golden` (six cases) and `certain` fail with the same text as on the shared branch. `nothing_makes_it_fail` fails only here, at round 171: it draws its programs from all cases, so new cases change what it draws. The shared checker fails at the same round when it gets these cases. The cause is the fix "call `$number` `$count`", which `golden` reports too |
| Web, generator | `shows_the_same` (`selected`, and how far `settings.mos` is scrolled) with the same text as on the shared branch. `test_blocks` fails there too; its messages were not compared |
| Web, runtime | `motion.page.js` and `moments.page.js` pass |
| Clippy, format | the format is right. Clippy complains in five places, all in files that this branch leaves as they are: `mosaic_js/src/css/setting.rs:196`, `mosaic_prove/src/states/plan.rs:175`, `mosaic_prove/tests/agree.rs:137`, `mosaic_prove/tests/layout.rs:326` and `mosaic_fuzz/src/shrink/text.rs:74` |

**Still open: the run of Try on GitHub.** The account had no requests left until 15:10 UTC, so its number isn't known here. It is the run for the newest commit of `local/moments-2` whose message ends with `[test …]`. The prover, editor, tools, bindings and random programs were compiled after the merge, but only that run tests them.

An earlier run (51792860856) had one failure of this branch, a function in `mosaic_c/src/views/nodes.rs` that wasn't formatted, which is corrected. Its other results couldn't be read. CI for the same commit (51792860789) failed in `numbers_stay`, corrected too, and in Editors, as on the shared branch.

Not run here: `tests/fronts.rs` of the runtime library, which opens windows.

Seen in a browser before this merge: a view with `Motions(motion.settle, color: motion.quick)` has 120 ms for its color and 330 ms for its opacity and place, and an `enter` with `Motions` has an animation for each part.

## Questions

None. The three from before are answered: small commits in the generators are fine; the numbers after the last property; the second layout for `bounds`.

## For others

**Changes outside of my paths:** "Give the web's tests motion, settle and shown" in `crates/mosaic_js/src` (seven lines: names of functions, and `motion` in the two lists of settings).

**Decisions where the design said nothing**, which are written into motion.md and chapter 19 now:

- `settle` fails with `test.waits` after 10s, and names what still moves. This is the code for a test that waits for something that never comes.
- Views that repeat their motion get a frame only at the end of an `advance`, not each 16ms. Where they are follows from the time alone, and a spinner would otherwise make each `advance(1h)` render 225,000 frames.
- `test.motion` is also reported for a `clock` that is given and isn't a `TestClock`. The clock may stand after the `with` of the test itself.
- `Rect` has `x` and `y`, not `left` and `top`.
- In `bounds`, conditions about widths hold as they do at the moment. To know what they are at rest would take as many layouts as there are conditions that depend on each other.

**Numbers of `PropId`:** `Loop`, `Stagger` and `SharedAt` take the three after `Mirror`, the last on the shared branch. `local/library-2-grid` adds `Rows`: whoever lands later moves up, and `numbers_stay` in `mosaic_abi` counts from the last one before.

**The interface for C** changes: `MOS_INTERFACE` is 17 (15 on the shared branch, and 16 is for `library-2-grid`). New: `MOS_MOTION_STEPS`, `mos_motions`, `mos_opt_motions`, `mos_set_motions` and `MOS_PROP_MOTIONS`, and `mos_transition.motion` is a `mos_opt_motions`.

**On the web**, `crates/mosaic_js/src/css/{look,motion,slot}.rs` and `runtime/src/motion.js` changed. `transition` names the properties of each part with its motion, `animation` has keyframes for each part with a motion of its own, and the runtime plays one animation for each. A program without `Motions` gets the same text as before. A computed `Motions` has a custom property for each part.

**A message has changed:** where `animate` gets something else, it says "a `Motions` is expected" and not "a `Motion`" (four lines in `habits.txt`), and `.spring` without its numbers says "`spring` makes a `Motions` out of what it is given, so it needs that here". The same is said now for every function of a type that stands where the type is expected.

**A name in a text** such as `"$step"` isn't corrected to a function any more, because a function that isn't called can't be shown. Without this, `steps` was proposed for the `step` of other shader languages.

**How step 2 is made**, also in motion.md now:

- `length` is written in Mosaic and isn't an intrinsic. The functions that it needs give the same bits on every target, and so no generator has to know it.
- There is no conversion of its own in the IR. A `Motion` becomes `Motions(m)` as a `Color` becomes a `Border`. For `animate`, the checker takes one with the same motion for every part apart again, so a token stays a token in the styles, and what the generators write for the programs of today should stay the same.
- `motion.settle` and the other tokens of the theme stay a `Motion`.

**Small changes outside of my paths for step 2:** `crates/mosaic_c/src/views` (the setter and the macro for `Motions`), `crates/mosaic_js/src/css/motion.rs`, `crates/mosaic_c/runtime`, `crates/mosaic_lsp` (tokens for `animate`), `crates/mosaic_bind` and `crates/mosaic_tools` (the name), `spec/properties.py`.

**`Transition.after`** adds to the delay in step 2, where it replaces it today. No program in the repository changes: it is only used in chapter 5, in the skill and in its own comment, always as `.slide_up.after(30ms * …)`, and `.slide_up` has no delay.

## To go on

1. Steps 3a to 3e of motion.md can begin side by side: all numbers are there.
2. Compare the moments of both runtimes by itself (test 3), and random changes on the web (tests 1 and 2).
