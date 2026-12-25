# Effects, part 7: the newest shaders on Metal, and what effects see on the web

Status: in progress
Updated: 2026-12-25 17:35 UTC
Paths: `crates/mosaic_js/runtime/src/effect.js`, its tests in `mosaic_js/tests`, and this report

## Done
**The shaders of [`nvidia`](nvidia.md) are right on Metal**, so nothing had to be corrected, and no file of the eighth machine has changed. On an Apple M1 Max, at `ac64bed16`:

| | |
| --- | --- |
| `cargo test --release -p mosaic_gpu -p mosaic_3d` | All pass, and none was skipped for lack of a card |
| Random picture 12143, `one_picture` | Right: `functions 12143 (85, 44) after []: None` |
| `torture` with `MOSAIC_RANDOM=20000`, from 0 and from 1,000,000 | 40,000 random pictures and functions pass |
| `same` of `mosaic_3d` with `SCENES=400` | Scenes 0 to 399 pass, with 148 among them. 645 passes in the first line |
| `SEED=3285 SCENES=1` | Fails as on NVIDIA: 0.563 of 255 on average, 4.64 % of the pixels differ. So it isn't a mistake of a driver |
