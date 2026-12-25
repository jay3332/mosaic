# A product and a sum, rounded once
Taken over by the Mac, 2026-12-25 20:08 UTC

Status: handed over
Updated: 2026-12-25 21:39 UTC
Paths: `std/core/math.mos`, `crates/mosaic_ir/src/intrinsics.rs` and `opt/intrinsic.rs`, `crates/mosaic_interp/src/intrinsics/numbers.rs` and `tests/library`, `crates/mosaic_c` (one line in `num.h`, so `MOS_INTERFACE` is 20), `crates/mosaic_shader`

`a.multiply_add(b, c)` for `float` and `float32`, as the board decided. The branch begins from `local/cuda-numbers`, so that one is joined first.

## Done
- `std/core/math.mos` has it with `+ - *` alone, so JavaScript, WebAssembly and what is computed while compiling need nothing else. Most sums take 40 steps. Those
  with parts above 1e290 or products below 1e-270 are brought near 1 first, and results below 2.2e-308 are rounded where these numbers stop.
- Programs in C call `fma` and `fmaf`: `intrinsics::leave_to_machine` takes the bodies away before the optimizer runs. Not with MinGW, whose `fma` rounds
  twice (its bug 848, which Rust's tests name), and not for WebAssembly, which has no instruction for it. Kernels in the interpreter use `mul_add` of Rust, as they do for `sin`.
- Metal and CUDA have an instruction that rounds once. GLSL, WGSL and HLSL leave open how often theirs does, so `library.txt` computes that of `float32` with whole
  numbers there. For a `float` it is `a * b + c` in these three: it has 32 bits in shaders and other digits than on the processor anyway.
- `is_exact_with_cuda` knows `float32.multiply_add`. Chapter 4 and `docs/design/gpu.md` say what it is.
- `intrinsics::ON_CARDS` also names `float.asin`, `acos`, `atan` and `atan2`, which only CUDA has from the card. In release builds the optimizer put their bodies into
  kernels, which gives other last digits and takes 9 times as long for `asin`. The test in `lower/call.rs` compares both lists now.

- **Corrected on the Mac**, where all of it was compiled for the first time: a loop over functions that didn't compile; a private function `nearest` in `math.mos`, which now is `nearest_to_three`, because tests found it instead of their
  kernel; the end of a test that the merge lost. The case `small_near_fused` may be off by units of the numbers that it adds, because `float` is `a * b + c` there.
- **Constants of refined types are known in shaders again** (`known_float` in `lower/expr.rs`). Their value stands in a conversion since a change of somebody else, so shaders computed with 32 bits. This was `constant_part`, which is red on the shared
  branch with Metal, OpenGL and HLSL.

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

On an RTX PRO 6000 Blackwell (driver 580.159.04, NVRTC 12.8): the one with whole numbers gives the bits of the card's own `fmaf` for 5,368,709,120 random cases of
five kinds.

What it costs, the smallest of five times under limits, for one `multiply_add`:

| Where | `a * b + c` | `multiply_add` |
| --- | --- | --- |
| CUDA, a polynomial of `float32` | 21,000 billion a second | 40,000 billion a second, with `fmaf` |
| The same card with whole numbers, as for `float32` in GLSL, WGSL and HLSL (measured with CUDA) | 21,000 billion a second | 360 billion a second |
| JavaScript (node 20), `float` | 3 ns | 50 ns; 400 ns for parts above 1e290 or products below 1e-270 |
| JavaScript, `float32` | 10 ns | 19 ns |

Both functions add 1.6 kB to a page that uses them.

On an Apple M1 Max, with the shared branch of 20:20 UTC, in the `dev` profile:

| | |
| --- | --- |
| `mosaic_shader`: Metal 5 of 5, Apple's OpenGL 4 of 4, the crate itself 17, `check` 15, `validate` 4 | All pass |
| `mosaic_shader`: `processor`, which runs HLSL and CUDA as C++ | 5 of 7 pass, see *For others* |
| `mosaic_compute`: the crate itself 50, `functions` 4, `lists` 10, `whole` 2 | All pass |
| `mosaic_interp`: `library` 52, `pixels` 6 | All pass |
| `mosaic_ir` | All pass |
| `mosaic_js`: `library` 17 | All pass |
| `mosaic_c`: `functions_of_the_library`, C against the interpreter, and 6,000 calls of `multiply_add` alone | The same. This C has the body from `math.mos` |

**Not tested: `fma` in C.** Programs that are built as a whole call it (`improved` in `whole/mod.rs`, `mos_fma` in `num.h`), and `functions_of_the_library` doesn't. Two tries to let it use `leave_to_machine` compared 0 functions, so they say
nothing. Also not run: the rest of `mosaic_c`, the runtime with interface 20, Vulkan, WGSL in a browser, and WebAssembly.

## For others

- `rounds_far_beyond` in `kernels_for_cuda_do_the_same` is red without this branch too. `kernels_in_hlsl_do_the_same` doesn't compile on a Mac, which `attack-shader` corrects.
- One line of `numbers.mos` is that of `cadbb9e79`: without it, the file doesn't compile on the shared branch, and none of its tests runs.
- `MOS_INTERFACE` is 20, as the board says for whoever comes after `moments-2`.

## What comes next
- First `fma` in C: a program in `crates/mosaic_c/tests/programs` or `tests/whole` that prints the sums of `numbers.mos`, "a product and a sum that are rounded once", built as a whole. Then `mosaic_c` and `mosaic_rt` once, because of the new
  interface number, and Vulkan on GitHub. If these pass, the branch is ready: nothing else is known to be missing.
- `Lanes<float32>` has no `multiply_add` yet.
