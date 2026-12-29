# Signs in the library

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/{collections,services,types}.mos, crates/mosaic_check/src/{lost_part.rs,body/named_signs.rs}, crates/mosaic_check/src/body/{call,compare,moments}.rs, examples

By the ninth machine: step 5 of [operators.md](../../design/operators.md#11-order-of-building), and `operator.lost_part` of step 6. On `local/both`.

## Done

- `Summable` asks for `+` in place of `adding`, and all numbers and dimensions have it (before: `int`, `int64`, `float`, `px`, `Duration`).
- `Instant.plus`, `Instant.since`, `Point.plus` and `Point.minus` are gone: the language has these signs already. `mosaic fix` writes the sign for them, with parentheses only where they are needed. The same repair works for a type of a program that has the sign, and other names such as `times` and `subtract` get it as a likely one.
- Two moments compared with `<` get `a - b < 0s` as their repair.
- `operator.lost_part` (warning): a sign whose result has a part of the left value without looking at the one of the right value.
- Guide, skill, two tutorials, the template of `mosaic new`. The types of `drawing_board`, `ray_weekend` and `fluid` have signs.
- All calls in the programs: 14 examples only use those of `Instant` and `Point`; `drawing_board`, `ray_weekend` and `fluid` have their own vectors and colors. Then by hand: numbers in front where a book has them (`origin + t * direction`), `now - 3h` for `now.plus(-3h)`, `+=`. `Vec` of `drawing_board` got `-v` and `v / n` (`v * (1.0 / n)`, so the numbers stay the same).

**Not as designed:** the signs of numbers, `Point` and `Instant` aren't written down as `intrinsic func +(…)`. The comments of the types name them, so `mosaic docs Instant` shows them. Traits find them without it.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

With the build of a98e60af0: `mosaic check` is clean and `mosaic test` passes for the 17 programs that were changed (`glass`, `sketch`, `notes`, `stack`, and in `ports` all but `jless`, `piano_roll`, `puzzles` and `seven_guis`, which had nothing to change). `sqlime` has one warning, `access.heading_jump`, as before. Every line of the changes was read.

**Not compiled yet:** the corrections of the next section, and their case in `traits.txt`, whose answers are written by hand.

## What the first big use of `mosaic fix` found

No repair changed what a program computes. Corrected in `named_signs.rs`:

| Program | Before | Now |
| --- | --- | --- |
| `v.divided(by: r)`, with `type Radius = float where self >= 0.0` for `r` | no repair at all | `v / r` |
| `v + w.scaled(2.0)`, and so every `v.plus(w.scaled(2.0))` | `v + (w * 2.0)` | `v + w * 2.0` |
| `v.scaled(-1.0)` | `v * (-1.0)` | `v * -1.0` |
| `at.plus(-3h)`, `at.plus(-24h * days)` for an `Instant` | `at + (-3h)`, `at + -24h * days` | `at - 3h`, `at - 24h * days` |
| `at = at.plus(1s)` | `at = at + 1s` | `at += 1s` |

Not corrected:

- `v.negated()` and `v.neg()` have no repair, although the type has `-v`.
- `at.plus(9h + 30min)` stays `at + (9h + 30min)`: without parentheses the last digit of a `float` can differ. In the examples they are gone, by hand.

## Questions

None.

## For others

`Set.minus` stays: a set has no signs.
