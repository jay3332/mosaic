# No code of the program while views are updated

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `spec/src/chapters/{08,14,15}-*.typ`, `spec/model/turns.py`, `docs/design/runtime.md`, `crates/mosaic_interp/src/runtime`, `crates/mosaic_c` (`inst.c`, `views`), `crates/mosaic_js` (`tree.js`, `watch.js`), `crates/mosaic_fuzz/src/machine`, `crates/mosaic_prove/src/states/due.rs`

By the ninth machine. `if left < 10 { Text("open", on disappear => left = 100); Few(left: left) }` gave `Few` a 100, though its property is an `int where self < 10`: the handler ran between two views of the same block. It was the last known hole of refinement types besides `view_names`.

## Done

- **What is removed is gone at once, and ends later.** Cancelling its tasks, `on disappear` and the `defer`s of its `mount`s run at the start of the next round of the turn, in the order in which things were removed.
- **An `async computed` of a new instance starts with the other loads of the turn**, and not while its views are made.
- So nothing changes a cell while views are updated. What an `if` or a `for` says holds for all that is in it.
- It is the same in the specification, its model, the interpreter, C, pages, the reference machine of random programs, and in what the prover follows.
- Programs that print in these places see another order: new items are made before the old ones say goodbye, and all components are made before the first of them loads. Five of 43 scenarios of the model have another log. A `watch` hears of an event that a child sends when it begins to load. Before, it remembered its value after that.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- The command of Tool 52347386915: all library programs and all 28 packages of `examples` and `site` pass.
- Random programs with it: facts 9370–9489 (`during_updates` was there three times before, and is gone), ui 6000–6079, changed 1100–1149, mistakes 5300–5419, pure 700–739, nested 100–129: nothing new.
- The model: 43 scenarios and 60 random programs.
- All tests of the C runtime with GCC, checked.

## Questions

None.

## For others

- In C, a remove function calls `mos_ending(f, call)` and never the handler itself. In `tree.js`, `gone` is for the program, and `undo` for what the runtime takes back at once.
