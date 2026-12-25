# An attack on the crates for graphics cards: `mosaic_gpu`
Taken over by the Mac, 2026-12-25 18:23 UTC

Status: ready
Updated: 2026-12-25 18:51 UTC
Paths: `crates/mosaic_gpu`, `crates/mosaic_3d/src/gpu/mod.rs`, `crates/mosaic_3d/tests/same.rs`, `crates/mosaic_shell/src/{gpu,shell}.rs`, `crates/mosaic_shell/src/unix/wayland/mod.rs`, and this report

Readers who hadn't written them went through `mosaic_gpu`, `mosaic_3d`, `mosaic_shader` and `mosaic_compute` line by line. This branch has what was found in `mosaic_gpu` and around it: each finding was tried again first, and what is confirmed gets a correction with a test. The numbers are those of the findings, serious ones first. Nothing was refuted, but one of them has no effect with the drivers that we know (23).

## Done

| | What was wrong, and who sees it | Correction | Test |
| --- | --- | --- | --- |
| 1 | A path with many edges in a large window is missing, for example lines of 2 pixels every 40 pixels all over a window of 1024 by 1024: cut into tiles it would be higher than a texture, and then nobody painted it | `tiles::cut` leaves such masks whole | `a_fine_grid_all_over_a_window`, `many_edges_stay_in_one_piece` |
| 2 | With OpenGL that isn't ES, windows stay black. That is used where a driver has no OpenGL ES 3.0. The context was current without a window before, and then OpenGL paints on nothing, or on the picture that is shown already | `Gl::choose_buffer` | `a_window_without_es` |
| 3 | With OpenGL nobody noticed that there was no memory for a texture or a buffer, so something was missing for as long as the program ran | `Gl::read_errors`: such a device counts as lost, and everything is made again, or painted by software | `without_memory_everything_has_to_be_made_again` |
| 4 | If the graphics processor was lost in the middle of a picture, the picture counted as right | `Gpu::enter` asks again after the work | `the_context_goes_away_at_any_time` |
| 6 | What another thread prepares was for the driver that needs no server. On a computer with two graphics processors, windows may have another one: then the prepared shaders were useless, and if the first one is only software, the program never used the card | `Prepared::new` is told whether windows are those of X11 or of Wayland, and `mosaic_shell` tells it | `what_is_prepared_fits_the_windows` |
| 7 | A mesh of exactly 65,536 vertices got indices of 16 bits. With WebGL 2 the index 65535 always begins a new shape, so the triangles at the last vertex are missing | `mosaic_3d`: 32 bits from 65,536 vertices on | `as_many_vertices_as_16_bits_count` |
| 8 | Buffers and distances that were freed stayed in memory for as long as something else still named them | `Gl::free_buffer`, `Gl::free_texture` | `memory_is_given_back_at_once` |
| 9 | NVIDIA's driver may forget textures while the computer sleeps, and only says so to those who asked for it | `egl.rs`: asks, where the driver knows `EGL_NV_robustness_video_memory_purge` | None: this needs a computer that sleeps |
| 10 | A browser takes the context away and gives it back while the program does nothing. Then the program went on without its textures and shaders | `gl.js` remembers it | `web.cjs` |
| 11 | If a driver refuses the shader for blurs, what was in that memory before was shown | `renderer.rs`: a layer isn't painted then, and what is behind stays as it is | `what_cannot_be_blurred_is_left_out` |
| 12 | `Info::max_texture` said 32768 on cards that have it, but painting ends at 16384, so a picture ended there without a word | `Gl::load` says 16384 | `a_picture_that_is_wider_than_others_can_be` |
| 13 | The memory of the largest mask stayed until the end of the program | `Renderer::next` | `memory_for_a_large_mask_goes_away` |
| 14 | `Gpu::picture` filled the memory of a picture that can't exist, 40 GB for 100,000 by 100,000 pixels, and only then said no | It says so first | `a_picture_that_is_too_large` |
| 16 | OpenGL that isn't ES never told that it was reset, because it was asked with the names of ES | `egl.rs` | A line in `a_window_that_is_resized_early` |
| 17 | Some drivers for Windows give 1, 2, 3 or -1 for functions that they don't have, and those were called | `wgl.rs` | `small_numbers_are_not_functions` |
| 19 | A second `Gpu` for the same canvas made the first one paint wrong things, because each remembers what is bound | `web.rs`: only one at a time | `web.cjs` |
| 21 | In a browser without WebGL 2 the program couldn't even start, because its imports were missing | `gl.js` | `web.cjs` |
| 22 | The documentation said that a window may have distances, which OpenGL doesn't do | `device.rs` | None: only words |
| 23 | The surface of a window went away after its context, against the comment there | The order of the fields of `Window` | None: drivers that we know allow both |
| 24 | Nothing was wrong. A test that the review of `local/nvidia` asked for: nothing old is ever seen, with renderers that have painted in white, black and faint colors before | | `old_things_are_never_seen` |

## How it was tested
The new tests ran with the sources from before (dd9724077) and with the corrected ones, on Linux with `cargo test --profile quick -p mosaic_gpu`: with Mesa 23.2.1 (llvmpipe), and on an RTX PRO 6000 of NVIDIA (driver 580.159.04, EGL without a window, `__EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/10_nvidia.json`). Before, they said:

| | Without the correction |
| --- | --- |
| 1 | The grid is missing: a mean difference of 12 and up to 225 of 255, with Mesa and on the card |
| 2 | Three frames in an X server without a card stay black, and OpenGL reports no error. NVIDIA's driver paints on nothing at all when no window was there first |
| 3 | `Ok(())` after a texture of 16,384 by 16,384 with four floating-point numbers for each pixel, which Mesa refuses. On the card this test says `skipped`, because there may be that much memory |
| 4 | A picture comes out as if it were right although the context went away at its fifth call |
| 7 | A small page with WebGL 2 in Chromium 159: a triangle with the index 65535 is missing with 16 bits and there with 32. The test itself passes with OpenGL and with Metal either way, so without the correction it can only fail in browsers |
| 8 | The process has 258,528 kB before and after 160 MB of vertices are freed. Now it goes from 253,224 to 89,380, and with distances of 144 MB from 370,964 to 230,336. On the card the same calls by hand left 256 MB behind, and nothing with an empty buffer first |
| 10 | `web.cjs` with the old `gl.js` in Chromium 159: "it is not noticed that everything is gone", and the browser writes "drawArraysInstanced: no valid shader program in use" |
| 11 | What was in the memory before is shown, or a hole |
| 12 | On the card, a picture of 32,768 pixels has nothing in its right half |
| 13 | 6,180,704 bytes more than before the large mask |
| 14 | Not tried without the correction, because it would have filled 40 GB |
| 16 | OpenGL 3.3 says 0x8261 (it won't tell about resets) instead of 0x8252 |
| 21 | The same with the old `gl.js`: "LinkError: WebAssembly.instantiate(): Import #0 "mosaic_gl" "glText": function import requires a callable" |
| 24 | With every 50th clearing left out, 3 of 100 pictures have something old in them, and 39 with every third. With all clearings, 2,000 pictures on the card were the same to the last bit |

With the corrections everything passes, on the card and with Mesa: 20 unit tests, `device` (16), `frames` (7), `limits` (25), `pictures` (4), `prepared` (1), `programs` (5), `sessions` (5), `torture` (4), and with Mesa also `x11` (3), in a private `Xvfb`.

**On the Mac**, with the shared branch of 18:20 UTC, an Apple M1 Max and Metal:

| | |
| --- | --- |
| `cargo test --release -p mosaic_gpu -p mosaic_3d --all-features` | All pass. Two are left out, because they ask for a graphics card made of software: `memory_is_given_back_at_once` and `without_memory_everything_has_to_be_made_again`. Both are in `ci/left_out.txt` now |
| `torture` with `MOSAIC_RANDOM=20000` | 20,000 random pictures and functions are right, and nothing old is seen in any of them |
| `same` of `mosaic_3d` with `SCENES=400` | All right |
| Without correction 7 | Its picture is right with Metal, too, so on this Mac it changes nothing |
| `web.cjs` with 1,000 pictures, Chromium without a window | Passed. The browser writes 14 lines such as "object does not belong to this context" at the end, after the context was taken away and given back. Nobody has looked into them |
| `cargo check` of `mosaic_gpu` with its tests, `mosaic_3d` and `mosaic_shell` for Linux and Windows | No errors and no warnings. `x11.rs` and what is only for Wayland and Windows was only compiled again, not run |

## What is left
- **5: the memory for layers has no limit.** All layers of a depth have their place at the same time (`Renderer::plan`, `Sheet::place`), and so do all results of shaders (`Programs::plan`). A layer over the whole of a window of 3840 by 2160 takes 33 MB, so 50 of them on top of each other take 1.7 GB, for as long as they are painted and 120 frames longer. Software needs only one at a time. A test: 60 layers with `Blend::Multiply` of 1000 by 800 through `Checked`, where `seen.most` stays small and the picture is that of software; `thousands_of_layers` and `torture` show the rest. I thought it through and left it out, because it changes how every picture with layers is planned, and that needs more time than this branch had:
  - The layers that are painted on the picture itself, with everything in them, are divided into turns in the order of the picture's batches. A new turn begins when those of the last one have more than about four times the pixels of the picture, so nearly all pictures have one, and nothing changes for them. `sort` lists layers by turn and depth, `plan` begins with empty sheets for each turn, and `finish` paints the layers of a turn, then the picture's batches up to the first one that needs a layer of the next turn.
  - The picture's cuts, and what they blur, belong to the turn in which they are reached. But `Layer::capture` lets a later copy share an earlier cut, and the layers of a turn use the same sheets for their own copies and blurs. So the copies that the batches of a new turn need have to get a cut at its beginning. That is right, because nothing was painted there since the earlier one.
  - Many layers within one layer have the same problem, and turns of the picture don't help them. For these the sheets would have to work like stacks, with the parents below (`Sheet::mark` and `Sheet::reset` can do that), instead of one for even and one for odd depths.
- 15: nobody reads why a shader of a program was refused. `Renderer::refused` says it, and `Graphics::paint` in `mosaic_shell` could tell the program or write it to the errors.
- 18: a browser may give a canvas fewer pixels than were asked for (`drawingBufferWidth`), if it is very large. Nobody asks, so the picture is cut off.
- 20: the list of places of uniforms in `gl.js` only grows, by one entry for each uniform of each program. It hardly matters.
- What is left of 3: `glBufferData` for the shapes of each frame isn't asked about, because a browser has to wait for another process then. If there is no memory for them, OpenGL's rules allow anything, and the next question about the driver's state doesn't say it.
- What could be simpler, and wasn't done: `Canvas::texture`, `Extra::Texture` and `Device::size` are only for 3D views. `Primitive::Lines` isn't used by anything. `Info::float_targets` is only read by one test. The size of a pixel of each `Format` is written down three times. `Canvas::fill_rect` is the same as the trait's own.

Already looked at, without a finding: the 16-bit coordinates of quads, gaps in `Quad`, keys of the caches, the limits of `region`, captures and cuts, `flatten`, the sheets of even and odd depth, new textures with `Load::Keep`, the ends of all loops, the precision of numbers in shaders, the formulas of all blend modes, contexts of OpenGL ES without a surface, `max_samples`, names that are used again, damage and the age of buffers, the order of uploads with Metal, arrays of uniforms, the hidden window with WGL, and the tables of functions.

## Questions
None.

## For others
- `Prepared::new` has a new first argument: whether windows are those of X11 or of Wayland, or `None` where nobody knows. Whoever calls it on another branch gets an error from the compiler.
- 7 is also corrected on `local/attack-3d`, with the same words, so both can be merged in any order. The test is only here.
- 5, the limit for the memory of layers, gets a branch of its own from the Mac: `attack-gpu-2`.
