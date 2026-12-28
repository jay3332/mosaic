# The order of `&`, `^` and `|`, and members for bits

Status: working
Updated: 2026-12-28 07:53 UTC
Paths: crates/mosaic_syntax, crates/mosaic_check/src/body/{operands,place}.rs, std/core/bits.mos, editors, spec chapters 2 to 6

Steps 1 and 2 of [operators.md 11](../../design/operators.md#11-order-of-building), on top of `local/allow`.

## Done

- `&` binds tighter than `^`, and that tighter than `|`, as in C. The formatter, the grammars of the editors and the specification follow.
- `&=`, `|=`, `^=`, `<<=` and `>>=`. For whoever runs the program, `a |= b` is `a = a | b`, with the place evaluated once.
- `|`, `&` and `^` on two `bool`s get a certain fix: `||`, `&&` and `!=`. `~x` says that `!` flips the bits.
- `count_ones`, `leading_zeros`, `trailing_zeros`, `rotate_left`, `rotate_right` and `wrapping` for all whole numbers, `to_bits` and `from_bits` for those with a sign. All of it is Mosaic (`std/core/bits.mos`), so no backend has to know them.

## How it was tested

`bit_members.mos` compares each member with a loop over the bits: all numbers of 8 bits, some of 16, 200 of 32 and 64. It passes with a command that was built before, as a program that extends the types itself. Runs on GitHub aren't finished yet.

## Questions

None.

## For others

- Not done of step 2: `to_bits` for `float`, which needs something in each backend, and an error for a shift that is wrong for certain. No other stop is reported while compiling outside of constants, such as `x / 0`, so that would be the first.
- Nobody has measured the speed. Whether clang makes one instruction of `leading_zeros` isn't known.
