# Signs in the library

Status: working
Updated: 2026-12-28 11:49 UTC
Paths: std/core/{collections,services,types}.mos, crates/mosaic_check/src/{lost_part.rs,body/named_signs.rs}, crates/mosaic_check/src/body/{call,compare}.rs, examples/ports

By the ninth machine: step 5 of [operators.md](../../design/operators.md#11-order-of-building), and `operator.lost_part` of step 6. On `local/both`.

## Done

- `Summable` asks for `+` in place of `adding`, and all numbers and dimensions have it (before: `int`, `int64`, `float`, `px`, `Duration`).
- `Instant.plus`, `Instant.since`, `Point.plus` and `Point.minus` are gone: the language has these signs already. `mosaic fix` writes the sign for them, with parentheses only where they are needed. The same repair works for a type of a program that has the sign, and other names such as `times` and `subtract` get it as a likely one.
- Two moments compared with `<` get `a - b < 0s` as their repair.
- `operator.lost_part` (warning): a sign whose result has a part of the left value without looking at the one of the right value.
- Guide, skill, two tutorials, the template of `mosaic new`. The types of `drawing_board`, `ray_weekend` and `fluid` have signs.

**Not as designed:** the signs of numbers, `Point` and `Instant` aren't written down as `intrinsic func +(…)`. The comments of the types name them, so `mosaic docs Instant` shows them. Traits find them without it.

## How it was tested

Not compiled yet. The calls in the examples still have to be changed, with the `mosaic fix` of the new build.

## Questions

None.

## For others

`Set.minus` stays: a set has no signs.
