# Numbers below 2^-126 on graphics cards
Status: ready
Updated: 2026-12-28 08:05 UTC
Paths: crates/mosaic_compute, crates/mosaic_shader, crates/mosaic_spirv

From `local/green`, by the eighth machine. Join `green` first.

## Done

- `docs/work/unfinished/joins.patch` is taken in. It applied without a conflict.
- **`edges_do_the_same`** passes with Mesa 26.2.4, with DXC from the Vulkan SDK 1.4.370.0. The tests ask each driver whether it keeps numbers below 2^-126, and expect 0 where it doesn't. HLSL needed nothing of its own.

## How it was tested

All tests of `mosaic_shader`, `mosaic_spirv` and `mosaic_compute` (with `vulkan`), and clippy. `hlsl` of `mosaic_compute`: with Mesa 26.2.4 all 7 tests pass.

**On an NVIDIA card (driver 580.159.04) 3 of the 7 fail: `edges_do_the_same`, `functions_do_the_same_as_in_the_interpreter` and `kernels_do_the_same`.** 13 functions differ:

- Twelve are those of `nvidia-products.md` and of the short branches before it: products and conditions that NVIDIA's compiler for Vulkan loses. The text for WebGPU has a cure for them, and the text for HLSL has none. HLSL gets to Vulkan only in these tests; programs use it with Direct3D, whose compiler nobody could ask here.
- `small_steps` gives -0 in place of 0 for some sizes.

GitHub has no such card, so these don't show there.

## Questions

None.

## For others

Whoever has Windows with an NVIDIA card: does Direct3D lose the same products? The functions `square_and_added` to `products_of_products` in `crates/mosaic_shader/tests/cases.mos` show it.
