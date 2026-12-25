# Everything for graphics cards, on a card of NVIDIA
Status: ready
Updated: 2026-12-25 15:55 UTC
Paths: `crates/mosaic_shader`, `crates/mosaic_compute`, `crates/mosaic_gpu`, `crates/mosaic_3d`, `crates/mosaic_paint`, `ci/share.py`, `bench/machines/linux-xeon-w5-2465x.md`

All tests of the five crates ran on an RTX PRO 6000 Blackwell Max-Q with the driver 580.159.04. What they found is corrected, except for what stands under [What isn't done](#what-isnt-done). **The two worst mistakes were in NVIDIA's compilers.** One ended the process that draws in Chrome, the other gives wrong numbers without a word, and that one is corrected on [`local/nvidia-arms`](#what-goes-on-elsewhere), not here.

Nearly all of this is in the shared branch already, together with `nvidia-negations`, `nvidia-pieces`, `nvidia-dashes` and `nvidia-pictures`. New are only what WebGL 2 does without memory (`7a94a08e7`), and two scenes that are always compared (`c421485b5`).

## Done

**`mosaic_shader`, around mistakes of compilers.** The table of all of them is in its README.
- **Loops in loops ended the driver** (`5e2e4521e`). The compiler for Vulkan ends its process with SIGILL if a loop can end at the last bits of what the loop around it counts, as in `for j in 0..<(i & 3)`. So Chrome lost its process for drawing, and every page with it. Of 1,909 small functions with such loops, 516 did it before and none does now. Five of eleven functions that were measured got 1 to 26 % slower. Constant loops around open ones now count towards the limit of 65,536 rounds.
- **Negated comparisons** (`c7f022a4d`): the compiler for OpenGL turns `!(a < b)` into `a >= b`, which is wrong for NaN. [`nvidia-negations`](nvidia-negations.md) has the form that is used now.

**`mosaic_gpu`**
- **Random picture 12143** (`49a962c97`), which `effects` had on Metal as well: thin bars of strongly blurred glass had wrong colors, by up to 57 of 255 for a bar of 5 px at sigma 30, and they changed while the bar moved. Both passes mirrored what is behind the glass in both directions. The picture was wrong alone too, and it belongs to `random_functions` in `torture`. What this report said before, that it depends on the pictures before it, was wrong.
- **What is kept between frames** (`c38d61007`, `3e4959d79`, `70381df18`, `4d5000bb7`, `dbf00c764`): letters of a frame of which nothing was painted lost their places in the atlas, so that later text could be wrong; pictures that are begun and never finished kept their textures; two windows of different shapes made their textures anew in each frame, 0.65 ms instead of 0.09; and shaders weren't told of a zero whose sign had changed.

**`mosaic_3d`**
- Things as large as a planet get the light of their scene (`ecf3540c4`), and rays meet things without any thickness, which are painted, too (`ee006c8d8`). Random scenes 148 and 645 look wrong without the first of these, so they are always compared now (`c421485b5`).
- Colored glass, things that are seen through themselves, textures in small triangles, and light from right behind look the same on the card and on the processor (`79e1fb368`).
- Something flat got stripes of its own shadow when light fell nearly straight on it, in up to 37.5 % of its pixels (`490fa1e2f`).
- Over 400 random scenes, both painters now differ by 0.052 of 255 on average, and by more than 8 in 0.082 % of the pixels. Of the 123 models of Khronos's `glTF-Sample-Assets`, 118 are painted and five are refused with a reason.

**`mosaic_compute`**
- **Pieces of kernels are short enough for the screen**, and the card itself says how long they took: [its own report](nvidia-pieces.md).
- A kernel that only the card stops is computed by the processor (`bb351b2a2`). After a context of OpenGL is lost, the crate no longer touches buffers of others, and it no longer computes with a list for which the card had no memory (`2e5238028`).
- **In WebGL 2, a list that didn't reach the card for lack of memory counted as being there** (`7a94a08e7`), and later kernels computed with whatever was in its texture. Also, after a kernel had found no memory once, every later one for lists up to that length went to the processor. `tests/memory.mjs` shows both in Node, with a pretended WebGL 2.
- The first choice between card and processor goes by the time that it saves, 25 µs or more (`59d6d306f`).

**For tests**
- `ci/share.py` counts browsers, whose processes hide their environment (`0af67a0c8`), and lets short commands that don't use the card end at once (`80d4704f6`).
- `MOSAIC_CHROME_ARGS` and `MOSAIC_CHROME` let the tests in browsers use a real card (`826ba9640`).
- `one_picture` shows both kinds of random pictures. `SCENES=<count>` and `SEED=<number>` compare more scenes in 3D.

**Numbers** are in the READMEs of the three crates, with all spreads in [`bench/machines`](../../../bench/machines/linux-xeon-w5-2465x.md). At 1920×1080:

| | Card | `mosaic_paint`, or the processor |
| --- | ---: | ---: |
| The same window again | 0.38 ms of the processor and 0.013 of the card | 3.86 ms |
| The effect of `examples/glass.mos` on the whole window | 0.12 ms | 4,013 ms |
| Four scenes in 3D | 0.23 to 1.03 ms | 154 to 651 ms with eight threads |
| Connecting, if the driver has kept the shaders, and if not | 80 and 285 ms | |

## How it was tested
On the card, through `ci/share.py`, with at most 12 threads and a third of the card.

| What | What came out |
| --- | --- |
| **The last state**, `cf76eca02`, with the shared branch `dd9724077` in it: `cargo test --profile quick` of all five crates | All pass, also `same` with scenes 148 and 645, except that three tests of `cuda` stopped in the first of five runs, probably for lack of memory: see [For others](#for-others). `x11` was skipped, because there was no X server |
| The same state: `MOSAIC_RANDOM=20000` with `torture` | 20,000 random pictures, calls and functions pass, in 375 s |
| The same state: `mosaic_compute --test browser` in Chrome on the card | WebGL 2 passes with seeds 1 to 6, through Vulkan and through OpenGL ES, and WebGPU with seeds 1 to 8. So the last `web/compute.js` has run on a real card, which the [report on the pieces](nvidia-pieces.md) still misses |
| The same state: `tests/web.cjs` of `mosaic_gpu` with 1,000 pictures in Chrome on the card | `passed` through Vulkan and through OpenGL ES. Before `nvidia-dashes` it always ended with `failed` |
| `cargo test --release` of `mosaic_gpu` at `b4984ecc6` | All pass. `x11` ran with Mesa's software on a private display |
| 20,000 random pictures, calls and functions from 0 and from 1,000,000, and 10,000 from 7,000,000, at `b4984ecc6`, and 50,000 from 5,000,000 at `a0a99be6b` | Pass. Pictures 9807 and 5023734 are above the limit in one pixel each. 9807 was a mistake of the software painter, which `nvidia-dashes` has corrected since |
| 20,000 random calls in Chrome on the card, through Vulkan and through OpenGL ES | Right |
| `cargo test --release -p mosaic_3d --all-features` with `FILES=20000 SCENES=200` at `490fa1e2f` | All pass. 1,200 further scenes had no mistake before that commit |
| WebGPU in Chrome on the card, before that | Seeds 1 to 12 of `mosaic_shader` pass, and seeds 1, 4, 5, 6, 9, 10, 12 and 13 of `mosaic_compute`. Six of these ended the driver's process before |
| 40 seeds of 4,000 cases for `functions` of `mosaic_compute` with OpenGL | Pass. Seed 60 doesn't, see below |
| Corrections taken out one at a time, by a reviewer who wrote none of them | The 22 tests that belong to them all fail then. `direction` and `unit` of `ecf3540c4` had no test, so scenes 148 and 645 were added: without these two functions, 7.26 and 10.30 % of their pixels differ, instead of 0.00 and 0.05 %. Painting gray glass and flat clear things in one pass only saves time, and no test notices when that is lost |
| The pieces of kernels | Two others read them, without a finding. What was run is in [their report](nvidia-pieces.md) |
| 3,400 more random scenes in 3D, by the same reviewer | 12 are above the limits of the test. In 11 of them it is noise, and 3285 is a mistake, see below |
| `node crates/mosaic_compute/tests/memory.mjs` | Passes. With the old script it fails, and also with each half of the correction alone |
| GitHub, `try.yml`: the five crates at `5ce81e415`, which has the same code as the last state (51804563800) | Everything compiles, tests that need no card pass, and so do formatting and clippy. It has no driver for OpenGL, so all tests that need one were skipped |
| GitHub, `try.yml`: `mosaic_interp` and `mosaic_scene` on arm64 at `c421485b5`, before the shared branch came in (51803944272) | All 837 tests pass |
| clippy for macOS, Windows and WebAssembly | Clean for `mosaic_gpu` before `4d5000bb7`, not repeated after it |

## What isn't done
1. **Metal has never run with these changes.** `blur.frag`, `shade.glsl`, `shadow.glsl`, `scene.vert` and `scene.frag` have changed, and Apple's compiler hasn't seen them. On a Mac: `cargo test --release -p mosaic_gpu -p mosaic_3d`, and `MOSAIC_FIRST=12143 cargo test --release -p mosaic_gpu --test torture one_picture -- --ignored --nocapture`.
2. **`functions` of `mosaic_compute` with `MOSAIC_SEED=60 MOSAIC_CASES=4000`** says that `small_color_aurora` is wrong. Both colors have alpha 0, so nobody can see a difference: the sine of numbers up to about 1e-7 is 0 on this card. The judge in `mosaic_shader/tests/common/mod.rs`, `off`, should let two colors without alpha be the same.
3. **Rays miss what a group makes flat, if something in it is turned**: 398 of 400 for a turned ball in a turned group with the scale (1, 1, 0). Rounding leaves a tiny determinant there instead of 0, and `hit_at` in `scene.rs:519` only knows 0. For `local/attack-3d`.
4. **Colored glass of one mesh in front of itself**: the light of a face farther away doesn't get the color of the nearer one, only on cards. It needs a mask for color channels in `Mix` of `mosaic_gpu`. To see it: `SEED=547 SCENES=1`, also 397 and 1706.
5. **The first frame of an effect takes 2.2 to 3.3 s** if the driver hasn't kept its shaders, on the thread that paints. A window should show something else meanwhile. Kernels are compiled on the thread that asks as well, 7 to 31 ms.
6. **Thin bars of strongly blurred glass** are off from a true gaussian in both painters, as a model says: by up to 51 of 255 for 5 px at sigma 60. Both would have to change together, from `blur.rs:93` of `mosaic_paint` on.
7. With Mesa's softpipe, `shapes_in_space`, `resolving_a_part` and `all_sizes` fail, and the last one did before these changes too. llvmpipe passes.
8. **Random scene 3285** has other colors on the card than on the processor on a part of each ring, by up to 46 of 255. None of these corrections causes it, and the reason isn't known. To see it: `SEED=3285 SCENES=1`. For `local/attack-3d`.
9. `speed` of `mosaic_3d` once didn't end within 20 minutes. It never happened again, and nobody knows why.
10. The painter for the processor has no AVX-512. A trial was 1.8 to 3 times as fast for scaled pictures and large blurs, equal for a whole app, and 29 KB larger. So it isn't in.
11. `torture` allows two levels for rounding, so it can't notice something old that is hardly visible. A test without any tolerance is written, for `local/attack-gpu`.
12. `ci/share.py:206` says that the card wasn't used also when `nvidia-smi` couldn't tell. For `local/nvidia-2`.

## What goes on elsewhere
| Branch | What |
| --- | --- |
| `local/nvidia-arms` | Wrong numbers after a short `if` with NVIDIA's compiler for Vulkan, so in WebGPU as well |
| `local/nvidia-choice` | When kernels go to the card: short lists that never come back from it, the first run that isn't counted, emulated cards |
| `local/nvidia-rounds` | Rounds of loops in loops, and what the board asked for after `nvidia-negations` |
| `local/nvidia-lists` | Copies of lists that Mesa's compiler takes for the original |
| `local/nvidia-2` | What is left of dashed borders: dotted ones of 1 px with some lengths, and with `scale:` 0.9, 1.1 and 1.2 |
| `local/attack-gpu`, `local/attack-3d`, `local/attack-shader` | All four crates, read line by line by people who wrote none of it |

## Questions
None.

## For others
- **`mosaic_shell`** changes every window to the card as soon as that is ready (`src/gpu.rs:202`). By these numbers, a window without effects, 3D and blurs gains nothing from it, and pays 35 to 100 MB of memory, 53 to 125 MB of the card, and 0.1 to 0.5 s of another thread. What it should do instead is in the README of `mosaic_gpu`, under "Card or processor".
- **Whoever writes shaders by hand**: no `!(a < b)` and no `!(a != b)` for OpenGL, `(a < b) == false` is right. NVIDIA's compiler for Vulkan also ends its process on `for (i < unknown) sum += i`, and on loops in loops that end at a masked number.
- **`.github/workflows/try.yml:53`** should install `libegl1 libgl1-mesa-dri` as well, as `ci.yml:62` does. Without them, all tests of `mosaic_gpu` and `mosaic_compute` that need OpenGL are skipped there, and the run is green all the same.
- **`cuda` of `mosaic_shader`, for `local/cuda`**: its nine tests run at once, and `on_large_stack` in `mosaic_check/src/look.rs:188` gives threads stacks of 256 MB. With 4 GB for one program, three of them once stopped with a panic in that line, whose message wasn't kept, and four more runs passed. With 2 GB, four stop there with `starting a thread: Resource temporarily unavailable`, and with `--test-threads 2` all nine pass. So fewer at once would do.
- Several crates have an example called `speed`, and two have one called `web`. Cargo warns when they are built in one command, and says that this may become an error.
