# Attack 1: corrections in the checker, chapters 5 and 6, part 1

Status: ready
Updated: 2026-12-25 19:05 UTC
Paths: `crates/mosaic_check/src/body/{behind,convert,expr,lambda,mod,optional,place}.rs`, `effects.rs`, `again.rs` and `checker.rs` there, four files of its cases; `crates/mosaic_interp/tests/library/optional.mos` and `optional_views.mos`; one sentence each in `spec/src/chapters` 04, 05 and two in 06

Five findings from [chapters 5 and 6](../findings/chapter-5-6.md) that pass the check and then compute something wrong. "5-6.4" is finding 4 there.

Taken over by the [third machine](machine-3.md) at 2026-12-25 18:13 UTC.

## Done

| Finding | What happened | What changed | Commit |
|---|---|---|---|
| 5-6.6 | After `var k = 5` and `forall x in xs { … k = 0 … }`, `k` was still known to be 5, so 0 became a `Pos` | What the condition and the body of a quantifier assign is forgotten before both, as at the start of a loop | `8012ac60b` |
| 5-6.15 | `exists x in xs where up()` could change states, print and wait in the middle of an expression | Effects there are `effect.not_pure`, in functions with `needs` too. Assigning a variable of the function is allowed, as before | `fd8154117` |
| 5-6.5 | `?` returned `none` as an `int? where self != none` | It is proved like a value behind `return`, and is `refine.unproved` | `84eed8bb6` |
| 5-6.14 | `?` in a lambda without a result ended it without a word | `try.type`, as in a function without a result | `ff5b7bae7` |
| 5-6.4 | `w?.xs[first()] += 1` read `w` before `first()` changed it, and wrote the old one back | The optionals in front of `?.` are looked at once more after the indexes. If one is `none` by then, the assignment ends there | `276b8b719` |

Each commit has its cases, and the sentence of the specification that was missing.

An effect in a quantifier is reported once, also in a function that has to be pure itself. Before, `given` in the case "effects in a quantifier" got the fix "let `given` have effects", which wouldn't have helped: the quantifier has to be pure in every function.

## How it was tested

With the shared branch of 17:57 (`297bb2703`), on the third machine, Linux with 4 cores:

- `cargo test -p mosaic_check`: `--lib` (91), `certain`, `large`, `library`, `lowered`, `random` and `spec` pass. Of `golden` six cases fail, and the same six fail in `Whole` on `603096592` without this branch: `gestures`, keys; `habits`, percentages as text, borders, fonts, and tokens as texts; `services`, an implementation that does more than its service says.
- `cargo test -p mosaic_interp`: everything passes, with the new tests in `optional.mos` and `optional_views.mos`.
- `cargo test -p mosaic_js --test views --test golden`, and `--test library optional`, which runs `optional.mos` with Node: everything passes. `optional_views.mos` isn't among the programs that `mosaic_js` runs.
- `cargo fmt --check` and clippy with `-D warnings` for `mosaic_check`: nothing.
- `mosaic_c` runs `optional.mos` too. Not tried on this machine.

One program of the case "what `?` returns for a type with a condition" compared a `Present` with an `int`, which the shared branch refuses since then. It has a `?? 0` now.

## Questions

None.

## For others

- `if all { k += start }` with `k = 5` and `start > 0` isn't enough to show `k > 0`: where two values of a variable meet, only what both have in common is known. That
  isn't new, and belongs to the proofs.
- Not begun, for `local/attack-5-6-fixes-2`: a mistake in the interpreter ends one test and not the whole run (7-8.10), pictures of the package in tests (9-10.26), and the memory
  of all values (5-6.9).

## To go on

Nothing is left on this branch. The findings of chapters 5 and 6 that no branch corrects yet are in [`chapter-5-6.md`](../findings/chapter-5-6.md): compare with `attack-7-8-fixes-5`, which has some of them.
