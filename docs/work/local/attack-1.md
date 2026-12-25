# Does everything do what the specification says? First part
Status: working
Updated: 2026-12-25 10:27 UTC
Paths: Its report, and tests; corrections only where nobody works

## Done
Chapters 2 to 6 were compared with the checker and the interpreter of the shared branch (`6cf404e4`), each part by two readers who don't know of each other: one went through it sentence by sentence, the other one tried to break it. Four of the six are done, the two for chapters 2 and 3 and for chapters 5 and 6 that go sentence by sentence still work.

**What they found so far is in [`attack-1-raw.jsonl`](attack-1-raw.jsonl), 255 findings, one in each line: the place in the specification, a program, what happens, what should happen, where in the code, and the harm.** 106 are about the checker, 78 about messages, 51 about the specification itself, 11 about the interpreter, and with 8 something stops or hangs. **Nobody has checked them yet.** Many will be the same thing found twice, and some will be wrong: a third reader tries to refute each one now, and has begun with chapter 4. After that this file goes, and what is left is here with a test.

What stands out: the checker believes facts that aren't true any more, so that a value of `int where self > 0` can be 0. Conditions that change something (`if xs.count > 0 && xs.pop() != none`), places that read what they change (`xs[xs[0]] = 1`), and the order in which operands are evaluated.

## How it was tested
Every program ran through `mosaic check` and `mosaic tree`.

## To go on
If this computer is gone: take the findings with the harm "wrong result" first, run the program with the newest `mosaic`, and look at the place in the code that is named.

## Questions
None yet.

## For others
Whoever works on `crates/mosaic_check/src/refine/` or `body/proof.rs`: look into the file above for these paths before you go on.
