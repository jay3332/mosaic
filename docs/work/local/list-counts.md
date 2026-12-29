# The count of a list follows from how it is made

Status: ready
Updated: 2026-12-29 19:17 UTC
Paths: crates/mosaic_check (`refine/{term,facts,look}.rs`, `body/{proof,terms}.rs`), spec chapter 4

By the ninth machine, on top of `local/newcomer`. Random programs of the eighth machine found lists with the right count that were refused as `int[3]`.

## Done

- The checker knows the count of `take`, `drop`, `slice`, `xs[a..<b]`, `concat`, `zip`, of ranges, and of an `if` or `match` whose value gets a name first. Before, it knew `map`, `reversed`, `sorted`, `enumerated` and `List.filled`.
- A list that is changed in its place keeps its count, or gets the one that follows: after `xs[i] = e`, `swap`, `push`, `insert`, `remove(at:)`, `pop`, `append` and `insert_all`. So a list is a `Filled` after a `push`, also if nothing else is known about it.
- Not in loops: at the start of one that changes the list, its count ends.

## How it was tested

- An independent review found wrong counts that were accepted when arguments are checked in another order than they run, and two older holes of the same kind. All are repaired, and the wrong programs are cases in `fixed_lists.txt`.
- Try 52578034979 (`mosaic_check`, `mosaic_solver`) and 52581228839 (`mosaic_js`, `mosaic_c`) pass for it.
- *Whole* 52589357239 on b0ad8b5a3 passes in 14 of 15 parts. The failure in the last one, `case20` of `workers.rs`, was there before.

## Questions

None.

## For others

Nothing yet.
