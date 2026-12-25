# Does everything do what the specification says? Chapters 14 and 15
Status: ready
Updated: 2026-12-25 15:18 UTC
Paths: `docs/work/findings/chapter-14-15*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-12-13.md`](attack-12-13.md).

## Done: chapter 14, execution, and chapter 15, async
**[`docs/work/findings/chapter-14-15.md`](../findings/chapter-14-15.md) has 36 confirmed findings, 7 of them serious: 3 in `mosaic_check`, 2 in `mosaic_interp` and 2 in `mosaic_ir`. Please give the file to those who work on these crates.** 10 are normal and 19 small. In 9 of them the program is right and a sentence of the specification or of `language.md` isn't, or is missing.

**What weighs most:**

| | |
| --- | --- |
| 14-15.1, 14-15.8, 14-15.11 | A right program stops because of a value that nobody needs any more: `let person = people[i]` in a list that gets shorter, an average behind `if !marks.is_empty`, a computed value that an `async computed` names and doesn't read, the `watch` of an item that goes away |
| 14-15.2 | Old data stays on the screen without a message: `async computed mail = load_mail()` doesn't load again when somebody signs in, if `load_mail` is a function of the module and reads `session.name` |
| 14-15.3 | An `async computed` starts again and again if its call writes a state and reads a computed value that is made from it. A list that is loaded page by page loads all of its pages at once |
| 14-15.4 | A button "Close" in the second window closes the first one, and with it the whole program |
| 14-15.6 | `while true { n += 1; clock.sleep(1s) }`, where `await` is missing, fills the memory, and `check` says nothing |
| 14-15.7 | The certain fix for `store.n` inside of the service `store` makes a program that never starts |
| 14-15.5 | The code of a service that leaves a function to its implementations isn't checked by itself: programs pass and stop at the start, `"text" + missing` passes, and a right one is refused |

**What is small:** 14-15.10 is one line, 14-15.1 two or three in the interpreter, 14-15.14 four, 14-15.16, 14-15.29 and 14-15.36 about five, 14-15.34 six, 14-15.4 about ten. These are estimates, because no correction was tried.

**What is best corrected together:**

- 14-15.1, 14-15.8 and 14-15.11: to ask whether a value has changed must not stop the program. It is one rule for view code, for inputs and for `watch`, in the interpreter and in both models.
- 14-15.2, 14-15.3, 14-15.9 and 14-15.10: which names in a text count, all in `crates/mosaic_ir/src/text.rs`. 14-15.3 and 14-15.9 are one change: a computed value is an input itself.
- 14-15.5, 14-15.15 and 14-15.20: implementations of services, in `crates/mosaic_check/src/comps/services.rs`, with 7-8.16, 7-8.21, 7-8.22 and 7-8.35.
- 14-15.30 to 14-15.34: messages for tasks, `Load` and `Result`.
- The 9 for the texts, by whoever has chapters 14 and 15. Each one has its new sentence. 11 others need a sentence as well, and the file lists them.

The file begins with a table of the source files that three findings or more want to change. At its end are 2 points that were refuted, 11 that were known already, and 23 kinds of tests that are missing, with 42 programs.

## How it was tested
Two readers, and a third one who tried to refute each finding with programs of their own. After that I read each finding completely, and ran the programs with the commands that GitHub built from `ab4539ea` and from `dd972407`: 268 runs with each of the two, 155 of them `check` and the others `try`, `tree`, `test`, `fix`, `run` and the model in `spec/model`, all with a limit for memory and time. Only two things changed between them: c/s13a.mos is refused now, for another reason than the finding, so 14-15.20 has a new program (c/s13b.mos), and the message in 14-15.26 stands one line further down.

Then the programs were unpacked from `chapter-14-15-programs.txt` as its second line says, and all 88 commands of the file ran with them and `dd972407`. What the findings quote was compared with what came out by reading. The programs for the missing tests were compared with the log at their end by a script, and the 9 that have none by reading. The quotes from the chapters and the line numbers were compared with the files of `dd972407`.

The same 268 runs with GitHub's builds of four branches that correct other chapters (`attack-7-8-fixes` at b27571cd, `attack-fix` at b13d7261, `attack-fix-syntax` at 825f8df0, `attack-9-10-fixes` at d99a6b00) gave the same as `ab4539ea`, but for a number of bytes in the message of 14-15.6. So these builds correct none of the 36.

Not tried: any correction in the compiler, a real window with 14-15.4 (`mosaic try` says which window closes), a browser, and what the generators for JavaScript and C make of these programs.

## What comes next
- I have begun no correction. What follows compares the files that other branches change, at 15:17 UTC.
- `local/background-2` is ready and adds 84 lines to `text.rs` and 78 to `runtime/tasks.rs`. By reading, it doesn't correct what stands here. 14-15.1 to 14-15.3 and 14-15.8 to 14-15.11 are best begun when it is joined.
- `local/attack-7-8-fixes-3` changes `comps/services.rs` by about 250 lines, and `local/attack-7-8-fixes-4` has the sentences for it. By reading, they correct 14-15.20 and 14-15.28, and 14-15.5 stays. **Their new sentence “The other two can become any kind of value” allows the program of 14-15.15**, so an `async computed` has to be left out there. They also change files of 14-15.7, 12, 16, 17, 30 and 34.
- `local/library-4` has another line for `random.int`. By reading, large ranges work with it (the first half of 14-15.14), and numbers for `high` less than `low` stay wrong.
- `local/live-2` rewrites the files of 14-15.29. It and `local/seeing-2` change those of 14-15.13.
- The sentences for chapters 14 and 15 and the model in `spec/model/turns.py` can begin at once: no other branch changes `turns.py`. In chapters 14 and 15 the other branches change other places, but for 15:340 and 15:352, which `local/attack-7-8-fixes-4` changes.
- Nothing more goes onto this branch.

## Questions
1. **Does the program stop if somebody only asks whether a value has changed (14-15.1, 14-15.8, 14-15.11)?** The chapters don't say it. I propose no: code whose value can't be worked out is out of date, and the program stops only where it is read again.
2. **Is a computed value an input itself (14-15.3, 14-15.9)?** Chapter 15 counts what it is made from. I propose yes, compared by its value, but for what the call can write.
3. **Which window do `window.close()` and `window.set_title()` mean (14-15.4)?** I propose the one in which the instance is that calls, as for `window.width`, and the first one if a service calls them by itself.
4. **Do `.value` and `.reload()` of an `async computed` of a service work from outside (14-15.12)?** I propose yes. Otherwise each service with data has to write both by hand.
5. **What does view code depend on (14-15.18): what it has read, or what its text names?** The interpreter does the second, and I propose that chapter 14 says so.
6. **What does `random.int(5, 1)` give (14-15.14)?** I propose `low`, as `random.int(0, -1)` does today.

## For others
None.
