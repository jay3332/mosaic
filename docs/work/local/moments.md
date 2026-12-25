# Moments of a motion, and `Motions`
Status: ready
Updated: 2026-12-25 06:58 UTC
Paths: `std`, `crates/mosaic_check`, `crates/mosaic_interp`, `crates/mosaic_scene`, `crates/mosaic_rt`, `crates/mosaic_abi`, `crates/mosaic_ir`, `crates/mosaic_fuzz`, `crates/mosaic_js/runtime`, the parts of `spec`, `docs/guide` and `skills` about this

Steps 1 and 2 of [motion.md](../../design/motion.md), section 17.

## Done

Step 1, built and tested together with the shared branch. Step 2 is on `local/moments-2`, written and not built.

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

**The shared branch was taken in once more at the end, at `21dc7d1e`, without a conflict.** With that, only this was done: `cargo check --tests` on `mosaic_scene`, `mosaic_check` and `mosaic_interp`, and `moments.page.js` (8 of 8, both forms). The tests in Rust didn't run again. Before joining: `cargo test -p mosaic_scene -p mosaic_check -p mosaic_interp --features mosaic_interp/check`.

Everything below was run with the shared branch at `abdc710d`, on a Mac:

- `mosaic_scene` (499 of 500), `mosaic_check`, `mosaic_interp`, `mosaic_abi`, `mosaic_ir`, `mosaic_js`, `mosaic_fuzz`, and `mosaic_rt --features test-host` without `tests/fronts.rs`.
- The runtime for the web in a headless browser: `moments.page.js` 8 of 8, readable and small, and all others.
- Clippy on `mosaic_scene`, `mosaic_check` and `mosaic_interp`: nothing in the scene. It stops at two lines that aren't from here (`runtime/services.rs:115`, `body/view/app.rs:226`), so the tests of these two crates weren't looked at.
- **Not run:** `mosaic_lsp`, `mosaic_tools`, and clippy on `mosaic_js`. `mosaic_c` was only tested on `local/transition-layout`.

What fails there and not because of this work:

| | Failing | Compared with the shared branch |
| --- | --- | --- |
| `mosaic_check` | `every_name_is_there_once`, `certain`, `examples`, `golden` (none of the cases is from here), `lowered`, `a_list_of_all_tokens` | the same tests; the last five with the same output, line by line |
| `mosaic_interp` | `a_root_that_is_replaced`, `a_range_can_have_ends_of_every_integer_type`, `each_service_ends_in_a_turn_of_its_own` | the same tests |
| `mosaic_fuzz` | `codes` (`gpu.unsupported`), `corpus`, three of `parts`, one of `programs` | the same tests |
| `mosaic_js` | `services` in `tests.rs` | the same output |
| `mosaic_js` | what needs `layout.css`, `parts_are_those_of_the_runtime` (`moment`), `a_library`, `library` (`zone_offset` in a time zone that isn't UTC), `survives_reading_and_writing` (a file of `mosaic_abi` that isn't there) | not run there; none is about something changed here |
| `mosaic_ir` | `deep_json` | not run there; nothing in `mosaic_ir` is changed here |
| `mosaic_scene` | `keys_without_a_focus` | not run there; already in the report of `local/background` |
| Web runtime | `examples` 2 of 4, `platform` 29 of 30, `leak` 9 of 10 | the same, but `leak` failed there only in its small form. It measures memory, and the computer was busy |

Two of the random tests needed a rule, and the scene none: a view that goes on from a leaving one doesn't repeat its `enter`, so its place at rest can't be compared with a scene without motion; and `nothing_jumps` no longer removes a view in the same turn in which it put something into it, because a leaving view then makes room for that at once. A program doesn't do that.

## Questions

None. The three from before are answered: small commits in the generators are fine; the numbers after `Theme`; the second layout for `bounds`.

## For others

**To join at once: `local/transition-layout`**, one commit on the shared branch. `Transition.motion` is a `Motion?`, which generated C has as `{value, has}`, 8 bytes more than the bare `mos_motion` in `mosaic.h`. So the scene read `delay`, `repeats` and `with_parent` of each transition from the wrong place, and a transition without a motion was instant and didn't have that of the theme. The header now has `mos_opt_motion`, and the C of each program compares the size of every style type with that of the library: with the old header, a program with `enter: .fade` no longer compiles. `MOS_INTERFACE` is 8 there, because the shared branch has 7 by now; step 2 takes 9.

It was tested before the last merge with all of `mosaic_rt` but `tests/fronts.rs`, and with `mosaic_c`; after it with `layout` and `programs` of `mosaic_rt`. In `mosaic_c`, three tests failed and weren't compared with the shared branch: `no_compiler_warns` ("`layer.at` needs a component" in `glass`), `small_programs` (`List_Point_2` instead of `List_Point` in `lines.c`) and `functions_of_the_library` (names that the checker doesn't find). None of these messages is about a layout.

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

1. Join `local/transition-layout` and `local/moments`.
2. On `local/moments-2`: merge both, set `MOS_INTERFACE` and `INTERFACE` to 9 (`mos_opt_motions` replaces the `mos_opt_motion` of a transition), compile, and fill in the messages of the case "a motion for each part" in `cases/style.txt`.
3. Compare the moments of both runtimes by itself (test 3), and random changes on the web (tests 1 and 2).
