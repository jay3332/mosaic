# Kernels through CUDA
Status: working
Updated: 2026-12-25 08:33 UTC
Paths: `crates/mosaic_shader` for the text of CUDA, `crates/mosaic_compute`

## Done
- **The text that `mosaic_shader` writes for CUDA has run on a card, and gives the same bits as the interpreter.** `crates/mosaic_shader/tests/cuda.rs`
  compiles it with NVRTC and with `nvcc`, runs it, and compares: every function of `cases.mos` with random arguments, random functions, and whole kernels.
  Without a card or a compiler it says what is missing and passes.
- **The edges.** `edges_do_the_same` gives every function all pairs of 64 integers or 114 floating-point numbers where something ends: NaN with
  different bits, zeros with both signs, numbers near zero, infinity, 2³¹ and its neighbors, the smallest `int`. Everything that `+ - * / %`, `sqrt`, shifts,
  comparisons and conversions give is right to the last bit, also near zero. No other language promises that.
- **`Kernel::cuda`** has a whole kernel, like `Kernel::metal`. It didn't exist.
- **Corrected: lists that every item can read (`Type::Buffer`) couldn't be compiled for CUDA.** The text read `run.mo_w0`, which only Metal's `mo_Run` had.
- **`CUDA_OPTIONS`** are the four options that a compiler needs: `-fmad=false`, `-ftz=false`, `-prec-div=true`, `-prec-sqrt=true`.
  `every_option_is_needed` shows for each what goes wrong otherwise. NVRTC refuses an option that is given twice.
- **Without a card**, `tests/processor.rs` compiles the same kernels as C++ and runs them on the processor, also with the edges.

## How it was tested
On the card in [`machine-8.md`](machine-8.md), with CUDA 12.8 and the driver 580.159.04 (CUDA 13.0). NVRTC makes PTX for `compute_52`, which is what it does if
nobody says anything, and `nvcc` for `compute_120`, which is this card.

| What | What came out |
| --- | --- |
| `cargo test -p mosaic_shader --test cuda` | 6 passed. With each compiler: 60,800 runs with random arguments, 370,104 at the edges, 24,000 of random functions, 64,132 and 6,786 of whole kernels |
| The same with `MOSAIC_CASES=20000 MOSAIC_SEED=77`, only `functions_do_the_same_as_in_the_interpreter` | Passes: 3,040,000 runs with each compiler |
| `cargo test -p mosaic_shader --test processor` | 3 passed, without a card |
| Warnings | `declared but never referenced` (177), `set but never used` (550) and `pointless comparison of unsigned integer with zero` (186), because functions may have such things. Nothing else; the test fails if there is |

## Questions
None yet.

## For others
- `small_near_vectors` and `small_near_mixed` in `tests/cases.mos` fail for every language with `MOSAIC_CASES=20000`, because the test measured in units of the result.
  Where `a + b * t` nearly cancels, `float` with 32 bits is off by a unit of `a`. Corrected on this branch in `tests/common/mod.rs` (`size_of_parts`).
