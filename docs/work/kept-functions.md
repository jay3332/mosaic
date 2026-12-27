# Functions that cells keep: what is done and what is left

Two bugs with one cause: a function in a `state` that is called later wasn't followed. The first is done. The second (7-8.4 in [chapters 7 and 8](findings/chapter-7-8.md)) works, and needs the list below. The work is on the branch `claude/tender-archimedes-xxqk4s`, which starts from `main` at `58e5eddc`.

## Done

- **False proofs.** `mosaic prove` takes a function that gets into a cell for one that is given away, so nothing is proved about "never". Tests: `crates/mosaic_prove/tests/honest/kept.mos`, `states.rs`.
- **Stale text.** `crates/mosaic_ir/src/answers.rs` says which code calls functions that a cell keeps, and what those functions read. Such code depends on one more fact, `answers`. The interpreter, JavaScript (`src/code/members/kept.rs`, `askAgain` in `runtime/src/tree.js`) and native programs (`src/views/kept.rs`, `mos_answers_changed` in `runtime/src/inst.c`) tell those who follow it.
- **Tests that run in all three:** `kept.mos` and `kept_around.mos` in `crates/mosaic_interp/tests/library`.

## Left

1. **The other tests once more.** Since the last changes these have passed: clippy, all of `mosaic_ir` and `mosaic_interp`, `views` of `mosaic_js`, `programs` of `mosaic_c`. The other tests of `mosaic_js` and `mosaic_c` and all of `mosaic_prove` haven't run since. These fail on `58e5eddc` too, on the machine where this was written: `questions_about_library_functions` (`mosaic_prove`, `programs`), `states_look_as_if_written_down` (`mosaic_js`, `css`), `golden` (`mosaic_js`), `edges` and `parts` (`mosaic_js`, `looks`), `no_compiler_warns` (`mosaic_c`, `compilers`), `examples_do_what_they_say` (its limit of 20 s).
2. **The specification.** Chapter 14, "Dependencies": code that calls a function out of a cell also depends on what this function names, wherever that is: cells of other instances, also of removed ones, contexts, services, facts about the window and the theme. Views, computed values, `let`s and watches follow. An `async computed` doesn't start again because of it. Code that only hands such a function on isn't affected. Then the rule for what views give, below. Chapter 8 says "Functions are allowed." where it speaks of cells, and can refer to it.
3. **A scenario for the model** in `spec/model/scenarios`, with the program of the finding. The model in `turns.py` notes what code really reads, so it should follow already.
4. **A circle through a context.** If a kept function reads a context whose `provide` calls that same function, native programs count on longer than the interpreter (`above 10` and `above 2`). Such a program has no right answer. The same through a property gives the same in all three.
5. **Sizes.** Check that JavaScript and C of programs without such functions stay the same to the byte, and that small pages don't grow.
6. **The runtime's README** in `crates/mosaic_js/runtime`: the part `KEPT` in its list, and `answers` with `askAgain` in section 8.

## The rule for what views give

A property that is a function counts as changed whenever its code runs, because two functions are never identical. `Child(show: chosen(kept()))` gives `Child` another one whenever `kept` is asked again. So if any kept function reads `show`, the views would be updated for ever. That is why a property, a context or a name of a `for` or `match` whose values can't be compared counts for `answers` only in the first update after code of the program ran: a handler, a task, a watch. What code assigns to a `state` always counts. `is_loose` in `answers.rs` decides it for JavaScript and C, `given` in `runtime/changes.rs` for the interpreter.

One case stays stale: two such steps in one turn, each backwards in the order of the tree.
