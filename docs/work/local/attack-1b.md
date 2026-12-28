# Does everything do what the specification says? Chapters 2, 3, 5 and 6
Status: ready
Updated: 2026-12-25 13:45 UTC
Paths: `docs/work/findings/chapter-2-3*`, `docs/work/findings/chapter-5-6*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-1.md`](attack-1.md), which had chapter 4.

## Done

| | Findings | Serious | In |
| --- | --- | --- | --- |
| [Chapters 2 and 3](../findings/chapter-2-3.md), lexical structure and grammar | 62 | 15 | `mosaic_syntax` 41, `spec` and `docs` 10, `mosaic_check` 5, `editors` 5, `mosaic_ir` 1 |
| [Chapters 5 and 6](../findings/chapter-5-6.md), expressions and statements | 72 | 9 | `mosaic_check` 45, `spec` 19, `mosaic_ir` 3, `mosaic_syntax` 3, `mosaic_interp` 2 |

**What weighs most:**

| | |
| --- | --- |
| 2-3.3, 5-6.7 | `mosaic fix` changes what a right program computes: a parameter called `range`, and `case x if …` above `case none` |
| 2-3.2, 2-3.10 to 2-3.15 | Seven programs are refused that are right by the chapters, and `mosaic fix` breaks each of them: `if fn(1) {`, `let mut: int = 1`, `List<int>= [1]` in a theme |
| 2-3.4 to 2-3.9 | What is refused rightly becomes a program that is accepted and means something else: `flag ?: false && false`, `padding: 8px 16px`, `f"$x and {x}"` |
| 2-3.1 | A file that ends inside of a declaration with a letter such as `名` ends `mosaic check`. The editor server wasn't tried |
| 5-6.2 to 5-6.4 | A value is read too late, or a change is lost: `n in (… n = 5 …)..10`, and calls and assignments behind `?.` |
| 5-6.5, 5-6.6 | Two more ways to a refined type with a wrong value: a postfix `?`, and what a quantifier changes |
| 5-6.8 | `const mask: int64 = 1 << 31 \| 1` is -2147483647 |
| 5-6.9 | A program that fills the memory aborts instead of stopping |

Both files also have what looks wrong and isn't, and a list of sentences that hold, but that no test would notice if they broke.

## How it was tested

For each pair of chapters two readers who didn't know of each other, and a third one who tried to refute each finding with programs of their own. Then the program that stands with each finding ran once more with the command that GitHub built from `de9f80a0`, through `check`, `fix` and `tree`, each with a limit for its memory: they behave as described. The findings about editors and about `mosaic explain` (2-3.32, 2-3.57, 2-3.59 to 2-3.62) can't be seen in this way, and neither can 2-3.58, which needs a package. No correction was tried.

Not looked at: what the generators for JavaScript and C make of these programs, the colors in a real editor, and files near 4 GiB.

## What comes next

- The 44 findings in `mosaic_syntax` are being corrected on `local/attack-fix-syntax`, with the five of chapter 4 that are there (4.20, 4.22, 4.23, 4.85, 4.92), those in `spec`, `docs` and `editors`, and what is small in the other crates. It takes in `local/look-syntax`, because that changes the same files.
- What touches the proofs of refined types in `mosaic_check` (5-6.5, 5-6.6) goes to `local/attack-fix-proofs`.
- Chapters 7 to 20 are being read in the same way.

## Questions
None.
