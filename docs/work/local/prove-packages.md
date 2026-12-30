# The prover: packages at every size of text, and examples for lists

Status: working
Updated: 2026-12-30 23:25 UTC
Paths: crates/mosaic_{prove,fuzz,ir,interp}, std/ui

This goes on from [`prove-right`](prove-right.md) as of `627a4541b`, on `local/all-next`.

**What was compiled and what wasn't.** The Tool build of `24e505e68` succeeded: everything here, with `main` as of `0a90b3430`. Only `741b7149f`, two numbers in `NumberField`, came after it. The tests of this branch haven't run yet.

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
| `NumberField` | The least width that it asks for left out its border, so a number had 2 px too little there. At 200 %, one with eleven characters made the field wider than 320 px | The border counts, and a number that long scrolls |
| `TileList` with boxes | From 150 % on, a tile could be narrower than the box in it | The least width of a tile counts the padding on both sides |
| `RatingInRow`, a test | Its text stuck out at 200 % | It may break |

At the usual size, these look as before, except that a `NumberField` with a label goes to the next line of a `Flow` 2 px earlier. It cuts nothing off there, since no `int` is that long.

**Pictures.** I found none in the repository that shows one of these at larger text: the golden pictures of `mosaic_paint` have none of them, and the previews, the gallery and `site/shots` are made at the usual size. What can look different is what tools make on demand at larger text: `mosaic render`, `tree` and `audit` of a program with `SelectionBar`, `TileList` with boxes or `NumberField`. The preview in a window now makes the text of a component without an `app` as large as the system says, too. The tools don't make it larger twice, because they tell the program the usual size and enlarge its tokens themselves. I read this in the code and haven't seen it run.

New exceptions in `tests/library.rs`, each with its reason: `TimeCells`, `NumberedStep` and `Panel`. Each of them only sticks out by itself, and what is around it in the library leaves it more room.

## How it was tested

On this machine, which was busy, with `mosaic-fuzz fits` for a program without an `app`: 215 components of the library.

| | Usual size (`a49b81919`) | Six sizes (`898621a82`) |
| --- | --- | --- |
| Answered | 104 | 107 |
| Time of all together | 104 s | 194 s |

With the command of `24e505e68`:

- The seven of the first table are proved.
- Of 13 small components with a condition on the items of a list and a wrong statement, 11 were unknown with `627a4541b`. All 13 are refuted.
- The statements in `honest/layouts.mos` and `cases/lists.mos` have the answers that stand beside them, and so have `Watches`, `Photo` and `Asks` in `honest/all.mos`.
- `Steps`, the component for a test in `lists.mos`, had lost its example with `a49b81919`. It has it again in an app with `text_scale = 1`. Without an app it is asked at six sizes now and unknown, since that takes too long; at the usual size alone it was refuted.
- In a program without an app, `NumberField` was the only component of the library that stuck out and isn't an exception in `tests/library.rs`. `741b7149f` is for that.

The library with `17b856c1d` and `24e505e68`, one after the other on this machine, which was busy, so single times mean little:

| | `17b856c1d` | `24e505e68` |
| --- | --- | --- |
| Without an app, 211 components in both | 94 s | 201 s |
| Without an app and the generic components in 42 examples | 1285 s | 1786 s, 1.39 times as long |
| Median of these 43 | | 1.23 times as long |
| Answered in them, each component counted in each program | 541 | 577 |

Of the 501 s more, `ChipField` takes 131, `RowList` 65, `Table` 44, `TileList` 44 and `Select` 43. 36 `RadioGroup`s are answered that weren't. Without an app, three components lost something: `Steps` its example, `Minutes` its proof, which is the `NumberField` in it, and `Disclosure`, which still has its example, but now it isn't known whether there is more.

## Not confirmed

- All tests, and the time of the whole library next to `main`.
- That `NumberField` fits with `741b7149f`: I worked it out by hand, and the next Tool build shows it.

## Questions

None at the moment.
