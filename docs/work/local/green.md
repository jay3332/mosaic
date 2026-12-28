# The tests of `Whole` that fail
Status: ready
Updated: 2026-12-28 08:41 UTC
Paths: the tests under *Tests that fail* in `docs/work/next.md`, and what they show to be wrong

The eighth machine is back, with less of it than before (6 threads, a fifth of the card). It begins with the list in `next.md`: first the tests that fail, then the repairs. Repair 4 stays with `claude/tender-archimedes-xxqk4s`.

**Who has what**, as `red.md` of the ninth machine proposes it: it has repair 1 and everything that waits to be joined. I have the prover (`local/green-prover`), the web, `edges_do_the_same`, `features_appear_often`, and the repairs 2, 3, 5 and 6. `local/red` is in here. Where both had corrected the same thing, its version stays.

## Done

| Test | What it was |
| --- | --- |
| `what_nobody_uses_may_be_impossible` | After the correction of `red` one half was still wrong: `check` accepted a function that a refined type can't have (finding 4.9), and only `build` and `test` refused it, without a place. The constant with `sorted` in the test had hidden that. `check` tries such programs with all types put in now, if a trait of the program has a mutating function |
| `parts` | When a change turned back halfway, the browser took less time for the way back, by the rule of CSS, and the scene all of it. **A decision:** chapter 9 has the rule of CSS now, for curves. It looks as expected, and pages need no script for it. Springs keep their speed as before |
| `edges` | Chrome paints the two colors of a corner one after the other, each with half of the pixel, so a quarter of what is behind is seen. That is up to 64 of 255 before rounding, and the test allowed 48 |
| `features_appear_often` | `rows: [` was in 2 of 400 programs. A grid has it in 80 of 100 now, not in 40 |
| `states_look_as_if_written_down` | The page of the test left out that its texts have letters. So a rule for empty texts put an invisible sign in front of each, and that takes a line of its own where not one letter fits. Programs say it, so only the test was wrong |
| Memory of the tests of random programs | One random program joins a text with itself until it has 3.6 GB. The interpreter counted the letters of a text after it was made. Now `join` and `replace` pay first, and the program ends as others do that take too long |
| `library` and `tests` of `mosaic_js` | New with the test that `red` brought for repair 1. Pages had the same mistake as native programs: in `one.note(() => "${one.names.count}")` the lambda saw what `note` had already changed. It has the values from before now, as long as the call changes them in place |
| `questions_about_library_functions`, `examples_do_what_they_say` | See [`green-prover.md`](green-prover.md), which is in here. The second takes 77 s |
| `everything_in_the_library_fits` | **Still fails, but only at its last line.** It found real mistakes in the library, which are corrected. `Tabs`, `PhotoViewer` and `Walk` stick out on purpose: they are in a list in the test, each with its reason, and one that no longer sticks out fails the test. What is left: 162 of 282 components are known, 57 %, and the test asks for 85. That needs a better model of the lines of a text and of views that are passed, not a correction |

## To do

`edges_do_the_same` is on `local/cards`, which is ready.

## How it was tested

On Linux: the 79 tests of motion in `mosaic_scene`, `css` (26) and `looks` (5) of `mosaic_js` with Chrome, `library` (7) of `mosaic_check`, and `facts`, `parts` and `programs` of `mosaic_fuzz`. All pass, with clippy. `golden`, `library`, `random` and `tests` of `mosaic_js` too (34 tests). `Whole` ran on ab7ef4de4 (run 52254590603): eleven of its fourteen jobs pass. The other three:

- *Prover on the library and the examples*: the 85 %, see above.
- *Vulkan*: only `edges_do_the_same`, which `local/cards` cures.
- *Programs, guide and skills*: one line of `std/ui/markdown_look.mos` wasn't formatted. That is corrected in the commit after it, and `mosaic fmt --check` is quiet here.

## Questions

None.

## For others

- `local/repairs` and `local/layout` are built on this branch, so this one goes first. `local/red` is in here.
