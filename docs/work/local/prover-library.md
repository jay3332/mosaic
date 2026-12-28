# The prover decides more of the library
Status: ready
Updated: 2026-12-28 22:37 UTC
Paths: `crates/mosaic_prove`, `crates/mosaic_solver/src/near.rs`

## Done
`everything_in_the_library_fits` decides 194 of 290 components (66.9 %), 168 before. In `std` alone it is 159 of 224 (71 %), 146 before. The goal of 85 % isn't reached.

Of the 26 components more, only some are proofs that everything fits. For 20 of the 194 the answer is an example in which something sticks out, mostly on purpose, as in `Select`. 21 of the 96 that are left have such an example too, but something else in them isn't decided. Three that have no views are no longer asked: `Program`, `PlainProgram`, `Hand`.

The reason "how many lines the line breaks in a text make" was misleading: a message lists everything in the whole component that isn't known exactly, not what the failing part depends on. Of the 78 components of `std` that were unknown, 33 failed at a `layout`, whose children could be anywhere.

- **Layouts** (`boxes/custom.rs`, `exec/arrange.rs`). `arrange` runs on the sizes of the model, as often as in `mosaic_layout`: without limits for the natural width, at its width for the height, and once more if its height isn't the one that it asked for. A child is laid out for each width that `arrange` measures. Up to three children may be there or not: it runs once for each possibility. Where the number of children isn't known (a slot, a list) or the code isn't followed, they can be anywhere, as before. Examples with a `layout` run too.
- **A false proof is gone, which is older than this work.** After code that takes too many steps, skipped statements left wrong values. That the program doesn't stop was then a fact about these values, could contradict the others, and everything was proved. Now there is no such fact after code that isn't followed. The case is `Long` in `tests/honest/all.mos`.
- **What is too hard** (`Solver::cases_near`, `refute_near`). Where the solver runs out of steps, it looks for cases in which a part is wrong and the facts near it hold, and adds the facts that a case gets wrong, six times at most. These cases may be impossible, so each is run, and only a run in which the statement is wrong is an answer. No limit was raised.
- An outside function gives equal answers in an example. That only restricts the search.
- A message said "`note` isn't `none`" where it is `none` that makes a statement wrong.
- Parts of a question that have a name are taken apart too. A fact says that a name is the same as what it means, so this changes no answer, but smaller parts are easier.

**Time.** With the examples for what is too hard, `Help` of `ports/drawing_board` took 10 s instead of 0.2 s, and 23 s on GitHub, which is over the limit of the library test. Finding the two examples took 0.1 s. The rest went into making them simple, with a run of the whole page for each of 64 strings, and into fixes, each of which was asked about to the end although one part was already too hard. Now strings are left out in groups, and a fix is given up at the first part that is too hard. That proves the same things, since all parts have to hold. Also, each part of a question is asked with few facts and then with all, before the next one, so that nothing is asked about parts for which no time is left. `Help` takes 2.2 s, and `PointerMenu`, the slowest one now, 6.4 s instead of 8.8 s. All 1143 components and kernels of the test get the same answers in the same words as before.

## How it was tested
On Linux, after taking in the shared branch: all tests of `mosaic_prove` with `--features check` and of `mosaic_solver` pass, except those that are marked as ignored. Clippy has no warnings for either (`mosaic_prove` also without `check`), and `cargo check --workspace --tests` passes. The tests of other crates and other systems weren't run.

`tests/honest/layouts.mos` has twelve components with proved, refuted and unknown statements. `agree` lays out each of them in random runs, and everything that was proved holds in them. `what_is_too_hard_is_refuted_only_by_a_run` asks everything in `tests/honest` again with a single step for the solver: no answer may be wrong then. Without the new search it fails.

The library test needs 3.4 GB on four cores and 2.6 GB on one, with and without this change, so it ran on one.

## Questions
1. What does a statement about `self` say while a component shows nothing, as with `if wide { Row { … } }` at the root? The specification says that `self` has the facts of its root view, but not what holds without one. The prover says that `self.children.count == 1` is *proved* there, so it only counts frames with a root view. I left that as it was.

## For others
- `Bar` (`std/ui/navigation.mos`): where it is lower than `control.bar` and `max_lines` is more than 1, `TextAfter` measures the title at its natural width and places it with less, so that it gets higher than the bar.
- `Pagination` (`std/ui/panes.mos`): with very large numbers not even "x of y" has room at 320 px, and it is cut without a sign.
- `ChartPanel`: a long value in which a line can't break sticks out by 30 px.
- `Items` (`std/ui/markdown_look.mos`): with letters larger than the room, the marks of a list are wider than it.
- These four are in `MISTAKES` of `tests/library.rs`. Perhaps a fifth: in `Segments`, a name with a line break seems to be higher than its row. No example shows it yet.
- `docs/design/proving.md` says about custom layouts that children are anywhere. It should say: "**Custom layouts**: `arrange` runs on the sizes of the model, if it is known which children there can be. Otherwise they are anywhere, with any size within their limits." And after "the answer is *unknown*, because it takes too long": "unless a case that meets the facts near the question is wrong in a run."

What the groups that are left would need:

- **`Segments`** (15 of the whole test, one for each type): the failing part is about the lines of a text in a row of fixed height, see above. An example, or a proof that there is none, decides all of them.
- **Too long** (`ListRow`, `RowList`, charts, calendars, tables): examples for `ListRow` and `RowList` are found, but the parts besides them stay too hard. They need smaller questions, such as one for each value of `card_pad`.
- **Slots inside of a `layout`** (`NavItem`, `Section`, `Dialog`, `Panel`, `Sheet`): `arrange` with an unknown number of children, a new design.
- **Loops with an unknown number of rounds** (`Timeline`, `Steps`, `PageNumbers`, `Tree`, `SelectionBar`): facts that hold after each round.
- **A state that can be any number** (`SplitPane`, `Turning`, `LongParts`): what stays true of a state in all turns.
- **Texts whose parts come from a list** (`EntryText`, `CodeText`, `Sentence`), **functions from outside that give views** (`TableCells`), and **`Router`**: the model would have to follow these.
