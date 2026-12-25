# Everything for graphics cards, on a card of NVIDIA
Status: working
Updated: 2026-12-25 06:45 UTC
Paths: `crates/mosaic_shader`, `crates/mosaic_compute`, `crates/mosaic_gpu`, `crates/mosaic_3d`, `crates/mosaic_paint`

Paused for a short time. Everything that is written is on this branch, and nothing is running.

## Done
- Took in `local/effects` (`ba11bdf5`). One conflict, in the imports of `mosaic_interp/src/intrinsics/tests/drawing.rs`; both sides are kept.
- **Negated comparisons were wrong on this card.** The compiler for OpenGL in the driver 580.159.04 turns `!(a < b)` into `a >= b`, although neither is true for NaN, and computes `!(a != b)` with 16 bits, so that 1000.1 is equal to 1000.2. Of 8,400 random conditions, `!x` was wrong in 24 %. `(x == false)` was right in all of them, so shaders and kernels say that now (`mosaic_shader/src/lower/ops.rs`, `not`). Nine new functions in `cases.mos` watch it: without the correction, 8 functions are wrong.
- **A kernel that only the card stops** is computed by the processor, isn't sent to the card again, and the report says so (`Compute::report`). `Error::Stopped` has no `place` any more.
- Two tests asked for more than a card promises. `textures` takes either neighbour where a value lies between two, and the pictures of `programs` have no edges exactly on the centers of pixels any more.
- **`ci/share.py` counts browsers.** Processes of Chrome write over their environment, by which it knew its programs, so they weren't counted. It now also takes everything that has the same session or parents. About ten short runs of browsers here were before that, and weren't limited.
- Tests in browsers can use the card: `MOSAIC_CHROME_ARGS` has arguments for Chrome, and `MOSAIC_CHROME` also works in `mosaic_gpu/tests/web.cjs`.

## How it was tested
On the card in [`machine-8.md`](machine-8.md), through `ci/share.py`.

| What | What came out |
| --- | --- |
| The limiter with a program for CUDA, 25 s | It is seen and paused: 22.8 % of the card, at most 26.6 % in 30 s |
| The limiter with a page for WebGPU, 26 s | The same: 17.8 %, at most 23.3 % |
| `cargo test` of the five crates, before the corrections | On the card. Wrong: `functions` and `painting` of `mosaic_compute`, `textures` and `pictures_match` of `mosaic_gpu`. All of `mosaic_3d` and `mosaic_paint` passes |
| `cargo test` of `mosaic_shader`, `mosaic_compute`, `mosaic_gpu`, after them | All pass. Only `x11` is left out, since there is no X server |
| `functions` of `mosaic_compute`, seeds 2 to 6 with 1,000 arguments each | All pass |
| `pictures`, `torture`, `limits` of `mosaic_gpu` with 20,000 random pictures, `--release` | One picture is wrong, see below |
| WebGL 2 on the card, `browser` of `mosaic_shader` and `mosaic_compute` | Passes |
| WebGPU on the card, `functions_do_the_same_as_in_the_interpreter` of `mosaic_shader` | Passes |
| WebGPU on the card, random functions, seeds 1 to 4 | 2 and 3 pass, 1 and 4 don't, see below |

**What fails**
1. **Two random functions end the process that draws in Chrome** when they become a pipeline for WebGPU: `small_random25` of seed 1 and `small_random37` of seed 4. Everything after them fails too. It isn't Chrome: the same WGSL, made into SPIR-V by `naga` and given to Vulkan by a small program, ends that program at once as well, with SIGILL. So it is the compiler for Vulkan in the driver. Which part of the functions does it isn't known yet. `browser` of `mosaic_compute` fails at a function of the same name, probably for the same reason.
   To see it: `MOSAIC_SEED=1 MOSAIC_CHROME_ARGS="--ignore-gpu-blocklist --enable-features=Vulkan --disable-vulkan-surface --disable-gpu-compositing --use-angle=vulkan" cargo test --release -p mosaic_shader --test browser random -- --ignored --nocapture`. Without the two arguments that disable something, Chrome here takes software for WebGPU without a word.
2. **Random picture 12143 is wrong in the long run** (`MOSAIC_RANDOM=20000`, a strong `backdrop_blur`; the report on `effects` has the same on Metal). Alone it is right (`MOSAIC_FIRST=12143`, `one_picture`), so it depends on what was painted before it.

**Nobody has tried yet**
- The tests of `mosaic_interp` after the conflict above; the file wasn't even compiled.
- Clippy after its one complaint, in `mosaic_gpu/src/map.rs`, was corrected, and clippy for `mosaic_3d` and `mosaic_paint`.
- `mosaic_gpu/tests/web.cjs` with its new variables.
- `!plain` and `!glass` in `mosaic_3d/src/gpu/shade.glsl`: whether they are comparisons that the driver turns around.
- Which of the ways for AVX-512 the software painter took.
- All numbers for the READMEs.

## How to go on
1. Take in the shared branch. `28728d8d` has a newer `effects`, so there may be conflicts in these crates.
2. Make the two functions smaller until it is clear what the compiler can't do, and write that differently in `mosaic_shader`.
3. Picture 12143: find the shortest run of pictures before it with which it is wrong.
4. What nobody has tried, then the numbers, the READMEs, and somebody who didn't write it reads it all. Then `ready`.

## Questions
None.

## For others
- Whoever writes shaders by hand: no `!(a < b)` and no `!(a != b)` for OpenGL. `(a < b) == false` is right.
