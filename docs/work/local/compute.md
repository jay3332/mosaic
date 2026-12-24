# Functions on the graphics card
Status: ready
Updated: 2026-12-24 23:25 UTC
Paths: as on the board: the new crate `crates/mosaic_compute`, `crates/mosaic_shader`, `crates/mosaic_gpu` where it is needed, and `Cargo.lock` as a consequence. Outside of them: `crates/mosaic_paint`, `crates/mosaic_3d`, one function in `crates/mosaic_tui`, `.github/workflows/ci.yml`, each named under *For others*

## Done

**Kernels** (`mosaic_compute`, with `Kernel` in `mosaic_shader`, which writes the shaders):

- `compute.over(&kernel, args)` runs a function for every item of lists: on Metal, on OpenGL from 4.3 or ES from 3.1, on WebGPU, and on WebGL 2 by painting into textures. Without any of these, and wherever it is faster, the processor does it with all threads.
- The result is that of the interpreter, or there is an error: `kernel.counts`, or the first item that stops, which the processor computes again to say why. Kernels with floating-point numbers only go to a card after `Kernel::nearly`, see question 1.
- Results stay on the card until somebody reads them, so a second kernel takes them from there.
- Where a kernel runs is measured with its first items, and remembered as a text (`memory`, `remember`). Work is cut into pieces of about 6 ms, so that the screen goes on.
- When the card is lost, lists that were only there are made again, on the card or by the processor. The program doesn't notice.
- A kernel may have 16,777,216 rounds for each item, a pixel 65,536.

**`draw` with `pixel`, and `effect`**:

- `Painter::computed` paints such a function in the middle of other views, with clips, opacity by layers, transforms and the scale of the display. `mosaic_gpu` runs it as a shader; the software renderer computes it in bands, one for each thread. A shader that the driver refuses is computed by the processor. An effect whose shader is refused changes nothing.
- `Pixel::new` takes `OnStop::Magenta` or `OnStop::Clear`. After `Renderer::watch(true)`, `Renderer::stops()` says which functions stopped and with which number, and `Pixel::stop` gives the reason and the place.
- Effects see what is behind them with `behind.at(p)`.

**For `mosaic_3d`**:

- `Canvas::texture(texture, rect, opacity)`.
- Passes that only have distances: `target` in `Pass` and `format` in `PipelineInfo` are options now. The shadows of `mosaic_3d` use it, which saves 4 MB with `MEDIUM`.

**Size**, in bytes, with `opt-level = 3`, thin LTO, `panic = "abort"`, stripped. The program paints something of every kind. "Before" is the shared branch at `2f2b684`:

| Program | macOS arm64, code | WebAssembly | compressed |
| --- | ---: | ---: | ---: |
| Software only, before | 367,860 | 243,502 | 91,631 |
| the same now | 368,564 | 244,105 | 91,881 |
| with a function that paints | 375,604 | 253,791 | 95,553 |
| with kernels | 419,188 | 288,949 | 106,928 |
| With `mosaic_gpu`, before | 493,364 | 437,549 | 164,521 |
| the same now | 498,740 | 439,269 | 165,178 |
| with a function that paints | 513,972 | 460,432 | 173,698 |
| with kernels | 544,308 | 482,577 | 179,822 |

So kernels add 43 to 45 kB of WebAssembly (15 kB compressed) and `web/compute.js` with 22 kB (7 kB compressed), or 46 to 51 kB of code for macOS. A function that paints adds 10 to 21 kB (4 to 9 kB compressed), or 7 to 15 kB for macOS. The shaders themselves aren't counted. **A program with none of it still grows a little**, which the board doesn't want: WebAssembly by 0.6 kB, or 1.7 kB with `mosaic_gpu` (0.3 and 0.7 kB compressed), and code for macOS by 0.7 kB, or 5.4 kB with `mosaic_gpu`. `Painter` has one more function, renderers ask whether there are shaders, and `mosaic_gpu` has `Canvas::texture` and passes without colors. The files for macOS are the same size to within 160 bytes, because they are filled up to whole pages.

**Speed**, provisional: other work ran at the same time, with a load of 17 and more. One kernel with about 1000 rounds for each item, M1 Max, printed by the tests `lists` and `browser` of `mosaic_compute` with `--release`:

| | 400,000 items on the card | The card is chosen from about |
| --- | ---: | ---: |
| Metal | 3 to 6 ms | 10,000 items |
| WebGPU in Chrome | about 5 ms | 1,000 to 3,000 items |
| WebGL 2 in Chrome | 9 ms | not looked at |

## How it was tested

The interpreter is always the reference for kernels and shaders, the software renderer for pictures.

| Part | How |
| --- | --- |
| Kernels | 138 functions with 44,870 runs of which 277 stop, and random functions, on Metal, WebGPU, WebGL 2, OpenGL ES 3.1 (ANGLE with SwiftShader), and in CI OpenGL ES 3.2 and OpenGL 4.6 of Mesa, which computes on the processor. Long lists up to 1.5 million items, chains of kernels, cards lost at any time, the limits of loops. On WebGL not the limit of 16,777,216 rounds: a browser takes the context away after about a second |
| Kernels and painting in one context | `tests/painting.rs`, only on Linux with Mesa, in CI, with both kinds of OpenGL |
| Pixels and effects | 16 scenes with clips, layers, turned, in part, effects on effects, stops and refused shaders. On Metal and WebGL at most 2 of 255 off. They also pass with OpenGL of Mesa in CI. I looked at the pictures |
| Shaders for them | Metal, OpenGL 3.3 and WebGL 2, both directions of rows, every stop with its place |
| `Canvas::texture` | 7 scenes, with a texture that was written and one that was painted on: Metal and WebGL, at most 2 of 255 off |
| Passes without colors | The same distances as with colors, and nothing else is touched: Metal and WebGL. The pictures of `mosaic_3d` are the same as those without a card |
| Metal's own checks | `MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1` for all tests of `mosaic_gpu` and for the pictures of `mosaic_3d` |

On a Mac with an M1 Max, macOS 26.3, the tests of the five crates pass, and `fmt` and `clippy` have nothing to say. In CI, the tests pass on Linux and Windows for `d50380d`. The machine for Windows has no graphics card, so only the way without one ran there.

```sh
cargo test -p mosaic_compute -p mosaic_shader -p mosaic_gpu -p mosaic_paint -p mosaic_3d
cargo test --release -p mosaic_compute --test browser -- --ignored --nocapture --test-threads 1
cargo test -p mosaic_shader --test browser -- --ignored --nocapture --test-threads 1
MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1 cargo test -p mosaic_gpu -p mosaic_3d
```

Mistakes that this found and that are corrected: the shader for 3D materials without a texture had no sampler, which Metal's checks refuse (it was so on the shared branch); remembered costs got smaller each time they were saved.

**A test that expects less now.** Mesa makes `min`, `max` and `clamp` of comparisons in a way that gives NaN if one of both is NaN, where the interpreter gives the other one. GLSL allows it, and the documentation of `mosaic_shader` said that a comparison with NaN can give anything there. The tests knew that only for functions that return `bool`. Now they also leave out these three with NaN, and colors mixed with NaN or infinity, for GLSL and WGSL. With Metal nothing is left out.

**Not tested:** a real graphics card other than this M1 Max; kernels on a graphics card with Windows or Android; phones; Safari and Firefox; a card that the system takes away by itself (the tests only simulate it, except for contexts of browsers); CUDA and HLSL, which stay text.

These fail in the same way on the shared branch without this work: `a_screen_reader` and `services` in `mosaic_rt` and the lints for `mosaic_interp`, all in CI; on the Mac, 10 tests of `ends` in `mosaic_tui`, and one lint for it (`manual_slice_fill`). Tests in `mosaic_js` (`src/css/motion.rs`) don't compile, which this work doesn't touch.

## Questions

1. **How does somebody allow a kernel with `float` to be a little off?** The design has `verify … within 1`, but `Verify` in the IR has no `within`. I propose the field `within: Option<…>`, and that without it such a kernel stays on the processor. Meanwhile it is a choice in Rust: `Kernel::new` or `Kernel::nearly`.
2. **`Layer` for effects** isn't in `std/` or the IR. I propose the type `Layer` that can't be stored, with the intrinsic `layer.at`. Meanwhile `mosaic_shader` takes an opaque type with the name `Layer` and an intrinsic with the name `layer.at`, and its tests put them into the IR by hand.
3. **Logging the first stop in finished programs.** To find it, everything is painted a second time, which is fine while developing. I propose that finished programs look once, at the first picture of each function, or not at all. Meanwhile nobody looks unless `watch(true)` is called.
4. **Long items.** One item with 16,777,216 rounds takes about 0.9 s here. It can't be cut, so the screen stands still, and on slower cards the driver may reset itself. A lower limit for kernels, such as 1,048,576, would avoid that. Meanwhile it is as decided.

## For others

- `architecture.md`, table of crates: `mosaic_compute` | Runs functions for every item of lists, on graphics cards or on the processor | nothing; interp, shader and gpu for its tests
- `Painter` has a new function that every implementation needs: `computed`. In `mosaic_tui`, `Split` passes it on (`src/draw/drawing.rs`).
- `Device` has a new function, `size`. `Pass::target` and `PipelineInfo::format` are options, for which `mosaic_3d` is changed (`src/gpu/mod.rs`, `examples/speed.rs`, one paragraph of its README).
- A shader of a program is compiled when it is first used, on the thread that paints. If that is noticed, it belongs to what `Prepared` does before.
- With OpenGL, kernels use the context of `mosaic_gpu` by `Gpu::make_current` and `Gpu::find`. On Windows it asks for OpenGL 4.3 before 3.3 now, because some drivers give exactly what they are asked for. That only compiles so far: nobody has run it.
- `mosaic_gpu` has new dev-dependencies (`mosaic_base`, `mosaic_check`, `mosaic_interp`, `mosaic_ir`, `mosaic_shader`), for comparing shaders with the interpreter. Programs don't get them.
- CI: `mosaic_compute` is in `PARTS`, and is tested next to `mosaic_gpu` on macOS and with Mesa on Linux. The tests in browsers need Chrome and aren't in CI.
- When the text of shaders in `mosaic_shader` changes: `MOSAIC_BLESS=1 cargo test -p mosaic_gpu --test programs browsers`.
