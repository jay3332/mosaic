# A failed `expect forall` names the item

Status: working
Updated: 2026-12-28 08:49 UTC
Paths: crates/mosaic_interp/src/{compile,exec,trap.rs}, crates/mosaic_tools/src/test

Section 3 of [reach.md](../../design/reach.md), on top of `local/modules`.

## Done

- `expect forall`, also one inside of another and with several names, says for which items it is false, where they stand, and both sides if the part that is false compares two.
- `expect exists` and `expect list.any(…)` say how many items were tried, and the first three. `expect list.all(…)` names its item like `forall`.
- `mosaic test --json` has `items` (`name`, `value`, `at`), or `none_of` and `first`.

## How it was tested

Not yet: the tests are `a_failure_names_the_items` in `mosaic_interp` and `a_failure_names_the_item` in `mosaic_cli`.

## Questions

None.

## For others

Nothing.
