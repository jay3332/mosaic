# Corrections for chapters 9 and 10, second part
Status: handed over
Updated: 2026-12-25 21:40 UTC
Paths: `crates/mosaic_check/src/comps/rules/{keys,walk,lazy}.rs`, `body/{proof,view/style}.rs`, `refine/facts.rs`, `codes/components.rs`, `crates/mosaic_ir/src/{guards,mono,style}.rs`, `crates/mosaic_interp/src/runtime/remove.rs`, `crates/mosaic_layout/src/{style,child}.rs`, `crates/mosaic_scene/src/{lazy,restyle}.rs`, `edit/field.rs`, `crates/mosaic_tools/src/{test,stage}`, `crates/mosaic_interp/src/{platform,tools}`, `spec/src/chapters/09-views.typ`, `14-execution.typ`, `19-tests.typ`, two lines of `docs/design/language.md`, their tests, and this report

It goes on from [`attack-9-10-fixes.md`](attack-9-10-fixes.md): the serious findings of [`chapter-9-10.md`](../findings/chapter-9-10.md) that nobody had begun.

## Done

| Finding | What changed |
| --- | --- |
| 9-10.2 | If the code of `exit` stops when it runs once more, the program goes on, and the view leaves with the value from before. Not yet on pages and in C, see below. Conditions around the view prove nothing in this code, so `part(count)` is `refine.unproved` there, with a note that says why and to ask in the code itself. Names that a `for`, `if let` or `match` binds keep what is known about them |
| 9-10.3 | The value of a `set` is worked out only while its condition holds. `mono` writes the condition into the value (`mosaic_ir/src/guards.rs`), so all backends have it. Only values that can stop the program or do something get this, and also a condition behind another one, as in `when a { when b { … } }` |
| 9-10.10 | Views that are arguments count for `view.key`: a view, a list of them, and a function that gives one |
| 9-10.11 | So does a gesture with a `state`, at a view and at a call |
| 9-10.12 | So does a `provide` of a service that has a state |
| 9-10.13 | An `enter` needs no key only if it repeats `.forever` in every branch |
| 9-10.14 | A lazy column holds an item in its place whose height is known. One that was on the screen comes first. If none can be seen, the same part of the item at the top stays above |
| 9-10.15 | Not corrected, but said: the warning `view.lazy` at `lazy: true` when an item isn't exactly one view, with the reason and what helps |
| 9-10.16 | A lazy column with a height of its own has that height. The room for items that aren't there no longer counts for how low it can be |
| 9-10.24 | Bringing the caret into sight takes a view with `sticky` where it is shown |
| 9-10.26 | Tests have the pictures that the package names with `asset`, also in `matches_picture`. Those from addresses still aren't there |
| 9-10.31 | Answers that were found while components contained each other aren't kept |
| 9-10.32 | A loop in a file of the library isn't asked for a key because of what a theme of the program adds |
| 9-10.66 | A `let` is followed to its value |

The first nine commits were pushed together. The golden cases of the warning `view.lazy` are in the commit about keys.

## How it was tested

With the shared branch up to `a43b25713` in it:

- `mosaic_check`: the golden cases pass.
- `mosaic_interp`, all targets up to `sessions`: six tests are red, and the same six are red on `a43b25713` without this work: `values_that_stop`, `every_scenario_is_here`, `values_that_nobody_needs`, `a_load_has_the_inputs_that_its_text_names`, `random_programs_do_what_the_model_does` (2 of 35 programs), `work_in_pieces_goes_on_while_somebody_uses_the_program`. The new `guarded` and `lazy` pass.
- All of the crates concerned compile with their tests (`cargo check --tests`), and the format is right.
- `mosaic_ir`, `mosaic_scene`, `mosaic_layout`: no test is red.
- `mosaic_tools --lib`: 292 pass, also the new one about pictures, and 7 are red. Six of `diff::tests` were red because of the correction for pages, which is out again. **They weren't run after that.** The seventh, `every_function_of_the_library_is_known`, misses `storage_problem` in its list. I haven't touched that function or the list, but didn't run the test without my work.

Before that, on the state that this branch began from: `mosaic check` says the same as before about all programs in `examples` and `docs/guide`. The programs of the findings about keys, `exit`, rules and lazy columns do what the findings ask for.

**Not run:** the rest of `mosaic_interp` (`themes`, `tool_runs`, `using`, `windows`, `words`), the tests of `mosaic_check` other than the golden cases, all of `mosaic_js`, `mosaic_c` and `mosaic_prove` (the values of rules that `mosaic_ir` guards reach all three), clippy, and the Typst build of the specification.

## To go on

0. Run what wasn't run, first `cargo test -p mosaic_tools --lib diff::` and the golden cases of `mosaic_js` and `mosaic_c`, whose output can change where the value of a rule is guarded. Then clippy, and `Status: ready`.
1. 9-10.15: a real correction, with items as groups of any number of views, is about 80 lines in `mosaic_interp` (`plan/views.rs`, `one_each`). Siblings beside the `for` still switch `lazy` off without a word (`examples/cells.mos`, `grid.mos`).
2. 9-10.16: an item with a height in percent, in a lazy column with a height of its own, still counts from the wrong height. That is 11.30 and 11.16.
3. 9-10.2: a `computed` that only a view that goes away reads still stops the program. That is 14-15.1.
4. 9-10.29 and 9-10.30 aren't begun.

## For others

- `mosaic_c`: the `leave` functions run the code of `exit` again. If it stops, the value from before has to count (9-10.2). `MOS_TRY` in `base.h` does so for refinement types. The program still ends there.
- `mosaic_prove`: one line in `replay/tree.rs`, because `LayoutStyle` has the new field `loose` (commit "Give the prover's layout the new field of a style").
- `mosaic_js`: `lastExit` in `runtime/src/motion.js` runs the code of `exit` again, and a stop there still ends the program (9-10.2). I had a correction and took it back: commit "Let a view leave a page with the value from before …" has it, with a case in `tests/leaving.rs`. Its helper `goesAgain` has to begin with `export const`, because `mosaic_js/src/runtime.rs` reads nothing else at the top level. As it was, six tests of `diff` in `mosaic_tools` stopped at that.
