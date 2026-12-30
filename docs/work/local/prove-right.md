# The prover: a wrong answer, slow answers, and the orders table

Status: working
Updated: 2026-12-30 09:56 UTC
Paths: crates/mosaic_{prove,fuzz,tools}, examples/apps/orders, site/shots, site/files/shots

`mosaic prove` said `refuted` for a button that fits, because its text was given by a `given`. Two pages took 14 s and 93 s to be "unknown". Both are repaired. Why `RowList` takes too long **isn't found out yet**, see below.

**What was compiled and what wasn't.** The Tool build 52716233367 is `2640ada45`: all measurements below are with it. What changed in Rust after it (`148fb8b41`, `8f35c6b5a` and `de1cdf3dc`) is neither compiled nor run: a second Tool build and a Try of `mosaic_prove` and `mosaic_ir` are queued. No test of `mosaic_prove` or `mosaic_fuzz` has run on this branch at all.

## Done

| What was wrong | How it is now |
| --- | --- |
| `given action == "Play"` was a fact about an unknown text, whose width stayed open. So the prover showed an example in which "Play" is wider than it can be | A property that a `given` fixes is that constant from the beginning, also in a part of a struct, an optional, an enum with values, a list and a `computed`. `crates/mosaic_prove/src/exec/given.rs`. Texts that the program compares itself, as in `if a == "Play" { a }`, are as wide as what they are equal to |
| Texts that a `given` fixes in other words, such as `"Hi $a" == "Hi Ada"` or `["Li"].contains(a)`: "unknown", where the constant has an answer | If the conditions prove that a text or the length of a list is a constant, the component is made again with it. **Not compiled** |
| A search for an example went on for more than a minute after it was clear that there is no proof | It has a limit of its own, for ordinary statements in later states and for examples after a proof that is too hard. The limits of proofs are as they were |
| `mosaic prove` decided everything twice that wasn't proved | Once |
| "It takes too long to decide", without a place | It names up to two views, and what only limits are known of. For statements about states, as in `examples/apps/stack`, it names the turn and what only limits are known of there (**not compiled**) |
| No example had a large table with fields | `examples/apps/orders`: 2000 orders, with a sum, a search, a choice of several, undo and redo. The header of the price stands above its field. It is in the tests for pages and in `site/shots/shots.json`. The site and the test of the prover find it by its folder. The README names no single example, so nothing is new there |

New for whoever works on it: `mosaic-fuzz run givens` compares a `given` with the same constant, for random values, conditions and views. `mosaic-fuzz fits <path> [name]` asks the question of `everything_in_the_library_fits` about any program, with times and reasons (**not compiled**).

`VERSION` of the stored answers went from 2 to 3, so old ones aren't used any more. Nothing in the language changed.

## How it was tested

On this machine, which was busy, with the commands of `six-5` and of the build above.

| | Before | After |
| --- | --- | --- |
| 57 pairs of a `given` and the same literal | 21 `refuted` and 7 unknown where the literal is proved, and 13 the same. 16 said nothing, because the program I wrote for them contradicted itself | 55 proved on both sides. `a.text(digits: 2)` is unknown on both. `a.count == 1` with `a[0] == "Ada"` is unknown and its literal proved; the commit after the build is meant to repair that |
| `run givens`, ended after 200 s, before seed 1000 | | 7 seeds with a difference, the last one 237. All are "unknown" instead of an answer, and none is a wrong answer. They are why `148fb8b41` was written |
| The page with one field | 14.5 s, unknown | 1.8 s, unknown, with four reasons |
| The dialog `Preferences` | 93.4 s, unknown | 7.3 s, unknown, with four reasons |
| The nine examples with a `spec` | | The same answers for every component |
| `examples/apps/stack` | 62.7 s, unknown | 23.6 s, unknown: still more than ten seconds |

The two times before are from a run under a profiler, so a part of the difference may be its cost. The nine examples were measured once each, while others were running.

The orders table: no problems in `check`, 5 tests, `audit` with 0 of 55 criteria failed, 21 for a person and 2 statements proved. The pictures were made with `mosaic render` in the sizes of `paint.py` and written as WebP with ImageMagick, since the painter of the site can't be built here. The steps in `shots.json` weren't run with it.

## Not confirmed

- All tests: `cargo test -p mosaic_prove`, `cargo test -p mosaic_fuzz --test givens`. The latter wants the same answer for 48 seeds, and two of them (28 and 30) differed in the build.
- The verdicts of the library, before and after. Only the test can ask for them. If a proof is missing now, the limits to look at are `WORK_LATER` in `states/verdict.rs` and `STEPS_TO_SEARCH` in `prove/search.rs`. Neither should cost a proof, but either can cost an example, and so turn `refuted` into "unknown".
- Whether to make a component again with what was found out costs noticeable time.

## Questions

None at the moment.

## Open: `RowList`

The cause isn't known yet. `mosaic prove` can't ask the question of the library test, so there are only cut-down copies with a `spec`, in which what is passed is a box. Without the private context `only_near` they are proved in about a second, also with rows to choose. With it, a view of any width stands in the list, and they are refuted. In a card they are unknown after 6.6 s. That points to `only_near` and to the card, but it isn't the same question: the test takes for granted that what is passed fits. `mosaic-fuzz fits` will ask the right one. `ANSWERED` and all limits of proofs are as they were, and there is no new exception.

## For others

- In the dark theme, a checked box in a row that is chosen has a contrast of 2.9:1 to the row, and 1.87:1 under the pointer. `mosaic render` says so; `mosaic audit` found nothing.
