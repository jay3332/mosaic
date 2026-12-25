# Moments of a motion, and `Motions`
Status: working
Updated: 2026-12-25 10:15 UTC
Paths: `std`, `crates/mosaic_check`, `crates/mosaic_interp`, `crates/mosaic_scene`, `crates/mosaic_rt`, `crates/mosaic_abi`, `crates/mosaic_ir`, `crates/mosaic_fuzz`, `crates/mosaic_js/runtime`, the parts of `spec`, `docs/guide` and `skills` about this

Steps 1 and 2 of [motion.md](../../design/motion.md), section 17.

## Done

Step 1 is joined. Step 2 is on `local/moments-2`.

### Step 1

- `with { clock, motion: true }`, `view.settle()`, `found.shown` and `found.drag(by:, over:)`, in the library, the checker (`test.motion`), the interpreter and the scene (`shown`, `is_moving`, `moving_views`, `next_besides_motion`).
- `found.bounds` is the box at rest, also while something moves: `Scene::at_rest` lays the window out as it is without motion, looks, and puts everything back. Only in windows with `motion: true`.
- The web does the same: the browser's animations stand still, and the clock of the test puts them to where they are by then (`hands.js`, `test.js`).
- Chapter 19 of the specification, the guide on tests and the skill.
- **Native tests, which were missing when step 1 was joined and which its report didn't say:** `shown`, `settle` and `motion: true` couldn't be translated to C at all, and `drag(over:)` with a clock that nobody had used yet failed. They come with step 2.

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

On this Mac, and with Try on Linux. The shared branch was at `c5450fdd`, and its failures are from its own run of Whole (51761119313).

| | |
| --- | --- |
| Scene, ABI, IR, runtime library (`--lib`, `core`, `layout`, `programs`), runtime in C, guide, skills, grammar and tables of the specification | all pass |
| Interpreter | all but `locale_in_views`, which fails on the shared branch too |
| Checker | `golden` and `hints_are_written_in_mosaic` fail, as on the shared branch and with the same cases. The new case for `Motions` passes |
| Web, generator | `there_and_back`, `scenarios` and `test_blocks` (`notes`, `board`) fail, all as on the shared branch |
| Web, runtime | all pass but `leak.page.js`, which passes in one run and fails in the next, on the shared branch too: 260 to 360 kB more where 225 are allowed, on a busy computer |
| Native | the same tests fail as on the shared branch, see `whole.md`. `moments` and `rest` failed there and pass now |
| Prover, editor, tools, bindings, random programs | the same tests fail as on the shared branch |
| Clippy | nothing in changed lines |

Fail only on a Mac, and have nothing to do with motion: `headers` and `zlib` of `mosaic_bind` (other headers), and `gallery_fields` of `mosaic_c`: `control+z` writes a "z" into a text field in the native program, and not in the interpreter.

Looked at in a browser: a view with `Motions(motion.settle, color: motion.quick)` has 120 ms for its color and 330 ms for its opacity and place, and an `enter` with `Motions` has an animation for each part.

Not run: `tests/fronts.rs` of the runtime library, which opens windows.

## Questions

None. The three from before are answered: small commits in the generators are fine; the numbers after `Theme`; the second layout for `bounds`.

## For others

**Changes outside of my paths:** "Give the web's tests motion, settle and shown" in `crates/mosaic_js/src` (seven lines: names of functions, and `motion` in the two lists of settings).

**Decisions where the design said nothing**, which are written into motion.md and chapter 19 now:

- `settle` fails with `test.waits` after 10s, and names what still moves. This is the code for a test that waits for something that never comes.
- Views that repeat their motion get a frame only at the end of an `advance`, not each 16ms. Where they are follows from the time alone, and a spinner would otherwise make each `advance(1h)` render 225,000 frames.
- `test.motion` is also reported for a `clock` that is given and isn't a `TestClock`. The clock may stand after the `with` of the test itself.
- `Rect` has `x` and `y`, not `left` and `top`.
- In `bounds`, conditions about widths hold as they do at the moment. To know what they are at rest would take as many layouts as there are conditions that depend on each other.

**Numbers of `PropId`:** `Loop`, `Stagger` and `SharedAt` take the three after `Theme`. `local/library-2-grid` wants the first of them for `Rows`. Whoever lands later moves up.

**The interface for C** changes: `MOS_INTERFACE` is 9 (8 on the shared branch). New: `MOS_MOTION_STEPS`, `mos_motions`, `mos_opt_motions`, `mos_set_motions` and `MOS_PROP_MOTIONS`, and `mos_transition.motion` is a `mos_opt_motions`. For tests: `mos_test_look.motion`, `mos_found_shown`, `mos_test_settle` and `mos_test_clock_made`.

**On the web**, `crates/mosaic_js/src/css/{look,motion,slot}.rs` and `runtime/src/motion.js` changed. `transition` names the properties of each part with its motion, `animation` has keyframes for each part with a motion of its own, and the runtime plays one animation for each. A program without `Motions` gets the same text as before. A computed `Motions` has a custom property for each part.

**Native programs in tests:** all threads of a process built the runtime library into one file with the number of the process, the first took it away, and the others failed with "`build.py` didn't work: No such file or directory". That is most of what `programs` of `mosaic_c` says in Whole. Each thread has its own file now (`whole/library.rs`, a commit of its own).

**A message has changed:** where `animate` gets something else, it says "a `Motions` is expected" and not "a `Motion`" (three lines in `habits.txt`, under "animations").

**How step 2 is made**, also in motion.md now:

- `length` is written in Mosaic and isn't an intrinsic. The functions that it needs give the same bits on every target, and so no generator has to know it.
- There is no conversion of its own in the IR. A `Motion` becomes `Motions(m)` as a `Color` becomes a `Border`. For `animate`, the checker takes one with the same motion for every part apart again, so a token stays a token in the styles, and what the generators write for the programs of today should stay the same.
- `motion.settle` and the other tokens of the theme stay a `Motion`.

**Small changes outside of my paths for step 2:** `crates/mosaic_c/src/views` (the setter and the macro for `Motions`, and `shown` and `motion` in tests), `crates/mosaic_js/src/css/motion.rs`, `crates/mosaic_c/runtime`, `crates/mosaic_lsp` (tokens for `animate`), `crates/mosaic_bind` and `crates/mosaic_tools` (the name), `spec/properties.py`.

**`Transition.after`** adds to the delay in step 2, where it replaces it today. No program in the repository changes: it is only used in chapter 5, in the skill and in its own comment, always as `.slide_up.after(30ms * …)`, and `.slide_up` has no delay.

## To go on

1. Steps 3a to 3e of motion.md can begin side by side: all numbers are there.
2. Compare the moments of both runtimes by itself (test 3), and random changes on the web (tests 1 and 2).
