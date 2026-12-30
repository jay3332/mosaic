# Vulkan for `mosaic_gpu`: design A

Read at commit `c7f022a4`. *Measured*: with C programs on the card here (RTX PRO 6000 Blackwell, driver 580.159.04) and on lavapipe 1.3.255; the repository wasn't built. Other paths are in `mosaic_gpu/src`.

**In short.** Fixed shaders are checked in as packed SPIR-V: 8 KB for the interface, 21 KB for 3D. Shaders of programs go through `naga`, in the tools only. A small new crate, `mosaic_vulkan`, owns the one device that painting and kernels share. No method of `Device` changes. OpenGL stays the default: Vulkan takes about 2.5 times as long to start, and almost three times the memory.

## 1 Shaders

The 14 fixed modules (5 for the interface, 9 for 3D) translate from today's GLSL unchanged. Only the lines before them differ (uniform block, bindings, positions as in Metal). *Measured:* both devices accept them all, and those for quads paint a test picture right to the pixel.

| Way | Size: interface, 3D | What it needs |
| --- | --- | --- |
| **Script with `glslang`, `spirv-opt`; result checked in** | 8.0, 20.7 KB | No build dependency. BSD-3 and Apache-2.0, not shipped |
| `naga` in `build.rs` | about 15, 38 KB | First build dependency, about 20 packages; no optimiser; refuses `uniform sampler2D` |
| `glslang` in `build.rs` | as the first | A C++ compiler for every build |
| Our own writer | not known | 2,000 to 2,800 lines, and a parser for the text of `mosaic_shader` |

`ci/spirv.py` writes one file per crate: words as differences from the last id in 1 to 5 bytes, then a small LZ, which 60 lines unpack. (`spirv-opt -Os` alone makes modules larger, because it inlines.) The file starts with a hash of the texts, so a test without tools notices a shader that was changed without the script.

**Shaders of programs.** Only the interpreter makes them today (`mosaic_interp/src/runtime/pixels.rs:129`), and runtime crates may not depend on the compiler (`architecture.md:51`). So `naga` goes into a crate for tools, `mosaic_spirv`, which `mosaic build` can use later. It is MIT or Apache-2.0, in `Cargo.lock` for tests, and brings one new package (`spirv`, Apache-2.0). `Kernel.wgsl` has the bindings that Vulkan wants (`mosaic_shader/src/kernel.rs:393`); `Pixel.glsl` only uses `texelFetch` and gets `texture2D` for `sampler2D`. 40 lines add `NoContraction` and rounding to even, which `naga` never writes. *Measured on the card:* `a*b+c` differs from the processor for 12% of 960,000 random inputs, and for none with `NoContraction`. `a/b` differs for 30% either way, so kernels that divide stay `nearly` (`mosaic_compute/src/lib.rs:151`).

## 2 The loader and the choice

`mosaic_vulkan` opens `libvulkan.so.1` or `vulkan-1.dll` as `window/library.rs:12` opens EGL, and finds some 90 functions as `names.rs:32` does. (`ash` would save 500 lines, but go into every program.) The feature `vulkan` is off by default. With it, the loader is opened if `MOSAIC_RENDERER=vulkan` says so (`mosaic_shell/src/gpu.rs:85`), or if OpenGL found no card. If it fails, OpenGL or pixels follow.

| *Measured* | Device ready | Interface ready, first start | Later starts | Memory (PSS) |
| --- | --- | --- | --- | --- |
| Vulkan | 215–300 ms | 460 ms | 255–300 ms | 142 MB (90 MB with only one driver) |
| OpenGL | 96–106 ms | 510–650 ms | 106–112 ms | 50 MB |

The loader loads all drivers, even lavapipe's LLVM. `Prepared` (`window/mod.rs:118`) hides only the time.

- The device is the first in the loader's order that isn't of type CPU and can draw and compute. If only software is left, `Info.software` says so and windows keep pixels, as today (`gl/mod.rs:673`).
- There is one `VkInstance` per process, never destroyed. NVIDIA's drivers 570 to 610 are reported to crash on Wayland when a second one goes away ([one](https://forums.developer.nvidia.com/t/331981), [two](https://forums.developer.nvidia.com/t/376229)).

## 3 Memory, frames, windows

- **Memory:** blocks of 4 to 64 MB, separate for textures and buffers, so `bufferImageGranularity` doesn't matter. Streams, numbers and staging stay mapped; other vertices go through staging, in order.
- **Frames:** up to three (`renderer.rs:21`), each with a command buffer, a fence and pools. Starting one waits for the third last; else only `read` and resizing wait. Things are freed after their last frame.
- **Barriers:** textures rest in the layout for shaders, which passes and copies restore, so `draw` needs none.
- **Passes:** dynamic rendering. `end` is put off so that passes on one target become one, as in `metal/mod.rs:969`; clearing parts (`renderer.rs:812`) becomes `vkCmdClearAttachments`. Resolving is limited to the area of a pass, so the extra texture of `metal/mod.rs:583` isn't needed.
- **Windows:** painting goes to a kept texture as with Metal (`window/mod.rs:534`), and a blit to the swapchain swaps the channels. The shell paces frames (`window/egl.rs:428`), so showing shouldn't wait: `MAILBOX`, which Wayland always has, else `IMMEDIATE`, else `FIFO`. If no image is free in time, the next frame makes up for it (`window/mod.rs:602`).
- **Resizing and loss:** wait for the queue, then make a swapchain from the old one. The semaphore for showing belongs to the image, not the frame. `DEVICE_LOST`, a lost surface and failed allocations set `is_lost`; the shell tries again up to three times (`mosaic_shell/src/gpu.rs:66`).

## 4 What fits badly in `device.rs`

| Line | Smallest change |
| --- | --- |
| 208, `Shader` has only texts | A field for packed words; `BEHIND` (`renderer.rs:480`), `HOLES`, `TINT` become modules |
| 363, `pipeline` isn't told of depth | None: a second version when needed, as in `metal/pipeline.rs:219` |
| 363, it returns compile errors | Drivers may crash on wrong SPIR-V, so the tools validate it |
| 386, `submit`: the device shows windows | The blocks for Apple in `window/mod.rs:563,591,600` ask the surface; `Gpu::with` (273) asks the context for its device |
| 335, `buffer`, `texture` can't fail | None: the device is lost |
| 139, `Short`: no guaranteed format | None: integers, converted in the shader |
| 305, `uniforms`: 272 bytes | None: a ring with dynamic offsets; push constants may have only 128 |

`PixelShader`, `ShaderTexts` and `mosaic_compute::Shader` also get a field for words. The rest fits.

## 5 Kernels

In `mosaic_compute/src`, `vulkan.rs` implements `Card` (`card.rs:59`) with a queue that doesn't draw where there is one, so that kernels don't hold up painting. Timestamps fill `Answer.time`, which OpenGL leaves empty. `Compute::with_vulkan` takes the device that paints; `Compute::new`, which only fails on Linux and Windows today (`lib.rs:278`), can open one without a window. Kernels need up to 8 storage buffers and only 4 are guaranteed, so some may be refused, as in `opengl.rs:415`.

## 6 Least version

Vulkan 1.1 with `dynamicRendering` (in 1.3, or as an extension), `robustBufferAccess`, and for windows `VK_KHR_swapchain` and the system's surface. On Android, 27% of devices have 1.3 or newer, 89% 1.1 or newer, and 99.5% OpenGL ES 3 (Google, November 2025). Phones need OpenGL ES anyway, and get pixels today (`mosaic_shell/src/gpu.rs:46`).

## 7 Tests

All suites of the three crates run again with Vulkan: here on the card, in CI on lavapipe with windows in Xvfb and sway. `check` returns what the validation layer says (not the loader), also about synchronization, and `Checked` panics on it (`mosaic_gpu/tests/common/checked.rs:89`). One complaint so far: without `HOLES`, nothing reads three outputs of `caster.vert`. It needs two versions.

**Not tried:** SPIR-V from `naga` on a driver, its size in the `mosaic` command, and any window.

## 8 Steps, with lines

1. Script, packed files (also for `tests/device.rs`), unpacking, test of the hash: 260
2. `mosaic_vulkan` with table, structures, device, memory, submissions: 1,200
3. The device without windows, until all suites but `x11`, `programs` and `torture` pass: 1,100
4. Windows, until `x11` and the `gpu` test of `mosaic_shell` pass: 430
5. 3D: 60. Then the feature, choice and fallbacks: 90. Measure size, frames and memory
6. `mosaic_spirv` for the interpreter, until `programs` and `torture` pass: 240
7. Kernels, compared with the interpreter: 450. Then CI and `gpu.md`: 70

About 3,900 lines. They add roughly 50 KB to a program, estimated from this crate's size (`mosaic_gpu/README.md:101`).
