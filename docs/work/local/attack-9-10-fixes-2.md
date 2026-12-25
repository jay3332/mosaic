# Corrections for chapters 9 and 10, second part
Status: working
Updated: 2026-12-25 20:45 UTC
Paths: `crates/mosaic_check/src/comps/rules/{keys,walk,lazy}.rs`, `body/{proof,view/style}.rs`, `refine/facts.rs`, `codes/components.rs`, `crates/mosaic_ir/src/{guards,mono,style}.rs`, `crates/mosaic_interp/src/runtime/remove.rs`, `crates/mosaic_layout/src/{style,child}.rs`, `crates/mosaic_scene/src/{lazy,restyle}.rs`, `edit/field.rs`, `spec/src/chapters/09-views.typ`, `14-execution.typ`, two lines of `docs/design/language.md`, their tests, and this report

It goes on from [`attack-9-10-fixes.md`](attack-9-10-fixes.md): the serious findings of [`chapter-9-10.md`](../findings/chapter-9-10.md) that nobody had begun.

## Done

| Finding | What changed |
| --- | --- |
| 9-10.2 | If the code of `exit` stops when it runs once more, the program goes on, and the view leaves with the value from before. Conditions around the view prove nothing in this code, so `part(count)` is `refine.unproved` there, with a note that says why and to ask in the code itself. Names that a `for`, `if let` or `match` binds keep what is known about them |
| 9-10.3 | The value of a `set` is worked out only while its condition holds. `mono` writes the condition into the value (`mosaic_ir/src/guards.rs`), so all backends have it. Only values that can stop the program or do something get this, and also a condition behind another one, as in `when a { when b { … } }` |
| 9-10.10 | Views that are arguments count for `view.key`: a view, a list of them, and a function that gives one |
| 9-10.11 | So does a gesture with a `state`, at a view and at a call |
| 9-10.12 | So does a `provide` of a service that has a state |
| 9-10.13 | An `enter` needs no key only if it repeats `.forever` in every branch |
| 9-10.14 | A lazy column holds an item in its place whose height is known. If none can be seen, the same part of the item at the top stays above |
| 9-10.15 | Not corrected, but said: the warning `view.lazy` at `lazy: true` when an item isn't exactly one view, with the reason and what helps |
| 9-10.16 | A lazy column with a height of its own has that height. The room for items that aren't there no longer counts for how low it can be |
| 9-10.24 | Bringing the caret into sight takes a view with `sticky` where it is shown |
| 9-10.31 | Answers that were found while components contained each other aren't kept |
| 9-10.32 | A loop in a file of the library isn't asked for a key because of what a theme of the program adds |
| 9-10.66 | A `let` is followed to its value |

## Questions

1. 9-10.26, pictures from files in tests: `stage/offstage.rs` says on purpose that a test "runs without them, on every computer". The files of a package are there on every computer, so I think the finding is right, but it is a decision. Not begun.
