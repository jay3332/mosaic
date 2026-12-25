# Messages: what newcomers and random programs found

Status: working
Updated: 2026-12-25 14:21 UTC
Paths: `crates/mosaic_check`, `crates/mosaic_fuzz/corpus`, this report

On [the third machine](machine-3.md). From `next-3`, part 1. The branch has the shared branch as of 14:01 UTC (`ab4539ea9`).

## Done

1. **A trait that nobody here may give.** `a >= b` for two `Instant`s says that they have no order, with the certain fix `a.since(b) >= 0s`. The rule is general: a type without an order, with a function `since` or `…_since` that takes one more of the same type and gives a number or a duration. Where a type lacks a trait and neither of them is declared in this package, no message proposes an `extend` any more, because that is `trait.foreign`. Instead it names the parts that have the trait (`x` and `y` of a `Point`), what gives a text (`at.iso` and `at.text()`), and the function that works without the trait (`max_by(x => x.ms)` for `max()`). This is `src/lacking.rs`.

## How it was tested

`golden` on the shared state alone, without a change of this branch, is red in six cases, and they are not of this branch: `drawing`, functions of shaders in other languages; `habits`, tokens with other names, a `let` between the members of a component, and members that are values, called as functions; `languages`, missing and unused; `types`, a wrong value that nothing else follows from.

## Questions

None.

## For others

## To go on

The list of `next-3`, one after the other, each with a case in `tests/cases`.
