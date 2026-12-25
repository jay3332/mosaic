# Attack 1: corrections in the checker, chapters 5 and 6, part 1

Status: working
Updated: 2026-12-25 18:13 UTC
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

## How it was tested

- `Try` 51810920844 on `607bd4640`, `mosaic_check mosaic_interp`: the same code. Formatting and clippy with `-D warnings` pass, and all tests of `mosaic_interp` but
  one: `optional_views.mos` had two root views in one component. That is corrected in `276b8b719`.
- The new cases in `mosaic_check` had no expected lines in that run. They are what it found, read one by one. Three of their programs had a mistake and were changed
  afterwards: a `;` in the body of a quantifier, `count` as a function, and two statements on one line. So these lines weren't tested before this commit.
- `mosaic_check` had these other failures, which the shared branch `dd9724077` has too: `golden` ("effects, errors that nobody looks at", "specs, statements do nothing",
  "tests, services for a component"), `certain` ("new: name.not_a_value: write `…`") and `large::components_with_two_ways_to_the_next`.
- `mosaic_js` and `mosaic_c` run `optional.mos` and `optional_views.mos` too. Not tested yet.

## Questions

None.

## For others

- `if all { k += start }` with `k = 5` and `start > 0` isn't enough to show `k > 0`: where two values of a variable meet, only what both have in common is known. That
  isn't new, and belongs to the proofs.
- Next, on `local/attack-5-6-fixes-2`: a mistake in the interpreter ends one test and not the whole run (7-8.10), pictures of the package in tests (9-10.26), and the memory
  of all values (5-6.9).
