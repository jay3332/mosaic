# A failed `expect forall` names the item

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_interp/src/{compile,exec,trap.rs}, crates/mosaic_tools/src/test

Section 3 of [reach.md](../../design/reach.md), on top of `local/modules`.

## Done

- `expect forall`, also one inside of another and with several names, says for which items it is false, where they stand, and both sides if the part that is false compares two.
- `expect exists` and `expect list.any(…)` say how many items were tried, and the first three. `expect list.all(…)` names its item like `forall`.
- `mosaic test --json` has `items` (`name`, `value`, `at`), or `none_of` and `first`.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Tool 52262967490 built the command. With it, `forall` and `exists` said the right thing in all eight cases of the test here. `.all` and `.any` didn't name their items yet; that is corrected since. The tests are `a_failure_names_the_items` in `mosaic_interp` and `a_failure_names_the_item` in `mosaic_cli`, and no run has had them yet.

## Questions

None.

## For others

Nothing.
