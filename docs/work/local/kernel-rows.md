# Kernels in a row become one

Status: working
Updated: 2026-12-29 18:39 UTC
Paths: crates/mosaic_ir/src/opt/rows.rs, crates/mosaic_ir/src/{opt,stops}.rs, crates/mosaic_tools/src/build/web.rs

By the eighth machine, on `local/kernel-rows`, from `local/joined`.

Step 2 of [gpu.md](../../design/gpu.md): `b.over(a.over(xs))` is one loop over `b(a(x))` in release.

- `mosaic_ir/src/opt/rows.rs` does it, once, after the first round of the optimizer. The rules are in gpu.md and at the top of the file. Whether a kernel can stop is asked from the prover, with the new `stops::func_can_stop`, only for programs that have kernels in a row.
- `OptOptions::versions`: false for pages, which only run references.
- Tests: two in `mosaic_ir/tests/opt.rs`, and `mosaic_fuzz/corpus/kernels_in_rows.mos`, which all backends run.

Six kernels in a row over 1.7 million `float32`, 200 times, on one core: 0.72 s before, 0.17 s with this. The output is the same.

Checked: all tests of `mosaic_ir`, the golden tests of `mosaic_js` and `mosaic_c`, the corpus, `kernels_on_the_card`, `works_*` of the pages with workers, and the random kernels of `mosaic_c`. Not yet: *Whole* on GitHub.
