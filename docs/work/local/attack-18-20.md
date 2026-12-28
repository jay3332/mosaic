# Does everything do what the specification says? Chapters 18 to 20, chapter 1 and the appendices
Status: ready
Updated: 2026-12-25 15:20 UTC
Paths: `docs/work/findings/chapter-18-20*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-12-13.md`](attack-12-13.md). Chapters 14 to 17 aren't in it; they come by themselves.

## Done: interop, tests, apps, chapter 1 and the appendices A to E
**[`docs/work/findings/chapter-18-20.md`](../findings/chapter-18-20.md) has 66 confirmed findings, 2 of them serious, both in `mosaic_interp`. Please give the file to those who work on these crates.** 21 are normal and 43 small. In 23 of all the program is right, and a sentence of the specification (21) or of another document (2) isn't, or is missing.

**What weighs most:**

| | |
| --- | --- |
| 18-20.1 | Routes lose parts of a place: `/open/https://example.com/a` opens `https:/example.com/a`, and `/notes//17` and `/notes/%FF` open a note though they shouldn't match. The router of the web does it right, so one link shows two different things |
| 18-20.2 | A text with 32,768 values in it passes `check`, and then `tree` ends with "mosaic itself is broken" |
| 18-20.3, 18-20.4, 18-20.14 | Right tests fail. One that uses `router` or `toasts` by itself stops with "the checker has reported this as wrong", and nothing was reported. With `render … with { dark: true }` the view has another instance of a service than the test. And a service that a test has just called is read before its `watch` has run |
| 18-20.13 | Two tests that use one name for their pictures pass or fail by which of them is faster |
| 18-20.15 to 18-20.18 | What tests do isn't what they say: `type` adds to the old text where the program uses Ctrl+A, `focus` and `type` do nothing in a view with `inert`, a drag of 300ms ends at 299.99999999999994 ms, and a `theme` beside `dark: true` shows its light form |
| 18-20.6, 18-20.7, 18-20.9, 18-20.10 | `check` says "no problems", and the program has an empty place, stops at a click, breaks its own `assert`, or never ends |
| 18-20.12, 18-20.21 to 18-20.23 | Wrong advice: to remove the component that the program shows, and three certain fixes that lead into the next error |
| 18-20.5, 18-20.20 | 503 computed values that need each other are too many, and chapter 6 promises 1000 calls. The time of `check` grows with the square of the number of names in a function: 0.46 s for 2000, 1.6 s for 4000 |

**What is small:** 18-20.12 and 18-20.16 are three lines, 18-20.17 four, 18-20.11 and 18-20.15 about five, 18-20.18 about six. These are estimates, because no correction was tried.

**What is best corrected together:**

- 18-20.4, 14, 28, 50 and 57, in `runtime/tests.rs` of the interpreter, with 9-10.25.
- 18-20.15, 16, 17 and 52: what a test does with a view and reads from it, in `testing/hands.rs` and `testing/tree.rs`, with 9-10.22, 11.53 and 12-13.58.
- 18-20.7, 19 and 44: which code is left out for a target. `apps/reach.rs` in the checker and `mono/target.rs` in `mosaic_ir` have to keep the same rule. 18-20.49 is the sentence for it.
- 18-20.13 and 45: the files with the pictures of tests.
- 18-20.6, 12 and 36: which component a program without an `app` shows, and what is wrong with it.
- 18-20.39 to 43: which types can cross to another language. 18-20.26 and 27 are the messages when such a function is missing in a test.
- 18-20.21 to 23 and 64 to 68: messages and fixes of the parser.
- The 21 for the specification, by whoever has chapters 18 to 20. Nearly each one has its new sentence. 18 others need a sentence as well, and the file lists them.

**The same thing is in two files:** 18-20.29 is 9-10.33, and 18-20.63 is 9-10.74. Both are left out here, so these two numbers are missing. 18-20.11 is what the end of [`attack-12-13.md`](attack-12-13.md) says. 18-20.5 was found for chapter 14 too, so it may come once more with that chapter.

The file has a table of the source files where two findings or more meet. At its end are 16 points that were refuted, most of them because they are known, and 23 tests that are missing.

## How it was tested
Two readers who didn't know of each other, and a third one who tried to refute each finding with programs of their own. After that I read each finding completely, and ran its programs with the commands that GitHub built from `ab4539ea` and from `dd972407`: about 210 runs of `check`, `test`, `tree`, `build`, `fix`, `prove`, `render` and `run` with each of the two, all with a limit for memory and time. All findings are the same with both. What differs is times, which pictures 18-20.13 keeps, and one more word in a note.

Then the programs were unpacked from `chapter-18-20-programs.txt` as its second line says, and all 103 commands of the file ran with them. A script compared what the findings quote with what came out, and I read the rest. The 85 quotes from the chapters and the line numbers were compared with the files of `dd972407`.

**By reading only:** what the page of 18-20.7 does at a click, and what the generators for JavaScript and C make of a kernel (18-20.9). Of the web's router (18-20.1), only the function `route` ran, by itself in Node.

Not tried: any correction, programs that are built for `linux` or another system, because the library for them wasn't there, a page in a browser, and a call of a real function in another language.

## What comes next
- I have begun no correction. What follows about other branches is their state at 15:20 UTC.
- **No branch on GitHub changes the files of 18-20.1, 6, 11, 22, 26, 27, 32 and 47**, so these can begin at once. (One branch has no history in common with the shared branch and wasn't compared.)
- `local/attack-fix-syntax` changes the files of 18-20.21, 23 and 64 to 68. With its command from `825f8df0`, all of them and 18-20.22 still happen, and by reading nothing newer there corrects them.
- Nobody changes `refine/facts.rs` and `refine/look.rs` in the checker, where most of the correction of 18-20.20 belongs. With the command of `local/attack-fix` from `955a7225` its times are the same.
- `local/library-2-core` and the branches that go on from it change how a test renders, in `runtime/tests.rs`. 18-20.4, 14, 28, 50 and 57 are best corrected after it is joined.
- `local/foreign` changes `externs/block.rs` and the rule of 18-20.40, so 18-20.39 to 43 are best done after it.
- Nothing more goes onto this branch.

## Questions
1. **Which services does a view get if its `render` has a `with` (18-20.4)?** I propose those of the test, and a new one only where a service uses something that this `with` gives, directly or through others.
2. **Does `mosaic build` prove, and fail if something isn't proved (18-20.9)?** I propose yes, unless it is `--develop`, because `docs/design/language.md` says so. And each command that leaves the proofs out says it in one line.
3. **What does another language get for a handle in `wasm` (18-20.39), and for a function value that is `async` (18-20.43)?** I propose `extern.type` for both until a generator can do it.
4. **Does time count for how long a test may take (18-20.51)?** I propose no: only the steps, which are the same on every machine.
5. **What does `expanded: .mixed` mean (18-20.59)?** I propose an error, because a view is either open or closed.
6. **What does `router.push("?sort=date")` do (18-20.60)?** I propose what a browser does: it is relative to the current place.
7. **What do people see of a platform view where it has no implementation (18-20.61)?** I propose a thin line around it and its label, in tools and in terminals, as the guide promises.
