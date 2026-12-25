# Mistakes in shaders and in lists on the graphics card
Taken over by the Mac, 2026-12-25 18:52 UTC

Status: working
Updated: 2026-12-25 16:13 UTC
Paths: `crates/mosaic_shader`, `crates/mosaic_compute`, one helper in `crates/mosaic_ir/src/intrinsics.rs`, and one line in `crates/mosaic_interp/src/compile/call.rs`

Somebody has read all of `mosaic_shader` and `mosaic_compute` line by line and reported 28 findings. This branch tries to refute each of them, shows those that are true with a test, and corrects them, serious ones first. Nobody used `mosaic_compute` in a program yet, so what is wrong there hasn't reached anybody.

## Done

The numbers are those of the report, in its order. 29 was found on the way.

| | What was wrong, and who sees it | Correction | Test |
| ---: | --- | --- | --- |
| 1 | A function of a program called `pow`, `hypot`, `sin` and so on, with other parameters than the one of the standard library, became the card's. A `pixel` or kernel then had wrong numbers without a word, or the shader was refused. The painter of the interpreter did the same | `ea9d88190`, `c49b8947a` | `small_near_own` and `small_near_own_f32` in `cases.mos`, `pixels_have_the_same_mathematics` |
| 3 | In a browser without WebGPU and WebGL 2, `Compute` looked for a card for ever | `9eb3b630f` | `tests/page.mjs` |
| 4 | When one of two `Compute`s in a page was dropped, the other one lost its card without knowing it: a TypeError, or the list of somebody else. Now a page gives its card to one at a time | `9eb3b630f` | `tests/page.mjs` |
| 9 | Variables, parameters and fields called `gl`, `webgl` or `native` got names that GLSL reserves or that the translation takes for its own, so the shader was refused | `1ca5a0d40` | `reserved_names` |
| 12 | A context of WebGL 2 that was lost while a result was read gave zeros as the result | `faf76423f` | `tests/page.mjs` |
| 13 | Arms of a `match` after one that takes everything were written, although nothing reaches them. NVIDIA's compiler for Vulkan ended the browser's process for graphics with one of these | `f2b3284a0` | `arms_that_nothing_reaches_are_left_out`, `arms_after_all` |
| 14 | An arm whose guard always stops gave `if ()`, which every language refuses, and a `match` without arms ended the compiler | `f2b3284a0` | `guard_that_stops`, `arms_that_nothing_reaches_are_left_out` |
| 15 | The greatest `float32` was infinity in WebGL 2, and WebGPU refused the shader | `dd18e4fa0` | `chosen_greatest_number` |
| 18 | A result for which a page had no memory ended the program with a RangeError | `43556d359` | `tests/page.mjs` |
| 25 | How fast WebGL 2 answers was measured with timers, which browsers let wait, so cards looked slow | `8c56f921b` | `tests/page.mjs` |
| 29 | Work that a card in a browser refused gave its number to the next work, which was forgotten with it | `43556d359` | `tests/page.mjs` |

Written, but not compiled yet: 5, 7, 8, 17, 19, 20, 21, 22, 23, 24 and the documentation of 28.

Corrected already on other branches, so not here:

| | What | Where |
| ---: | --- | --- |
| 2, 6 | WebGL never asked for errors after writing a list, and kept a buffer for stops that it hadn't got | `local/nvidia`, `local/vulkan` |
| 10, 11 | Rounds of known inner loops weren't counted, and counting them could overflow | `local/nvidia-rounds` |

Not true any more: 27, a list that was written for another card was only right for 100 ms. The shared branch has that already.

The commits from `ea9d88190` to `dd18e4fa0` have some lines of `tests/cases.mos` and `tests/check.rs` at a wrong place. Both files are right from `1ca5a0d40` on.

## How it was tested

- `node crates/mosaic_compute/tests/page.mjs`: 7 of 7 right. With the `compute.js` of `dd9724077`, 7 of 7 fail.
- In Chrome on an RTX PRO 6000 Blackwell Max-Q, with the state before: 56 of 60 results of own functions wrong in WebGL 2 and in WebGPU, and 60 of 60 with the greatest `float32` in WebGL 2.
- Nothing in Rust has been compiled yet.

## Questions

None.

## For others

Nothing yet.
