# Whatever somebody types, an answer

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 09:25 UTC
Paths: crates/mosaic_fuzz, crates/mosaic_check/src/body/looks.rs

`mosaic check`, `fmt`, `fix` and the server for editors must answer for every unfinished program, soon, and never crash.

## Every panic is told

`crates/mosaic_fuzz/src/caught.rs` is the only place in `mosaic_fuzz` that catches panics now.

- The kind of a finding is the place in the source, such as `panic at crates/mosaic_check/src/themes/shown.rs:365`.
- **Only together:** if a group of programs panics and none of them does alone, the smallest group that does is told. Before, `rules` and `run` said nothing then.
- **In tests:** a panic is hidden only while something catches it, and only on that thread. Before, one test hid the panics of all others in its process.
- A build for releases ends at a panic. It says the place first. Before, `rules` ended there with nothing but "Aborted".

## `mosaic-fuzz hunt unfinished`

Takes the programs of the repository, leaves something out, repeats it or swaps a word, and looks at the result in four ways: 32 in one package, formatted, checked alone with its fixes made, and typed into the server for editors with about 70 questions. More than 5 seconds count as a finding, and what never ends is found too. `crates/mosaic_fuzz/README.md` says how to use it, and `tests/unfinished.rs` tries 320 programs.

## Found

| Where | What | State |
| --- | --- | --- |
| `themes/shown.rs` | A `draw` without `paint`, or a `layout` without `arrange`, beside a theme that is named | Repaired in `table-pages`, with a case |
| `body/looks.rs` | A pair in brackets with a member behind them that ends in `é`, where an `Insets` is expected: `Card(around: (edge).é)` | Repaired, with a case in `habits.txt` |

Tried without another crash:

- With `hunt unfinished` of 760430c26: the seeds 0 to 7,679 in packages, and 72 of them formatted, checked and in the editor's server.
- With scripts and the command of fa612098e: about 18,000 programs in packages, and about 1,600 in the editor's server. The only crash was that of `themes/shown.rs`.

One finding was false: `checking takes too long` for seed 1924. The checker needs 0.2 s for it. The rest was the way to the backends, which takes the whole library with it, on a busy machine. That has no limit of 5 seconds now, and something is slow only if it is twice.

## Not confirmed

- *Tool* 52714477546 has built 760430c26. No test of this branch has run yet.
- What came after it isn't compiled: the case in `habits.txt`, the way of damage that gives a word another letter everywhere (so a seed gives another program than in 760430c26), and the repair of the false finding.
- The fixes that `mosaic fix` makes are tried by `check`, not with the command itself.
