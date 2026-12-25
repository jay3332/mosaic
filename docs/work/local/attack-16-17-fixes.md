# `attack-16-17-fixes`: what is proved and isn't true

Status: ready
Updated: 2026-12-25 19:18 UTC
Paths: `crates/mosaic_prove` without `src/{states,fix}`, `crates/mosaic_solver/src/near.rs`, `crates/mosaic_fuzz/{src,tests}/facts*`, `crates/mosaic_interp/src/proofs.rs`, chapter 16, `proving.md`

Taken over by the Mac on 25 December. It goes on where `attack-fix-proofs` ended, with the serious findings of [chapters 16 and 17](../findings/chapter-16-17.md).

## Done
**Of the findings about proofs that aren't true, none in `exec`, `spec` and `kernel` is proved any more.** The answer in brackets is that of today.

| Finding | What holds now |
| --- | --- |
| 1 | `<`, `>` and `!=` have no tolerance, and neither has what no size of the layout takes part in. A statement and its opposite are never both proved |
| 3 | A size that the program has rounded may be on either side of one that differs by less than 2⁻²⁴. Rounding once keeps the order, and powers of two and sizes of windows aren't rounded, and a size from the layout may be 1/64 px off, so `part / total <= 1.0` stays proved |
| 4, 5 | Themes that `theme:` names count, and those of a terminal if it is among the targets. Messages no longer say "`theme Dark` is false" |
| 8, 9 | Borders, shadows and texts that are moved out count for the contrast, and `scale` for `visible` (*unknown* where it isn't certain what is behind) |
| 10 | In a focus group only the item that Tab goes to is surely reachable (*unknown* for the others) |
| 11 | `offset_x` and `offset_y` move a layer |
| 15 | A `given` that nothing can meet is a contradiction, also with products |
| 20 | `int.from` and `int64.from` give `none` for numbers that aren't whole |
| 21 | Sets are the same in any order. For maps and for sets in other values: *unknown* |
| 23 | A size that depends on itself proves nothing, unless it also holds with any size there. The checker's part goes with the other circles, in `attack-fix-layout` |
| 24, 25 | A loop without an end is given up, and kernels with such loops after 4 s instead of never |
| 29 | `texts`, `images` and `controls` have the view itself, too, if it is one. Three components of the library cut their only text without a sign, which `--strict` can say now: `Link`, `Heading`, `CodeText` |
| 30 | A `given` holds exactly, for `mosaic prove` and for examples |

Chapter 16 has two paragraphs for it, *Sizes* and *Themes*, and `proving.md` says the same.

**The generator of `attack-fix-proofs`** is in: `mosaic-fuzz facts` makes programs with refinement types and runs each condition that the checker has proved. `tests/facts/open.txt` lists what is still wrong, by finding. Tests run with `checks_proofs`; finished programs have nothing of it.

## How it was tested
- `mosaic_prove/tests/honest.rs` is new: 30 statements from the findings with the real library, each with its answer. Most of them were proved before.
- **What everybody loses is little**: of 1,064 components of the library and the examples, six have another answer. Three are the texts above that are cut, one is a better example. One of `Slider` is unknown instead of refuted, and `LanePane` of `piano_roll` has lost a warning about an `axis_width` of 321px, because the search gives up earlier. Asked strictly, it was unknown before, too.
- The statements that the prover proves hold in random runs (`agree`), and random functions give the same.
- All tests of `mosaic_prove` with `--features check`, `mosaic_solver`, `mosaic_fuzz`, `mosaic_tools` and `mosaic_lsp`, and clippy. **Four tests fail, and fail in the same way on the shared branch**: `everything_in_the_library_fits` and `examples_do_what_they_say` (twenty components of the library, and limits of time on this loaded Mac), and `problems_are_told_in_these_words` and `what_is_offered_helps`, whose `specs.mos` uses `IconButton`, which the small library of these tests doesn't have. That came with `8e14e55be`.
- Not tested: whether kernels with inputs that take long are now *unknown* where they were proved by trying. All tests of kernels pass.

## Questions
None.

## To go on
For whoever has `mosaic_prove` now. 26, 27 and 32 are in `states` and `fix`, and serious. The others of chapters 16 and 17 aren't: 17 and 18 refute what is right, 13 makes every component with a modal layer fail `accessible`, 31 needs more steps than are allowed, and 46 to 52 are about warnings.

## For others
- **`cargo test -p mosaic_prove` leaves out nine files of tests**, those with the real library and with kernels. They need `--features check`.
- `tests/messages` changed with `Button`, not with this branch: a text that is too long is shown where it is written, with a fix.
