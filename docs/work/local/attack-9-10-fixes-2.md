# Corrections for chapters 9 and 10, second part
Status: working
Updated: 2026-12-25 20:45 UTC
Paths: `crates/mosaic_check/src/comps/rules/{keys,walk,lazy}.rs`, `body/{proof,view/style}.rs`, `refine/facts.rs`, `codes/components.rs`, `crates/mosaic_ir/src/{guards,mono,style}.rs`, `crates/mosaic_interp/src/runtime/remove.rs`, `crates/mosaic_layout/src/{style,child}.rs`, `crates/mosaic_scene/src/{lazy,restyle}.rs`, `edit/field.rs`, `spec/src/chapters/09-views.typ`, `14-execution.typ`, two lines of `docs/design/language.md`, their tests, and this report

It goes on from [`attack-9-10-fixes.md`](attack-9-10-fixes.md): the serious findings of [`chapter-9-10.md`](../findings/chapter-9-10.md) that nobody had begun.

## Done

| Finding | What changed |
| --- | --- |
| 9-10.2 | If the code of `exit` stops when it runs once more, the program goes on, and the view leaves with the value from before, also on a page. Conditions around the view prove nothing in this code, so `part(count)` is `refine.unproved` there, with a note that says why and to ask in the code itself. Names that a `for`, `if let` or `match` binds keep what is known about them |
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

## To go on

1. 9-10.15: a real correction, with items as groups of any number of views, is about 80 lines in `mosaic_interp` (`plan/views.rs`, `one_each`). Siblings beside the `for` still switch `lazy` off without a word (`examples/cells.mos`, `grid.mos`).
2. 9-10.16: an item with a height in percent, in a lazy column with a height of its own, still counts from the wrong height. That is 11.30 and 11.16.
3. 9-10.2: a `computed` that only a view that goes away reads still stops the program. That is 14-15.1.
4. 9-10.29 and 9-10.30 aren't begun.

## For others

- `mosaic_c`: the `leave` functions run the code of `exit` again. If it stops, the value from before has to count (9-10.2). `MOS_TRY` in `base.h` does so for refinement types. The program still ends there.
- `mosaic_prove`: one line in `replay/tree.rs`, because `LayoutStyle` has the new field `loose` (commit "Give the prover's layout the new field of a style").
- `mosaic_js`: 10 lines in `runtime/src/motion.js` and a case in `tests/leaving.rs` (commit "Let a view leave a page …").
- `mosaic_interp/tests/library.rs`, `numbers`: it was red on the state that I began from, because `check_functions` changes `expect` only at the start of a line, and `numbers.mos` had one inside of a `for`.
