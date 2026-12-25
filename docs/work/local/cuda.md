# Kernels through CUDA
Status: working
Updated: 2026-12-25 07:23 UTC
Paths: `crates/mosaic_compute`, `crates/mosaic_shader` for the text of CUDA

## Done
- **The text that `mosaic_shader` writes for CUDA has run on a card.** `crates/mosaic_shader/tests/cuda.rs` compiles every function of `cases.mos` and random ones with NVRTC and with `nvcc`, runs them on the card, and compares with the interpreter. Without a card or a compiler it says what is missing and passes.

## How it was tested
On the card in [`machine-8.md`](machine-8.md), with CUDA 12.8 and the driver 580.159.04 (CUDA 13.0).

| What | What came out |
| --- | --- |
| `cargo test -p mosaic_shader --test cuda -- --nocapture`, `-fmad=false` | Passes with both compilers: 60,800 runs, of which 10,337 stop where and why the interpreter does, and 24,000 runs of random functions |

## Questions
None yet.

## For others
Nothing yet.
