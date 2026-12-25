# Does everything do what the specification says? Chapters 7 and 8
Status: ready
Updated: 2026-12-25 13:47 UTC
Paths: `docs/work/findings/chapter-7-8*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-1.md`](attack-1.md), which had chapter 4, and from `attack-1b.md` on `local/attack-1b`, which has chapters 2, 3, 5 and 6.

## Done: chapter 7, declarations, and chapter 8, components
**[`docs/work/findings/chapter-7-8.md`](../findings/chapter-7-8.md) has 85 confirmed findings, 17 of them serious. 52 are in `mosaic_check`, 15 of the serious ones among them, so please give the file to the engineers who work on components and services there.** 23 are mainly about sentences of the specification, 4 are in `mosaic_syntax`, 2 in `mosaic_locale`, and one each in `mosaic_interp`, `mosaic_cli`, `mosaic_ir` and `mosaic_package`.

**What weighs most:**

| | |
| --- | --- |
| 7-8.1 | The compiler dies on a right program: a function of a component that shows views and calls itself, as one does for a tree |
| 7-8.6, 7-8.8 | `mosaic fix` breaks a right program: it swaps two arguments, or removes a function that is used |
| 7-8.2, 7-8.11 | Two common programs pass `check` and don't run: a translated text whose form depends on a `float`, and the smallest app with a route |
| 7-8.4 | A function that is kept in a state, such as the filter of a list, leaves old values on the screen |
| 7-8.3, 7-8.9 | Services and views: what a function of a service gives as a `View` is shown when the service is made, or `tree` doesn't end. A service that a component makes with a call never runs its `mount` |
| 7-8.5, 7-8.16 | An implementation changes what the service itself computes, by a function with the name of one of the module, or by another default of a parameter |
| 7-8.7 | An implementation of a trait may have other `needs`: a function with the result `string` gives `void` |
| 7-8.12, 7-8.15, 7-8.17 | A name means something else than what is written: the parameter of a template for `self.name`, the mode for a constant `dark` of the module, the text inside of a switch for `disabled` |
| 7-8.13, 7-8.14 | The arguments of a service run in another order than they are written, and a state changes by itself, because a view got into it through a type parameter |
| 7-8.10 | A panic of the interpreter in one test ends `mosaic test`, and nobody learns how the others went |

**What `check` accepts and what then stops or doesn't start:** 11 findings, 7-8.2, 7-8.11, 7-8.20 to 7-8.25, 7-8.35, 7-8.36 and 7-8.49.

**What is best corrected together:**

- 7-8.5, 7-8.15, 7-8.33 and 7-8.39 are about the order in which `find` in `crates/mosaic_check/src/body/names.rs` looks for a name.
- 7-8.16, 7-8.21, 7-8.22 and 7-8.35 are about what `comps/services.rs` doesn't compare between an implementation and its service.
- 7-8.19, 7-8.20 and 7-8.23 are about which services `services/mod.rs` finds.
- 7-8.34 and 5-6.56 (chapters 5 and 6) change the same sentence, the one for `needs.missing`. 7-8.34 has a sentence for both.

The file begins with a table of the source files where three findings or more meet. At its end are 6 points that were refuted, because the program is right or because they were known, and 26 sentences that hold, but that no test would notice if they broke.

## How it was tested
Two readers who didn't know of each other, and a third one who tried to refute each finding with programs of their own. After that I read each finding completely, and ran all 343 programs of the third reader with the commands that GitHub built from `dde63942` and from `de9f80a0`: 573 runs each of `check`, `tree`, `test` and `fix`, with a limit for memory and time. One run differs, and it belongs to a point that was refuted. So all 85 findings are there in `de9f80a0`. The program of 7-8.65 needs a repository of its own and ran by itself, with the same result.

7-8.38 is left out, because it is 5-6.1 on `local/attack-1b`. The quotes from the specification and the line numbers were compared with the files of `de9f80a0`.

Not tried: any correction, and what the generators for JavaScript and C make of these programs.

## What comes next
- I have begun no correction, and know of nobody who has. The four findings in `mosaic_syntax` (7-8.32, 7-8.75, 7-8.81, 7-8.82) aren't on the list of `local/attack-fix-syntax` yet, which corrects that crate.
- Chapters 9 to 20 are being read in the same way, on branches of their own.
- Nothing more goes onto this branch.

## Questions
None.
