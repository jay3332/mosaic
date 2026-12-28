# Does everything do what the specification says? Chapters 16 and 17
Status: ready
Updated: 2026-12-25 16:32 UTC
Paths: `docs/work/findings/chapter-16-17*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-14-15.md`](attack-14-15.md) and [`attack-18-20.md`](attack-18-20.md). With it, chapters 1 to 20 and the appendices A to E have all been read in this way.

## Done: chapter 16, specs, and chapter 17, kernels
**[`docs/work/findings/chapter-16-17.md`](../findings/chapter-16-17.md) has 67 confirmed findings, 18 of them serious. All 18 are in `mosaic_prove`, so please give the file to whoever works on the prover.** 23 are normal and 26 small. 39 are in `mosaic_prove`, 13 in `mosaic_check`, and one each in `mosaic_syntax` and `mosaic_scene`. In the other 13 the program is right, and a sentence of the specification (11) or of another document (2) isn't, or is missing.

**The prover says "proved" for something that is false when the program runs: 15 of the 18 serious ones are of this kind.** Two more never come to an end, and one is about fixes. What weighs most:

| | |
| --- | --- |
| 16-17.1, 16-17.3 | Numbers aren't those of the program. `10px <= 9.97px` and `5px < 5px` are proved, because the prover lets sizes be 1/32px off, also where no layout is involved. And sizes, times and shares count as exact, so `a + b - b == a` is proved, which is false for 0.1px and 0.2px |
| 16-17.15, 16-17.23 | Anything is proved, also `assert false`: behind a `given` that nothing can meet, and where sizes depend on each other in a circle. `check` doesn't see that circle, and the program stops with `turn.endless` |
| 16-17.10, 16-17.29 | `accessible` holds for a button that no key reaches: beside a text field in a focus group, or as the root of its component. It holds for a pale text at the root as well, and `fits` for a cut one |
| 16-17.8, 16-17.9, 16-17.11 | Things are painted elsewhere than the prover thinks: black text on a black border or shadow has enough contrast, a view that `scale` makes reach into the visible part is invisible, and a layer that `offset_x` moves out of the window is inside |
| 16-17.4, 16-17.5 | The prover takes other themes than the program: one that is only given with `theme:` is left out if there is an `app`, and a program in a terminal gets the themes and sizes of a window |
| 16-17.26, 16-17.27 | Of two modal layers none counts as the one in front, so a button that works is out of reach. A click that changes the state of a component inside is proved to change nothing |
| 16-17.20, 16-17.21 | `int.from(2.5)` isn't `none`, and `Set.from([1, 2])` isn't `Set.from([2, 1])` |
| 16-17.24, 16-17.25 | The command never ends: `while true` in a function takes all memory, and a loop without a known end in a kernel never gets an answer with `verify solver` |
| 16-17.32 | Fixes that are offered as certain: with one the program doesn't compile any more, and another one makes the assertion one about another view |
| 16-17.13, 16-17.17, 16-17.18, 16-17.28, 16-17.30 | Right programs are refuted: each component that opens a modal layer of its own fails `accessible`, a letter is broken into two lines, and examples have a state before `mount`, a focus that nobody can bring about, or a width that the `given` excludes |
| 16-17.46, 16-17.51, 16-17.62 | Outside of the prover: of nine controls that are too small only two are reported, a kernel that comes back to itself as a value stops the program, and a certain fix leaves a file that can't be read |

**What is small:** 16-17.19, 43 and 44 are about three lines, 11, 20 and 39 four, 12, 13, 31, 40 and 61 five. The 18 serious ones are about 315 lines together. These are estimates, because no correction was tried.

**What is best corrected together:**

- 16-17.1 and 30: the tolerance for assertions and for `given`s. 15 and 31 are in the same file, `prove/mod.rs`.
- 16-17.4 and 5: which themes and windows there are, in `exec/cells.rs`.
- 16-17.8 and 9: what is painted where.
- 16-17.10, 13 and 28: who can get the focus. It is one rule for `reachable_by_keyboard` and for examples.
- 16-17.18, 26, 27 and 43: states and turns.
- 16-17.20 to 22: `int.from`, sets and maps.
- 16-17.24 and 25: limits for memory and time.
- 16-17.39, 41, 42 and 44: messages with an example, in `check/words.rs`.
- 16-17.33, 34, 65 and 69: what `verify exhaustive` accepts, and how it counts.
- 16-17.46, 48, 49, 50 and 56: the warnings about controls, rings and contrast, in `mosaic_check/src/problems`.
- 16-17.2, 6, 7, 14, 16, 38, 54, 57, 66, 67 and 68: the sentences of both chapters. 19 others need a sentence as well, or have one as the other way, and the file lists them.

**The same thing is in two files:** 16-17.45 is 18-20.9, 16-17.63 is 5-6.44, and 16-17.53 is in `docs/design/additions.md`. All three are left out here, so these numbers are missing.

The file has a table of the source files where two findings or more meet. At its end are 4 points that aren't counted, and 25 tests that are missing.

## How it was tested
Two readers who didn't know of each other, and a third one who tried to refute each finding with programs of their own. That made 70 findings out of 106. After that I read each one completely, and ran its programs with the commands that GitHub built from `dd972407` and from `f71a7a58`: 234 runs of `prove`, `check`, `tree`, `test`, `try`, `run` and `fix` with each of the two, all with a limit for memory and time. All 70 behave with both as the file says. What differs is a number of kilobytes, and the number of a file in the JSON. A few programs more went to `f71a7a58` only, for what nobody had tried in 16-17.20, 21, 35, 60 and 64.

Then the programs were unpacked from `chapter-16-17-programs.txt` as its second line says, and all 141 commands of the file ran with them and `f71a7a58`. The one of 16-17.24 isn't among them, because it fills the memory: it ran by itself, and was ended at 1.2 GB after 17 seconds. A script compared what the findings quote with what came out, and I read the rest. The quotes from the chapters and the line numbers were compared with the files of `f71a7a58`.

GitHub's builds of four branches that change the same files correct none of the findings that they were tried with: `attack-7-8-fixes-3` at bcff2d7c and `attack-fix-syntax` at 626199a7 (37, 46 to 51, 55, 56, 59 to 62, 64, 65), `attack-fix-layout` at 16933773 (3, 7, 8, 9, 11, 17, 23, 28, 29, 30, 44), and `space` at be178608 (8, 10, 12, 13, 19, 36, 37, 51, 64, 65).

**Asked in another way:** no command does yet what 16-17.35 (`mosaic check --strict`) and 16-17.52 (`mosaic approve`) are about, or takes another number of steps (16-17.31). A few lines of Rust asked `mosaic_prove` itself, as it was in `6fc7bc77`.

Not tried: any correction, 16-17.58 once more on a card, a build of `local/direction`, and what the generators make of these programs.

## What comes next
- **This machine corrects the findings in `mosaic_prove` too**, on `local/attack-16-17-prove` from the newest shared branch. The 18 serious ones come first: what is proved though it is false, then what takes all memory or never ends. 16-17.23 needs `comps/rules/sizes.rs` in the checker as well.
- **Whoever works on `mosaic_prove` in the cloud: please name the files that we are to leave alone.** We saw work on fixes and on sizes there today (`f71a7a58`, `136571ba`).
- The sentences for the chapters and the design documents go to `local/attack-16-17-fixes`, with 16-17.62 in the parser, 16-17.47 in the scene, and 16-17.46, 48 to 51, 55, 56, 60, 61, 64 and 65 in the checker. 16-17.37 and 16-17.59 go with the corrections for chapters 7 and 8, which have their files.
- `local/direction` is ready and changes files of 16-17.4, 5, 9, 11, 17, 23, 24 and 29, so it is best joined first. By reading, its limit of 256 MB for the solver's table is the second half of 16-17.24.
- `local/attack-fix-layout` rewrites much of `comps/rules/sizes.rs`, where 16-17.23 begins.
- No branch on GitHub changed the files of 16-17.1, 3, 15, 18, 20 to 22, 25 to 28, 30 to 32, 34, 35, 39, 41 to 44, 46, 50, 52, 55, 56, 60 and 69 at 16:32 UTC. (One branch has no history in common with the shared branch and wasn't compared.)
- Nothing more goes onto this branch.

## Questions
1. **How exact is *proved* for sizes (16-17.1, 3, 30)?** I propose: exact for constants, for `<` and `>`, and for each `given`. 1/32px counts only for `<=`, `>=` and `==` about sizes from the layout, and the chapter says so. What code computes with sizes is rounded as in the program.
2. **Can a view behind an open modal layer be reached (16-17.13)?** I propose yes, if it can without the layer. Otherwise nothing with a dialog of its own is ever `accessible`.
3. **Does the state of the components inside belong to a state in `self.states` (16-17.27)?** I propose yes, as the chapter reads now.
4. **Do `self.texts`, `self.images` and `self.controls` include the root (16-17.29)?** I propose yes, because the smallest components are a single text or button.
5. **What does `self.children` mean in a `spec` if there is a property `children` (16-17.37)?** I propose the fact, so that it means the same in each component. The property is written `children`, without `self`.
6. **Where the prover does something sensible and the chapter promises more (16-17.2, 6, 7, 14, 16), which of them changes?** I propose the chapter. What services call isn't seen, sizes are those before they are rounded to cells, numbers have limits, what is animated counts at its end, and each `spec` block has its own `given`s.
7. **May 32 rounds and 32 conditions take up to 40,000,000 steps in place of 2,000,000 (16-17.31)?** I propose yes, because the largest one took 0.6 s.
8. **Does a component that uses `self.height` count for the widths around it, too, as if it showed nothing (16-17.23)?** I propose yes. The rule for 11.1 is about each axis by itself, and this circle goes through both.
9. **Can `_` stand after `forall` and `exists` (5-6.44)?** I propose yes, as after `for`. Then the certain fix for an unused name is right.

## For others
- Whoever writes `mosaic_c`: by reading, `k.over(…)` takes an `impl` there without asking whether it was verified (`src/code/kernel.rs:66-97`). 18-20.9 says that the generator runs only the reference, and that is so only for a call with single values.
