# Kernels through CUDA
Status: ready
Updated: 2026-12-25 15:16 UTC
Paths: `crates/mosaic_shader` for the text of CUDA, `crates/mosaic_compute`, one line in `crates/mosaic_c/src/views/pixel.rs`

## Done
- **A correction that the shared branch needs soon.** What it took in at 14:45 and 14:55 UTC breaks `pixel` in native programs: `mosaic_c` makes C of the text for
  CUDA, and that text has C++ in it now. I had said `ready` without trying `mosaic_c`. The text of `translate_pixel` has none of CUDA's own helpers any more,
  and `mosaic_c` knows one more word, `__fsqrt_rn`. `text_of_a_pixel_for_cuda_is_almost_c` says which words the text can have. All other languages have the
  same text again as before this branch: only CUDA has the exact functions of `float32` under names of their own.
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
  Release builds make shaders of what the optimizer leaves, and there `x.sqrt()` has become `float(x).sqrt().to_float32()`. That counts as exact, too: one
  step with 64 bits that is rounded again gives the same `float32` as a step with 32 bits (compared for `+ - * /` and `sqrt` with 399 million pairs).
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
| `-ftz=false`, which clang does by itself | Numbers below 1.2e-38 become 0: 196 of 12,996 sums | Nothing |
| `-prec-div=true`, which clang does by itself | Quotients are off by one unit: 608 of 12,996 | A quotient takes 1.3 times as long |

- With `-use_fast_math`, six more functions are wrong.
- Optimization changes nothing: levels 0 to 3 of the driver, `-G`, and PTX for `compute_52` or `compute_120` give the same words for 60 random functions.
- NVRTC refuses an option that is given twice.
- **Warnings:** 177 (`declared but never referenced`), 550 (`set but never used`) and 186 (`pointless comparison of unsigned integer with zero`), because
  a program may have such things. Clang says the same with other words. The test turns these off and fails for any other.
- **Which compilers:** NVRTC 11.7 (2022), 12.0, 12.8, 13.0 and 13.5 (December 2026), `nvcc` 12.8 and clang 21.1.8. None says anything else. `float32` is
  the same with all of them. What `float` gives can depend on the compiler: in NVRTC 13.5, `atan2f` and `cbrtf` have other last digits than in 12.8, and in
  clang `hypotf` has.
- **A driver refuses PTX of a newer compiler**, only because of the version in its first line: `CUDA_ERROR_UNSUPPORTED_PTX_VERSION`, 222. With an older version
  there, such as `.version 9.0`, this driver takes what NVRTC 13.5 writes, and the results are right. Programs for `compute_52` load with every version from 4.1 on,
  for `compute_75` from 6.3 on, and for `compute_120` from 8.7 on. If nobody says for which card, NVRTC writes for `compute_52`, from CUDA 13 on for
  `compute_75`. So a program that makes PTX on the computer of somebody else should write the oldest version there. The tests do so if they have to.
- **Time:** all 169 functions of `cases.mos` together take 1.6 s with NVRTC, 2.1 s with `nvcc` and 2.2 s with clang, and the driver needs 1.5 s to load
  them. One small kernel takes 17 ms and 5 ms, with `float32.sin` 42 and 22, with `float32.pow` 101 and 80.

## How far the card's own functions are off
`float` takes them, and `float32` too except for `sin`, `exp` and `pow`. This is for all 2³² arguments, or 2³² random pairs with `a` from 2⁻⁸ to 2⁸ and `b` the
same with both signs. A unit is one in the last place of the exact result, so the nearest number is off by at most 0.5.

| Function | Not the nearest number | Off by more than one unit | At most |
| --- | --- | --- | --- |
| `sin`, `cos` | 9.9 %, 10.0 % | 0.29 %, 0.28 % | 1.50, 1.51 |
| `tan` | 19.5 % | 4.4 % | 3.10 |
| `exp` | 3.7 % | 0.42 % | 1.93 |
| `ln`, `log2` | 1.7 %, 0.28 % | none | 0.86, 0.92 |
| `log10`, which is `log2` times a constant | 27.6 % | 8.5 % | 2.20 |
| `sqrt` | none | none | 0.5 |
| `cbrt` | 12.8 % | 0.008 % | 1.17 |
| `hypot` | 12.6 % | 8 pairs | 1.01 |
| `pow` | 4.3 % | 0.002 % | 2.23, and 0.91 with exponents up to 4 |
| `asin`, `acos`, `atan`, in radians | 5.1 %, 1.5 %, 7.2 % | 0.28 %, 0.58 %, 1.4 % | 2.33, 2.30, 2.19 |
| `atan2`, in radians | 39.3 % | 7.8 % | 3.07 |
| `float32.sin` up to 1e21, `float32.exp` | none | none | 0.5 |
| `float32.pow` | 31 pairs | none | 0.50 |

- None gives infinity or no number where the exact result is a number, or the other way round. Zeros have the right sign.
- That is NVRTC 12.8. With 13.5, `cbrt` is off by at most 0.99 and `atan2` by 2.80, and all others are the same.
- From 1.4e21 on, `float32.sin` of `math.mos` itself isn't the nearest number: see *For others*. With CUDA it gives what `math.mos` gives, for all numbers.
- Angles are in degrees in Mosaic. So the last four functions of `float` were multiplied by 57.29578, and for this table by its inverse: two more roundings.

## What exact functions take
In billions a second, with NVRTC. *Lists*: a kernel that reads a number, computes this and writes a number, for 16,777,216 of them. *Alone*: a loop that does
nothing else.

| Function | Lists: the card's own, ours | Alone: the card's own, ours |
| --- | --- | --- |
| `sin` | 314, 238 | 1235, 386 |
| `exp` | 338, 301 | 3602, 521 |
| `pow(b)` | 301, 184 | 419, 203 |
| `pow(2.4)` | 328, 186 | 524, 218 |

- So an exact function takes 1.1 to 1.8 times as long in a kernel that does nothing else, and 2.1 to 6.9 times alone. Only with 64 bits, as in `math.mos`,
  it would be 14 billion sines, 19 billion exponentials and 9 billion powers a second.
- Not sure with 32 bits, and computed again with 64: 0.10 % of the sines, 0.02 % of the exponentials, 0.10 to 1.0 % of the powers, and 5.4 % where exponents are
  whole or half numbers up to 40, because those results are often exact. The card computes 32 items together, and all wait for one that isn't sure. If that cost
  nothing, the sine would reach 419, the exponential 593 and the powers 224 and 241 alone.
- An exact root takes 1.8 times as long alone as `-prec-sqrt=false` would, and no longer in a kernel that reads and writes lists.
- Tried, and no faster: positions in lists with 64 bits, and fewer comparisons where a float becomes an `int` or may be NaN.
- The card's own functions against what we wrote before: `asin`, `acos` and `atan` are 9 to 11 times as fast, `cbrt` 5, `atan2` 2.3, `hypot` 1.7, and those that
  only lost the checks around them 1.1 to 2.2 times.

## How it was tested
On an RTX PRO 6000 Blackwell with the driver 580.159.04 (CUDA 13.0) under Linux: `machine-8.md` on the branch `local/machine-8`. NVRTC 12.8 makes PTX for
`compute_52`, which is what it does if nobody says anything. `nvcc` 12.8 and clang 21.1.8 make it for `compute_120`, which is this card.

All runs on the card were before `local/nvidia` was taken in at 14:52 UTC. That state, with the correction for `mosaic_c`, has passed GitHub's `Try`:

- Linux: `mosaic_shader`, `mosaic_compute` and `mosaic_gpu`, also the tests that run the text for CUDA as C++ on the processor. In `mosaic_c`, everything about
  `pixel` passes, and `blocks_of_the_model` fails for `sizes_that_never_settle` and `watch_never_settles`: the program stops with another message for
  `turn.endless`. That has nothing to do with shaders.
- macOS: `mosaic_shader` and `mosaic_compute`, with Metal and Apple's OpenGL.

The tests on the card wait for a build.

| What | What came out |
| --- | --- |
| `MOSAIC_CLANG=…/clang++ cargo test -p mosaic_shader`, 13:12 UTC | All tests pass. With each of the three compilers 67,600 runs with random arguments, and 397,669 at the edges |
| `MOSAIC_NVCC=/none cargo test -p mosaic_shader`, 14:50 UTC, and clippy, after the last change to `src/exact.rs` | Passes: 36 tests, 8 of them on the card |
| `MOSAIC_NVRTC=…/libnvrtc.so.13` with `--test cuda`, and so on | 8 passed with NVRTC 11.7, 12.0, 13.0 and 13.5 |
| `MOSAIC_CASES=20000 MOSAIC_SEED=77` with `--test cuda functions_do` | Passes: 3,380,000 runs, only with NVRTC |
| `MOSAIC_SEED=9000 MOSAIC_SEEDS=60 MOSAIC_CASES=400` with `--test cuda random`, and 20000, 80 and 300 | Passes: 2,880,000 runs of random functions, only with NVRTC |
| `MOSAIC_ALL=1` with `--test cuda functions_of_float32` | Passes: `sin`, `exp` and `pow(1.0 / 2.4)` for all 2³² numbers, and 1.26 billion pairs for `pow` |
| `MOSAIC_NVRTC=/none MOSAIC_NVCC=/none`, and `CUDA_VISIBLE_DEVICES=` | Each test says what is missing, and passes |
| `cargo test -p mosaic_compute` | 33 passed, with OpenGL on the same card |
| `cargo test -p mosaic_shader --test cuda_functions -- --ignored --nocapture --test-threads 1` | The tables above |

NVRTC of other versions is on PyPI: `nvidia-cuda-nvrtc`, `nvidia-cuda-nvrtc-cu12` and `nvidia-cuda-nvrtc-cu11`. `LD_LIBRARY_PATH` has to name the folder, because
it looks for a second library there. Not tried: other cards, older drivers, Windows, and `nvcc` of other versions.

## What comes next
- `mosaic_compute` can't run `Kernel::cuda` yet. `tests/common/cuda.rs` has all that is needed to load and start one, with the functions of the driver.
- `local/nvidia-rounds` changes the same places in this crate as this branch. In `translate_for`, `has_own` has to be set wherever a `Lower` is made.

## Questions
None. What I would like somebody to decide is under *For others*.

## For others
- **`float32.sin` in `std/core/math.mos` isn't the nearest number for 10.5 % of all `float32`**: all from 1.43e21 on, for which `quarter_turns` loses
  digits. The sine of 1.0987114376326584e31 is -0.358435929, and it gives -0.3584377. The comment at `float32.sin` promises the nearest for "all but a few
  arguments in a billion". `src/math.rs` in `mosaic_ir` does the same, and so does `mo_wide_turns` in `cuda.txt`, on purpose: whoever corrects one corrects
  all three.
- **`docs/design/gpu.md`, line 45** says that `sin`, `pow` and the like are the graphics card's. With CUDA that isn't so any more for `float32`.
- **Counting rounds costs up to half of a tight loop.** `local/nvidia-rounds` is changing how that is done. `repeat` in `lower/stmt.rs` counts each round by
  itself. Results are the same if an innermost loop takes all of its rounds when it begins: it runs to `last`, which is its end or as far as rounds are left,
  and stops with `TooLong` after that if `last` isn't the end. At `break` and `return` it gives back what it didn't run. A loop around others has to go on
  counting each round, or a `return` in it could come too late for them. I changed texts for CUDA by hand to measure that: loops of 7 to 31 rounds in another
  loop take 0.46 to 0.69 of the time, one long loop that only adds 0.6, the kernel for blurring in `whole.mos` 0.88 to 0.98, and loops of 0 to 3 rounds as
  long as before.
- **A sum that is checked by one comparison**, `(r < a) != (b < 0)`, and `/` and `%` without the ways around Metal's compiler may be faster in the other languages
  as well: `mo_add_int`, `mo_quotient` and `mo_left` in `cuda.txt`. Only measured with CUDA.
- **The language has no fused multiply-add.** All of `-fmad=false` is a price for that: a polynomial takes 1.6 times as long. A function `float32.multiply_add`
  that rounds once is one instruction on these cards and on processors.
- **Constants of `float` are computed with 32 bits** in all languages. With `const big: float = 16777217.0`, `(big - 16777216.0).to_float32()` is 0 in a shader
  and 1 on the processor, and `(1.1 - 0.7).to_float32()` is off by one unit. `known_float` in `lower/expr.rs` computes such constants with 64 bits. I use it for
  the exponent of `float32.pow`. Every sum, product and quotient of constants could ask it too, and that costs nothing when a program runs. Of ten such
  functions that I tried, six gave other bits. `is_exact_with_cuda` doesn't take them for exact.
- The quick ways with pairs of 32 bits in `cuda.txt` would work with Metal too, but where they aren't sure they need 64 bits, which Metal doesn't have.
- **`intrinsics::ON_CARDS` in `mosaic_ir`** has the functions that the optimizer leaves to shaders. With CUDA, `float.asin`,
  `acos`, `atan` and `atan2` are such functions as well: `NATIVE_CUDA` in `lower/call.rs`. If the optimizer puts one of them into a kernel, the kernel computes
  it like `math.mos`, with 32 bits. That isn't wrong, but `asin` takes 9 times as long.
- `small_near_vectors` and `small_near_mixed` in `tests/cases.mos` failed for every language with `MOSAIC_CASES=20000`, because the test measured in units of the
  result. Where `a + b * t` nearly cancels, `float` with 32 bits is off by a unit of `a`. Corrected on this branch in `tests/common/mod.rs` (`size_of_parts`).
