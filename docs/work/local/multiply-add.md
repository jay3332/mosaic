# A product and a sum, rounded once
Status: working
Updated: 2026-12-25 15:53 UTC
Paths: `std/core/math.mos`, `crates/mosaic_ir/src/intrinsics.rs` and `opt/intrinsic.rs`, `crates/mosaic_interp/src/intrinsics/numbers.rs` and `tests/library`, `crates/mosaic_c` (one line in `num.h`, so `MOS_INTERFACE` is 20), `crates/mosaic_shader`

`a.multiply_add(b, c)` for `float` and `float32`, as the board decided. The branch begins from `local/cuda-numbers`, so that one is joined first.

## Done
- `std/core/math.mos` has it with `+ - *` alone, so JavaScript, WebAssembly and what is computed while compiling need nothing else. Most sums take 40 steps. Those
  with parts above 1e290 or products below 1e-270 are brought near 1 first, and results below 2.2e-308 are rounded where these numbers stop.
- Programs in C call `fma` and `fmaf`: `intrinsics::leave_to_machine` takes the bodies away before the optimizer runs. Not with MinGW, whose `fma` rounds
  twice (its bug 848, which Rust's tests name), and not for WebAssembly, which has no instruction for it. Kernels in the interpreter use `mul_add` of Rust, as they do for `sin`.
- Metal and CUDA have an instruction that rounds once. GLSL, WGSL and HLSL leave open how often theirs does, so `library.txt` computes it with whole numbers there.
- `is_exact_with_cuda` knows `float32.multiply_add`. Chapter 4 and `docs/design/gpu.md` say what it is.

## How it was tested
Before it was written in Mosaic, in C against the instruction of the processor (AMD, through `fma` and `fmaf` of the GNU C library 2.35), with random numbers of all sizes,
sums of which almost nothing is left, very small and very large results, zeros, infinities and NaN:

| What | Tried | Wrong |
| --- | --- | --- |
| The one with `+ - *` for 64 bits, a third of them far from 1 | 240,000,000 | 0 |
| The one for 32 bits | 240,000,000 | 0 |
| The one with whole numbers for shaders | 403,000,000 | 0 |

Without the correction for sums in the middle, 1,170 of 20,000,000 are wrong, so these cases are among them. The functions in `math.mos`, under other names, give the
same for 6,000 of these cases, with the `mosaic` of the shared branch.

Not yet: a build of the crates, JavaScript, C, a card, and what it costs.

## What comes next
- `Try` on GitHub, then times: a polynomial with CUDA (1.6 times as long without `fma` was measured for `cuda`), and the version with whole numbers in GLSL.
- `Lanes<float32>` has no `multiply_add` yet.
