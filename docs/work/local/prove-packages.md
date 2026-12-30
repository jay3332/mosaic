# The prover: packages at every size of text, and examples for lists

Status: working
Updated: 2026-12-30 18:45 UTC
Paths: crates/mosaic_{prove,fuzz,ir,interp}, std/ui

This goes on from [`prove-right`](prove-right.md) as of `627a4541b`, on `local/all-next`.

**What was compiled and what wasn't.** The Tool builds of `a49b81919` and `898621a82` succeeded, and the numbers below are from their commands. What came after them isn't compiled: the changes of `std/ui`, the later one of the search, and the exceptions in `tests/library.rs`. No test of this branch has run.

## Done

| What was wrong | How it is now |
| --- | --- |
| `RadioGroup<VelocityChange>`, `<BarPlace>`, `<ThemeChoice>` and `<BarTimes>` were proved on `main` and unknown in `prove-right`, and so were `RadioGroup<string>`, `MenuItem` and `FromAndTo` in builds before it | All seven are proved, in 0.8 to 2.3 s each. Where single sizes of text are asked, they have the same limits as all sizes together, and examples count, too. A component with more than 8,000 facts isn't asked again. The numbers behind that limit are in the code, at `MOST_FACTS_APART` |
| With `given forall bar in bars { … }`, a statement about every view of the list was "unknown" where it is wrong | It has an example. In the search, the first item of a list and "the item at any position" were two values, also where that position was 0, and one replaced the other in the example. This is only about examples, and no proof depends on it |
| A program without an `app` was proved for the usual size of text only, though any app can use a package or a component of the library | It is proved for all six. An app that says `text_scale = 1`, or whose targets have no sizes of text, still has one. The interpreter shows such a program in the size that the person has chosen, too |

`VERSION` of the stored answers went from 4 to 5. `mosaic-fuzz fits` with a name says how many facts a component has.

## What larger text showed in the library

| | What was wrong | Now |
| --- | --- | --- |
| `SelectionBar` | At 200 %, its cross began 1 px outside | It begins at the edge |
| `NumberField` | At 200 % in 320 px, a number with eleven characters needed 2 px more than there were | A number that long scrolls |
| `TileList` with boxes | From 150 % on, a tile could be narrower than the box in it | The least width of a tile counts the padding on both sides |
| `RatingInRow`, a test | Its text stuck out at 200 % | It may break |

At the usual size, these look as before. A `NumberField` cuts nothing off there, since no `int` is that long.

**Pictures.** I found none in the repository that shows one of these at larger text: the golden pictures of `mosaic_paint` have none of them, and the previews, the gallery and `site/shots` are made at the usual size. What can look different is what tools make on demand at larger text: `mosaic render`, `tree` and `audit` of a program with `SelectionBar`, `TileList` with boxes or `NumberField`. The preview in a window now makes the text of a component without an `app` as large as the system says, too. The tools don't make it larger twice, because they tell the program the usual size and enlarge its tokens themselves. I read this in the code and haven't seen it run.

New exceptions in `tests/library.rs`, each with its reason: `TimeCells`, `NumberedStep` and `Panel`. Each of them only sticks out by itself, and what is around it in the library leaves it more room.

## How it was tested

On this machine, which was busy, with `mosaic-fuzz fits` for a program without an `app`: 215 components of the library.

| | Usual size (`a49b81919`) | Six sizes (`898621a82`) |
| --- | --- | --- |
| Answered | 104 | 107 |
| Time of all together | 104 s | 194 s |

Of 13 small components with a condition on the items of a list and a wrong statement, 11 were unknown with `627a4541b`, and all 13 are refuted with `a49b81919`. The statements in `honest/layouts.mos` and `cases/lists.mos` have the answers that stand beside them, asked with the command.

## Not confirmed

- All tests in a Try, and everything after `898621a82`.
- `Steps` had an example in the build before `a49b81919` and has none in that one. `1ea5bffb6` is meant to bring it back.

## Questions

None at the moment.
