# Kernels through CUDA
Status: working
Updated: 2026-12-25 10:45 UTC
Paths: `crates/mosaic_shader` for the text of CUDA, `crates/mosaic_compute`

## Done
- **The text that `mosaic_shader` writes for CUDA has run on a card, and gives the same bits as the interpreter.** `crates/mosaic_shader/tests/cuda.rs`
  compiles it with NVRTC, `nvcc` and clang, runs it, and compares: every function of `cases.mos` with random arguments, random functions, and whole
  kernels, also those of `mosaic_compute`'s tests. Without a card or a compiler it says what is missing and passes.
- **The edges.** `edges_do_the_same` gives every function numbers where something ends, all pairs of them: NaN with different bits, zeros with both signs,
  numbers near zero, infinity, 2³¹ and its neighbors, the smallest `int`. Everything that `+ - * / %`, `sqrt`, shifts, comparisons and conversions give is
  right to the last bit, also near zero. Negated comparisons with NaN, the smallest `int` divided by -1, floats that are too large for an `int`, and
  what OpenGL computes with 16 bits are right as well: none of that needed a correction for CUDA.
- **`Kernel::cuda`** has a whole kernel, like `Kernel::metal`. It didn't exist.
- **Corrected: lists that every item can read (`Type::Buffer`) couldn't be compiled for CUDA.** The text read `run.mo_w0`, which only Metal's `mo_Run` had.
- **Corrected: `float32.sin`, `exp` and `pow` gave other bits than on the processor**, because the crate took the card's own functions, as for `float`. Now
  `src/cuda.txt` computes them with pairs of numbers with 32 bits, knows how far these can be off, and computes the few arguments that aren't sure
  with 64 bits, word for word like `std/core/math.mos`. An exponent that is made of constants keeps its 64 bits.
- **`is_exact_with_cuda`, and `Kernel::exact_with_cuda`,** say whether a function gives the same bits with CUDA as on the processor. It does if all of its
  floating-point numbers are `float32`. `Kernel::exact` is only for kernels without any, so with CUDA more of them can go to the card by themselves.
- **`CUDA_OPTIONS`** are the three options that a compiler needs. `every_option_is_needed` shows for each what goes wrong otherwise. A root is written as
  `__fsqrt_rn`, which is right with any options. `sqrtf` needs `-prec-sqrt=true`, and with clang it was off by one unit for 47 of 400 numbers.
- **`float` takes more functions from the card with CUDA**: `asin`, `acos`, `atan` and `atan2` were translated from `math.mos` and computed with 32 bits, and
  the others had checks around them that CUDA's don't need. `log10` stays ours: `log10f(1e9)` is 9.000001, and the library says that powers of 10 are exact.
- **Faster:** `/` and `%` without the ways around mistakes of Metal's compiler, and a check of `+` and `-` that is one comparison if a side is a constant. A
  kernel of 16 rounds with `* + % / -` takes three quarters of the time, a loop that only adds 0.7.
- **Without a card**, `tests/processor.rs` compiles the same functions and kernels as C++ and runs them on the processor, also with the edges, and
  `tests/check.rs` looks at the text.

## What a compiler has to be told
| Option | Without it | What it costs |
| --- | --- | --- |
| `-fmad=false`, clang: `-ffp-contract=off` | `a * b + c` is rounded once: 274 of 4,096 results are wrong | A polynomial takes 1.6 times as long. `sin`, `exp` and `pow` lose nothing |
| `-ftz=false` | Numbers below 1.2e-38 become 0: 196 of 12,996 sums | Nothing |
| `-prec-div=true` | Quotients are off by one unit: 608 of 12,996 | A quotient takes 1.3 times as long |

- With `-use_fast_math`, six more functions are wrong.
- Optimization changes nothing: levels 0 to 3 of the driver, `-G`, and PTX for `compute_52` or `compute_120` give the same words for 60 random functions.
- NVRTC refuses an option that is given twice.
- **Warnings:** 177 (`declared but never referenced`), 550 (`set but never used`) and 186 (`pointless comparison of unsigned integer with zero`), because
  a program may have such things. Clang says the same with other words. The test turns these off and fails for any other.
- **Which cards and drivers:** NVRTC and `nvcc` 12.8 write PTX 8.7, which only a driver for CUDA 12.8 takes. What they write for `compute_52` also loads
  with any other version from 4.1 on in its first line (`.version`), and with 120 only 8.7 does. An older driver wasn't there to try.
- **Time:** all 158 functions of `cases.mos` take 1.3 s with NVRTC, as long with clang and three times as long with `nvcc`, and the driver 1.2 s to load them. One small kernel
  takes 17 ms and 5 ms, with `float32.sin` 42 and 22, with `float32.pow` 101 and 80.

## How far the card's own functions are off
`float` takes them, and `float32` except for `sin`, `exp` and `pow`. For all 2³² arguments, or 2²⁸ random pairs, in units in the last place of the exact result:

TABLE_FAR

## What exact functions take
TABLE_LONG

- Three of four are computed twice as fast as the kernel gets its lists, so in a kernel an exact function takes TODO

## How it was tested
TODO

## Questions
None. What I would like somebody to decide is under *For others*.

## For others
TODO
