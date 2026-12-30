# The prover: a wrong answer, slow answers, and the orders table

Status: ready
Updated: 2026-12-30 17:40 UTC
Paths: crates/mosaic_{prove,fuzz,tools,check}, std/ui, examples/apps/orders, site/shots, site/files/shots

`mosaic prove` said `refuted` for a button that fits, because its text was given by a `given`. Two pages took 14 s and 93 s to be "unknown". Both are repaired. On the way a worse mistake came up: **what was proved could be wrong with larger text**, because fonts never grew in proofs. That is repaired, too.

**What was compiled and run.** The code is that of `627a4541b`. Another machine compiled it and ran the tests of `mosaic_prove`, clippy and the check of the format: all passed. It also ran the 246 tests of `mosaic_ir`, for `9bc589587`. No Try of this branch has run. The tests of `mosaic_check` and `mosaic_fuzz` hadn't when this was written; they are to run in `local/all-next`.

| On that machine | |
| --- | --- |
| `everything_in_the_library_fits` | 75 s, and no component above 5 s |
| `examples_do_what_they_say` | 89 s. `Tally.Main` in `examples/apps/sheet`, which had taken 479 s in between, takes 0.5 s |
| Together with the examples for sound and video | 256 of 419 types answered (61.1 %), where `ANSWERED` asks for 252 |
| The 111 other tests | passed |

`RadioGroup<VelocityChange>`, `<BarPlace>`, `<ThemeChoice>` and `<BarTimes>` are proved on `main` and unknown here. `local/prove-packages` is to bring them back.

## Done

| What was wrong | How it is now |
| --- | --- |
| `given action == "Play"` was a fact about an unknown text, whose width stayed open. So the prover showed an example in which "Play" is wider than it can be | A property that a `given` fixes is that constant from the beginning, also in a part of a struct, an optional, an enum with values, a list and a `computed`. `crates/mosaic_prove/src/exec/given.rs`. Texts that the program compares itself, as in `if a == "Play" { a }`, are as wide as what they are equal to |
| Texts that a `given` fixes in other words, such as `"Hi $a" == "Hi Ada"` or `["Li"].contains(a)`: "unknown", where the constant has an answer | If the conditions prove that a text or the length of a list is a constant, the component is made again with it. |
| A search for an example went on for more than a minute after it was clear that there is no proof | It has a limit of its own, for ordinary statements in later states and for examples after a proof that is too hard. The limits of proofs are as they were |
| `mosaic prove` decided everything twice that wasn't proved | Once |
| "It takes too long to decide", without a place | It names up to two views, and what only limits are known of. For statements about states, as in `examples/apps/stack`, it names the turn and what only limits are known of there |
| Fonts had their usual size in proofs, also where a person has larger text; only single lengths such as `control.height` grew. `Box(height: font.small.line)` was "proved" to be at most 20 px high, and is 40 px at twice the size. This is in `six-together` too | They grow as in the program. Line heights, `longest_word` and icons that are as large as a line follow from the font. Letter spacing doesn't grow in programs either |
| In a `layout`, the prover forgot how high the rows of a list are, so a `RowList` in a card stayed unknown | It keeps that |
| After `for (i, x) in list.enumerated()` it no longer knew that functions in the items come from outside, so `TableLine` stayed unknown | It knows which items they are |
| It stopped after four findings without a word, and such a component counted as answered | It says "stopped after 4 findings", and the component counts as not answered |
| `card_pad` could be negative, which no card is | Its type is `CardPad`, which isn't |
| All six sizes of text in one question were too hard for some components, such as `RadioGroup<…>`: "it takes too long to decide". In others, such as `Tabs<Source>`, a case mixed what holds at one size with what holds at another | Where the answer is "unknown" for one of these reasons, each size is asked by itself, the largest first, up to the first one without an answer. Only one of them is in memory at a time, and only proofs are looked for. A component with more than 8,000 facts isn't asked again, because it takes longer to describe than to decide. An example says `system.text_scale`. Statements about states and the warning about an overflow aren't asked again. **At sizes other than the usual one, something that sticks out may therefore be reported as "unknown"** |
| `"to $name" == ""` made the prover ask itself the same without end, until the stack was full. Mine, and never on `main` | Every text begins with the empty one, and that is no longer cut off |
| A `Tooltip` with 8 lines of text at 200 % was higher than a window of 256 px | It has 7 lines at most |
| No example had a large table with fields | `examples/apps/orders`: 2000 orders, with a sum, a search, a choice of several, undo and redo. The header of the price stands above its field. It is in the tests for pages and in `site/shots/shots.json`. The site and the test of the prover find it by its folder. The README names no single example, so nothing is new there |

New for whoever works on it: `mosaic-fuzz run givens` compares a `given` with the same constant, for random values, conditions and views. `mosaic-fuzz fits <path> [name]` asks the question of `everything_in_the_library_fits` about any program, with times and reasons.

`VERSION` of the stored answers went from 2 to 4, so old ones aren't used any more. Nothing in the language changed.

## How it was tested

On this machine, which was busy, with commands built from `six-together` and from `cde7a6062`.

| | Before | After |
| --- | --- | --- |
| 57 pairs of a `given` and the same literal | 21 `refuted` and 7 unknown where the literal is proved, and 13 the same. 16 said nothing, because the program I wrote for them contradicted itself | 55 proved on both sides. `a.text(digits: 2)` is unknown on both. `a.count == 1` with `a[0] == "Ada"` is unknown and its literal proved; the commit after the build is meant to repair that |
| `run givens` | | With an earlier build, 7 of the first 238 seeds had a difference: "unknown" instead of an answer, and never a wrong answer. With `627a4541b`, none of the first 308 has |
| The page with one field | 14.5 s, unknown | 1.8 s, unknown, with four reasons |
| The dialog `Preferences` | 93.4 s, unknown | 7.3 s, unknown, with four reasons |
| The nine examples with a `spec` | | The same answers for every component |
| `examples/apps/stack` | 62.7 s, unknown | 23.6 s, unknown: still more than ten seconds |

The two times before are from a run under a profiler, so a part of the difference may be its cost. The nine examples were measured once each, while others were running.

The orders table: no problems in `check`, 6 tests, `audit` with 0 of 55 criteria failed, 21 for a person and 2 statements proved. The pictures were made with `mosaic render` in the sizes of `paint.py` and written as WebP with ImageMagick, since the painter of the site can't be built here. The steps in `shots.json` weren't run with it.

## Not confirmed

- `cargo test -p mosaic_fuzz --test givens` itself. `mosaic-fuzz run givens` asks the same, and with the build of `627a4541b` it found no difference in the seeds 0 to 307: 459 of 471 statements have an answer.
- If an example is missing now, the limits to look at are `WORK_LATER` in `states/verdict.rs` and `STEPS_TO_SEARCH` in `prove/search.rs`. Either can turn `refuted` into "unknown".
- Whether to make a component again with what was found out costs noticeable time.
- With `given forall x in list { … }`, the prover finds no example for a statement about every view that comes from the list, and says "unknown". It was so before this branch, and it is never a wrong answer.
- `Debt` and `OneMail` were refuted and are unknown now. A line of 1 px still stands above their first row; the search ends before it finds the example.

## Questions

None at the moment.

## How much of the library is answered

`RowList` isn't slow because of `only_near` or of a width without limits, as I first thought. The smallest component with the same mistake is a loop of wrapped rows inside of a `layout`; the same in a `Box` is proved at once. A `RowList` reaches out of a card with a `layout`.

With the build of `2e3ae49f7`, `RowList` counted as answered only because the prover stopped after four findings. `ANSWERED` and all limits of proofs are as they were. New exceptions in `tests/library.rs`, each with its reason: `Table`, `Switch` and `Steps`.

The library with that build, asked with `mosaic-fuzz fits`:

| | Components | Answered | Time |
| --- | --- | --- | --- |
| In a program without an `app`, where text has its usual size | 310 | 198 (63.9 %) | 99 s |
| In `examples/apps/orders`, where it has six | 317 | 193 (60.9 %) | 150 s |

This isn't the number that `ANSWERED` is about, which is taken over all examples. That one is at the top.

Decided, and to come as a branch of its own, `local/prove-packages`: a program without an `app` is proved for all six sizes of text as well, since any app can use a package or a component of the library.

## For others

- In the dark theme, a checked box in a row that is chosen has a contrast of 2.9:1 to the row, and 1.87:1 under the pointer. `mosaic render` says so; `mosaic audit` found nothing.
- Three components of the library were proved before and weren't with larger text. `Tooltip`, which `TurnButton` shows, was too high at 200 %, and has 7 lines at most now. `BadgeInRoom` was too narrow from 130 % on, and its width follows the font now. `TimeCells` is 322 px wide in 320 px at 200 %, but only when it is asked by itself: the `Popover` around it leaves it 336 px.
- **Breaking:** `card_pad` is a `CardPad?` and no longer a `px?`. `provide card_pad = 16px` stays as it is. A length that is worked out or comes from the theme goes in with `CardPad.from(space.lg)`. The message of the checker says so.
