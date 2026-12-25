# Mistakes in shaders and in lists on the graphics card
Taken over by the Mac, 2026-12-25 18:52 UTC

Status: ready
Updated: 2026-12-25 19:51 UTC
Paths: `crates/mosaic_shader`, `crates/mosaic_compute`, one helper in `crates/mosaic_ir/src/intrinsics.rs`, one line in `crates/mosaic_interp/src/compile/call.rs`, and two in `crates/mosaic_shader/tests/processor.rs`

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

These are what was numbered 5, 7, 8, 17 and 19 to 24. The machine that wrote them never compiled them, and they are here in the order of the commits:

| What was wrong, and who sees it | Correction | Test |
| --- | --- | --- |
| If the items of a list take much longer than those of the one before, the program waited for far too many of them at once | `c4465c3d5`, changed by the Mac: see below | `the_processor_is_never_busy_for_long`, `expensive_lists_are_cut_into_smaller_pieces` |
| Kernels without a shader shared what was measured of any of them | `6fb3eae5f` | `kernels_without_a_shader_have_their_own_costs` |
| A list or a job of another `Compute` gave wrong numbers, and waiting for a result a second time never ended | `12f71f4e3` | `lists_and_jobs_stay_with_their_compute`, `a_job_gives_its_result_once` |
| What was measured with one card was kept for another one after a loss | `c61da9210` | `costs_belong_to_the_card_that_showed_them` |
| A kernel that a card refuses got room for its result first, each time | `eefb13d88` | `a_kernel_that_was_refused_needs_no_room` |
| The program ended if the system gave it no more threads | `9f30084ac` | `without_more_threads_one_does_everything` |
| With OpenGL, errors of others counted as those of a kernel | `6a35ac8b8` | `errors_of_others`, only with EGL |

**Changed on the Mac:**
- The shared branch measures in another way since `nvidia-choice`: nothing is known after one measurement. The first item of a list and a few more now come before its pieces there, too. A call ends after 6 ms and one item, even if the kernel hasn't been measured twice.
- A piece was only made smaller if its items took more than twice as long as was known. Up to that, a call took 11 ms instead of 6. Now it always follows them.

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

On an Apple M1 Max, with the shared branch of 18:50 UTC:

| | |
| --- | --- |
| `mosaic_compute`, tests of the crate itself | 56 of 57 pass |
| `mosaic_compute`: `lists`, `page`, `whole`, `hlsl` | All pass, with Metal |
| `mosaic_compute`: `functions`, `mosaic_shader`: `metal` and `opengl` (Apple's OpenGL) | 10 of 13 pass, and in each file the only function that is wrong is `constant_part` |
| `mosaic_shader`: the crate itself, `check`, `validate` | All pass |
| `mosaic_shader`: `processor`, which runs HLSL and CUDA as C++ | 4 of 7 pass |
| `mosaic_ir`, and `pixels` of `mosaic_interp` | All pass |
| `cargo check -p mosaic_compute` for Linux, Windows and WebAssembly | No errors and no warnings |

What fails is under *For others*. `errors_of_others` needs EGL and didn't run here.

## Questions

None.

## For others

These are red here, and not because of this branch:

- `a_card_that_does_many_items_at_once_gets_many` in `mosaic_compute` is red on the shared branch too, with the same numbers (GitHub, run 51832010467, *Vulkan*): a card without a clock gets 128 of 200,000 items, and the rest stays on the processor. For whoever has `nvidia-choice`.
- `constant_part` in `cases.mos`, with Metal, OpenGL and HLSL: `float(part) - 0.1` gives 0 and not 1.49e-9. The last commit of `multiply-add` is about this, which comes next.
- `rounds_far_beyond` in `kernels_for_cuda_do_the_same` and `kernels_in_hlsl_do_the_same`: the translation stops at another place than the interpreter, or doesn't stop. The same function is wrong in that run on GitHub. For whoever has `nvidia-rounds`.
- `kernels_in_hlsl_do_the_same` didn't even compile on a Mac, where C++ has `trunc` and `floor` outside of `std`. That is corrected here, in the test alone.
