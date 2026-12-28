# Random programs with parts of lists and lent places

Status: working
Updated: 2026-12-28 10:59 UTC
Paths: crates/mosaic_fuzz

By the ninth machine, on top of `local/lent`. **Taken from:** "How to know that it is right" of [low-level.md 10](../../design/low-level.md#10-order-of-building).

## Done

Written, not compiled yet:

- `xs[a..<b]` and `xs[a..b]` as a value and as a place, also with a step behind it.
- Functions of the module and of types with `mutating` parameters, also generic ones and ones that call themselves. Calls lend variables, fields, items, parts of lists and states, and name their arguments in any order.
- The evaluator is written from chapter 6 and not from the checker. Reading it that way already showed that the chapter named a stop that doesn't exist.
- Two features, `parts` and `lent`, for `--only` and `--without`.

- `gh workflow run tool.yml --ref <branch> -f random=true` builds `mosaic-fuzz` too, so that a machine that can't compile it can still run it.

A seed gives another program than before.

## How it was tested

Not yet.

## Questions

None.

## For others

Nothing yet.
