# Does everything do what the specification says? First part
Status: ready
Updated: 2026-12-25 11:00 UTC
Paths: `docs/work/findings/chapter-*.md`, its report, and tests; corrections only where nobody works

## Done: chapter 4, types
**[`docs/work/findings/chapter-4.md`](../findings/chapter-4.md) has 94 confirmed findings, 18 of them serious. 16 of those are in the type checker, so please give the file to the two engineers who work on it.** This hand-in has only documents, no code.

What weighs most: a value of a refined type can have a wrong value, although `mosaic check` says that there is no problem. These ten lead there, and each takes 5 to 40 lines by estimate:

| | |
| --- | --- |
| 4.1, 4.2 | A condition that changes something: `if t.left < 10 && t.refill() { return t.left }` |
| 4.3 | Loops and `defer` don't see what a lambda or a called member changes |
| 4.4, 4.5 | Two calls count as the same value although a state has changed, or although they are different functions with one name |
| 4.6 | `for i in 1..n { … n = 0 }` takes the `n` of each round for the bound |
| 4.7 | `t[t[0]] = 1` |
| 4.8 | Arguments that the checker looks at later than the program evaluates them |
| 4.9, 4.11 | `sum`, `Slider` and other functions of traits give a `Percent` of 130. `clamp` gives NaN |

Then there are a stack overflow of the compiler (4.14), a fix that breaks a right program (4.19), keys that get lost in JSON (4.24), `chunked(0)` that never ends (4.17), `2 / 3` that is 0 as a `float` without a word (4.26), and a file that nobody imports and that changes what a call means (4.16).

The file also has 9 things that look wrong and aren't, and a list of sentences that hold, but that no test would notice if they broke.

## How it was tested
Two readers who didn't know of each other wrote several hundred programs. A third one ran each finding again and tried to refute it. Then all 95 programs ran with `dcc1c2a2` too: 91 behave as before, one is corrected, and three have another message or line number. No correction was tried.

## What comes next
- Chapters 2, 3, 5 and 6: read by four, and the third reader is about to begin. 108 findings that nobody has checked yet are in `docs/work/local/attack-1-raw.jsonl` on the branch `local/attack-raw`, which nobody has to join.
- The five findings in `mosaic_syntax` (4.20, 4.22, 4.23, 4.85, 4.92) will be corrected on the branch for the next chapters, because nobody works there. The sentences for the specification too, unless somebody says that the cloud does it.
- After that chapters 7 to 20 in the same way.

## Questions
None.
