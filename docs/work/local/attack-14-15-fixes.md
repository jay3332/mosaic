# Corrections for chapters 14 and 15, execution and async
Status: working
Updated: 2026-12-25 19:15 UTC
Paths: `spec/src/chapters/14-execution.typ`, `spec/src/chapters/15-async.typ`, `spec/model`, `docs/design/choices.md`, `crates/mosaic_interp/src/runtime`, `crates/mosaic_ir/src/text.rs`, `crates/mosaic_fuzz/src/machine`, `crates/mosaic_check/src/body/async_.rs`, `std/core/services.mos`

**Taken over by the seventh machine at 18:20 UTC**, and joined into `local/join`. It has both parts of the ninth machine, `attack-14-15-fixes` and `attack-14-15-fixes-2`. The findings are those of [`chapter-14-15.md`](../findings/chapter-14-15.md).

## Done

| Findings | What is right now |
| --- | --- |
| 1, 11 | **A value that can't be worked out doesn't stop a program while something only asks whether it has changed.** It is out of date then, and the program stops where the value is read. So `let person = people[i]` in a list that gets shorter works, and so does the `watch` of an item that goes away |
| 2, 3, 8, 9 | **The inputs of an `async computed`** are what its text names, also in the functions of its own that it calls. A computed value is an input itself and is compared by its value. What the call can write is none |
| 4 | `window.close()` closes the window of the instance that calls, and the first one if a service calls by itself |
| 6 | A pause that nothing waits for and a loop that starts tasks without an end get a warning |
| 14 | `random.int` gives numbers for every range, and `low` if the range is empty |
| 18, 19, 21 to 25, 28 | What the chapters say about view code, cancelled tasks, calls without `await`, the end of a program, contexts of a removed instance, and the causes of a turn |
| 13, 26 | Work in pieces goes on while somebody uses the program, and tests and tools have the stack for a thousand values that need each other |
| 35 | Proposals after `watch {`, `onMount {` and `emit done()` |

[`choices.md`](../../design/choices.md) says what this implementation chose where the specification leaves a choice.
