# The prover: packages at every size of text, and examples for lists

Status: waiting for 0.2.0
Updated: 2026-12-31 01:44 UTC
Paths: crates/mosaic_{prove,fuzz,ir,interp}, std/ui

This goes on from [`prove-right`](prove-right.md) as of `627a4541b`, on `local/all-next`.

**What was compiled and what wasn't.** The Tool build of `24442550f` succeeded, which is everything here but the report. On `741b7149f`, `mosaic_ir` (247), `mosaic_fuzz` (74) and 104 tests of `mosaic_prove` have passed on another machine, `library`, `programs` and `agree` among them. Eight tests of `mosaic_prove` and a picture of `mosaic_interp` failed, see below. No test has run since they were repaired.

**In 0.1.0** are only the repairs of `SelectionBar`, `NumberField` and `TileList` with tests of their own, on `local/repairs-1`, and a sentence in chapter 15 of the guide: a package without an `app` is only proved for the usual size of text. That sentence has to go when this branch comes in.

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

At the usual size, these look as before, except that a `NumberField` with a label goes to the next line of a `Flow` 2 px earlier. It cuts nothing off there, since no `int` is that long.

**Pictures.** I found none in the repository that shows one of these at larger text: the golden pictures of `mosaic_paint` have none of them, and the previews, the gallery and `site/shots` are made at the usual size. What can look different is what tools make on demand at larger text: `mosaic render`, `tree` and `audit` of a program with `SelectionBar`, `TileList` with boxes or `NumberField`. The preview in a window now makes the text of a component without an `app` as large as the system says, too. The tools don't make it larger twice, because they tell the program the usual size and enlarge its tokens themselves. I read this in the code and haven't seen it run.

New exceptions in `tests/library.rs`, each with its reason: `TimeCells`, `NumberedStep` and `Panel` only stick out by themselves, and what is around them in the library leaves them more room. `RatingInRow` is a test, whose text has no room at 200 % in 320 px.

## What the tests found

| Test | Why it failed | Now |
| --- | --- | --- |
| `background.rs` | A real loss: with six sizes of text the solver reads several times as many facts for each step, and the search for the way to a state ended before it was there. The same happened in an app that follows the size of text | Where no way was found, the usual size is asked alone. Only an example counts from there, never a proof. It isn't done for `fits`, which nobody wrote. With the command, all statements of `background.mos` have their answers again, in 10 s where it was 5 |
| `direction.rs` | The test left out a component that no app uses | It keeps what is exported |
| `languages.rs`, five tests | At 200 % the texts stick out in every language | The programs have an app with `text_scale = 1`, since they are about languages |
| `spec.rs`, `InviteRow` | It is 76 px high at the usual size, and higher with larger text | The test says both, and the example in the specification says which size it means |
| `messages.rs`, `overflow` | Other words, since larger text counts there too | Open: the new words have to be read first |
| `mosaic_interp`, `RatingInRow` at 390 px | It may break since `2d9c6a027`, and did so at the usual size too | It is as it was before |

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
- In a program without an app, `NumberField` was the only component of the library that stuck out and isn't an exception in `tests/library.rs`. With `741b7149f` it is proved, and so is `Minutes`.

The library with `17b856c1d` and `24e505e68`, one after the other on this machine, which was busy, so single times mean little:

| | `17b856c1d` | `24e505e68` |
| --- | --- | --- |
| Without an app, 211 components in both | 94 s | 201 s |
| Without an app and the generic components in 42 examples | 1285 s | 1786 s, 1.39 times as long |
| Median of these 43 | | 1.23 times as long |
| Answered in them, each component counted in each program | 541 | 577 |

Of the 501 s more, `ChipField` takes 131, `RowList` 65, `Table` 44, `TileList` 44 and `Select` 43. 36 `RadioGroup`s are answered that weren't. Without an app, three components lost something: `Steps` its example, `Minutes` its proof, which is the `NumberField` in it, and `Disclosure`, which still has its example, but now it isn't known whether there is more.

## What is left

- All of `mosaic_prove`, and `library` of `mosaic_interp`, on the tip.
- `messages.rs`, `overflow`: it still fails. When it does, it prints the new words. Read them, and write them into `tests/messages/overflow.txt` if they are right (`MOSAIC_PROVE_WRITE=1`).
- The time of `--test library` next to `main`, one after the other on the same machine, twice each. The limit is 1.5 times `main`. If it is more, `ChipField` and `Table` come first: they took 175 of the 501 s more, and are unknown before and after.
- With `batch-2`, `Places` and `ManyPlaces` are exceptions there already.

## Questions

None at the moment.
