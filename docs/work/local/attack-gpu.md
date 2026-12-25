# An attack on the crates for graphics cards: `mosaic_gpu`
Status: working
Updated: 2026-12-25 15:34 UTC
Paths: `crates/mosaic_gpu`, and this report

Readers who hadn't written them went through `mosaic_gpu`, `mosaic_3d`, `mosaic_shader` and `mosaic_compute` line by line. This branch has what was found in `mosaic_gpu`: each finding was tried again, and what is confirmed gets a correction with a test.

## Done
Corrected in the code, with tests that nobody has run yet:

| | What was wrong, and who sees it | Correction |
| --- | --- | --- |
| 1 | A path with many edges in a large window is missing, for example a fine grid all over it: its pieces would be higher than a texture | `tiles.rs`, `canvas.rs` |
| 2 | With OpenGL that isn't ES, windows stay black, because the context was current without a window before | `gl/mod.rs`, `choose_buffer` |
| 3 | With OpenGL nobody notices that there was no memory for a texture or a buffer | `gl/mod.rs`, `read_errors` |
| 4 | If the graphics processor is lost in the middle of a picture, the picture counts as right | `window/mod.rs`, `Gpu::enter` |
| 8 | Buffers and distances that were freed stay in the memory | `gl/mod.rs`, `free_buffer`, `free_texture` |
| 9 | NVIDIA's driver may forget textures while the computer sleeps, and only says so if it is asked | `window/egl.rs` |
| 11 | If the shader for blurs is refused, what was in the memory before is shown | `renderer.rs`, `textures` |
| 12 | `Info::max_texture` says 32768 where only 16384 pixels are painted | `gl/mod.rs` |
| 13 | The memory of the largest mask stays forever | `renderer.rs`, `next` |
| 14 | `Gpu::picture` asks for the memory of a picture that is too large to exist | `window/mod.rs` |
| 16 | OpenGL that isn't ES doesn't tell when it was reset | `window/egl.rs` |
| 23 | A window's surface goes away after its context, against its own comment | `window/mod.rs` |

## How it was tested
Not yet.

## What is left
- 5: all layers of a picture have their memory at the same time, without a limit: 50 layers in a window of 3840x2160 take 1.7 GB.
- 6: `Prepared::new` asks EGL for no display at all, and windows for X11 or Wayland. With two drivers on a computer, different ones may answer.
- 7: a mesh with exactly 65,536 vertices has the index 65535, which means something else with Metal and WebGL 2.
- 10, 15 and 17 to 22: small ones.

## Questions
None.

## For others
None yet.
