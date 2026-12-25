# The same numbers on cards and on processors
Status: working
Updated: 2026-12-25 15:25 UTC
Paths: `crates/mosaic_shader`, and for `float32.sin` also `std/core/math.mos` and `crates/mosaic_ir/src/math.rs`, with their tests

This is what the board decided about the first part of `cuda`. The branch begins from `local/cuda`, with the correction for `mosaic_c` in it.

## Done
- **`float32.sin` gives the nearest number for angles of any size.** From 1.43e21 on it didn't, for 10.5 % of all `float32`: `quarter_turns` keeps what is
  left of an angle as a pair of numbers, which is too short for that. Now six parts of 2/π with 29 bits each are multiplied with the angle, which is exact for the 24
  bits of a `float32`, and `% 4.0` takes the whole turns away, which is exact too. `math.mos`, `math.rs` and `cuda.txt` do the same. A program that only uses
  `float32.sin` doesn't need `quarter_turns` and `sin_of_quadrant` any more.
- **The test couldn't see that:** for angles from 1e8 on, `float32_is_rounded_right` compared `float32.sin` with `float.sin`, and one called the other. For
  these it has a sine of its own now, which takes 256 bits of 2/π as whole numbers.
- **What is made of constants is computed with 64 bits in all shader languages**, and only the result has 32: `+ - * / %`, a sign, comparisons, `to_float32`, and
  other constants. `(16777217.0 - 16777216.0)` was 0 in a shader and is 1 now. `is_exact_with_cuda` counts such constants as exact.

## How it was tested
| What | What came out |
| --- | --- |
| The new sine in C against a sine with 96 bits of 2/π in whole numbers and `sinl`, for every 400th `float32` from 1e8 on | None of 2,128,817 is wrong |
| `cuda.txt` alone, with NVRTC 12.8 for `compute_52` and `compute_120`, on an RTX PRO 6000 Blackwell with the driver 580.159.04: every 311th `float32` from 1e8 on, with both signs | None of 5,476,056 is wrong, with each of the two |

Not yet: a build of the crates.

## What comes next
- `a.multiply_add(b, c)`, rounded once everywhere: decided, not begun.
- A name for a constant (`let`) still has 32 bits in shaders of development builds: `let big = 16777217.0` and then `big - 16777216.0` is 0. In release builds
  the optimizer may put the number there.

## For others
- `float.sin`, `cos` and `tan` lose digits from about 1e15 on, as the comment at `quarter_turns` says. Nothing changed there.
