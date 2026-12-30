# A device for Vulkan, design B: from the smallest thing up

Lines are those of `0af67a0c`. "Tried" means a prototype in C (`vb/`, 237 dense lines) that repeats most of `mosaic_gpu/tests/device.rs` on this card (driver 580.159.04) and on lavapipe 1.3.255. All its pictures were right. Validation layer 1.4.313 with checks of synchronisation: no error, one warning.

## Decisions

**Cost first.** Hello world has 1,455 kB with `gpu` (`mosaic_rt/README.md:64-73`) of 1,500 (`architecture.md:91`), so 45 kB are left. Hence a Cargo feature `vulkan` that nothing turns on, `MOSAIC_RENDERER=vulkan` beside the others (`mosaic_shell/src/gpu.rs:82-92`), and OpenGL stays the default. Measured:

| | OpenGL (EGL) | Vulkan |
|---|---|---|
| opening it, not the first time | 57 ms | 130 to 160 ms |
| memory of its own / resident | 9 / 47 MB | 31 / 148 MB; 21 / 94 MB if only NVIDIA's driver is loaded |
| shader for quads, first time / later | not measured | 100 ms / 0.3 ms, from the driver's own cache |
| code (gcc -Os) | | 12.7 kB, with windows 16.4 kB; Rust will need more |
| shaders in 2D / also 3D | | 13.6 kB / 32.5 kB more, only with scenes |

**Fixed shaders.** A script runs glslang and spirv-opt, and the result is committed. `build.rs` can't do it: users build the library from source (`mosaic_c/src/whole/library.rs:26-30`) and would need the tools. A test compares a hash of the GLSL. Nothing of the tools gets into programs (glslang: BSD-3 and similar, SPIRV-Tools: Apache-2.0).
- The GLSL stays. A third prelude declares `{ vec4 target; vec4 u[16]; }` at binding 0 and `t0` to `t4` at 1 to 5. The target is Vulkan 1.1, so phones could use the same files.
- `BEHIND`, `HOLES` and `TINT` (`renderer.rs:44-46`, `mosaic_3d/src/gpu/mod.rs:54-55`) become specialization constant 0. That saves a second `quad.frag` and two more `scene.frag`.
- `spirv-opt -Os` makes `quad.frag` larger (44 kB instead of 17): it inlines everything. The list of passes in `vb/shaders.py` doesn't. Words are stored with variable length: 29.8 kB become 13.6.

**`pixel` functions and kernels.** `naga`, which tests use already (`mosaic_shader/Cargo.toml:18`), as an optional dependency of `mosaic_shader`: in the compiler, not in programs, not in the playground. MIT or Apache-2.0. Tried with naga 27.0.3 inside a ready-made wgpu-native: the five functions of `mosaic_gpu/tests/programs.glsl` unchanged, with `uniform texture2D t0` in the prelude, and one kernel written by hand in the form of `kernel.rs:393`. Both drivers took them, and the kernel's results were right. Macros for `t0` don't work, because temporaries are called `t1` too (`lower/body.rs:283`). Until this step, `Programs::get` gets an error and the processor computes (`programs.rs:204-235`, `canvas.rs:720-727`). Not chosen: a writer of our own (700 to 900 lines), wgpu (its library has 9.5 MB), dxc (a dialect that never ran).

**Opening.** `dlopen` when it is wanted, with `window/library.rs` and `names.rs`; 61 functions, 13 more for windows; no `ash`. The first card that isn't a processor and has 1.3, `VK_KHR_push_descriptor`, 16-bit whole numbers as floats in vertices (`SSCALED`) and `D32`. A processor is `Info.software`, which the shell refuses (`gpu.rs:211`, `345`). Every failure leads to OpenGL, then to pixels, as today.

**Memory.** One way for all writes: into mapped memory of this frame, then a copy on the card, in order. Nobody has to know what is still in use, and streams need no rule. A draw's numbers (272 bytes; push constants promise 128) stay there as a uniform buffer. One allocation for each buffer and texture: 0.1 ms to make and free one.

**Order.** One queue, three slots (`renderer.rs:21`), a barrier for everything before each pass, copy and write, all images in `GENERAL`. Without the barriers the layer reports 16 errors, and one picture is wrong on the card. 4,000 passes take 26 to 36 ms. Robust access is on, as EGL asks for it (`window/egl.rs:58-60`). An error or a fence that takes 10 s means lost; the shell makes everything again (`gpu.rs:291-314`).

**Windows.** Like Metal: paint on `kept`, copy with a blit (which also turns RGBA into BGRA), show in `submit`. Images are asked for without waiting; if there is none, `has_missed` leads to another frame. `MAILBOX`, else `FIFO`. A new swapchain after `vkDeviceWaitIdle` if the size or the surface changed. On Wayland the program's size counts. The parts for Apple in `window/mod.rs` (`118-171`, `490`, `563`, `591-603`) become questions to the surface.

**Kernels.** `mosaic_compute/src/vulkan.rs` behind `Compute::new()`, which finds no card on Linux and Windows today (`lib.rs:269-280`). No window needed, so this is the most useful part. Cards with fewer than 8 storage buffers for a shader are refused; only 4 are promised. No times at first, like OpenGL.

**Android** keeps OpenGL ES: about 27 % of its devices have 1.3, and the shell doesn't use the card there yet (`gpu.rs:236`).

## The trait

`begin` with a part, `resolve`, `copy`, `make_mipmaps`, `read`, `check`, `rest` and freeing fit as they are; clearing or resolving a part needs no tricks as in Metal.

| What fits badly | Smallest change |
|---|---|
| `Depth::Ignore` in a pass with distances is an error (VUID …-08914). Only `Kind::Behind` does it (`mosaic_3d/src/gpu/mod.rs:1010`) | `Depth::Test`: it is drawn first (`544-546`). Tried |
| `Shader` (`device.rs:205-229`) | `spirv: [&[u8]; 2]` and `variant: u32` |
| `write_buffer` doesn't say "outside of a pass" (`337-339`) | say it; all callers do so already |
| `pipeline` can't return a compiler's words (`tests/device.rs:503-528`) | that test only expects an error |

## Tests

The same tests with the variable, on both drivers (`VK_ICD_FILENAMES`), messages of the layer through `check()`. The layer has to be asked for by name: with the environment variable, one that can't be loaded is left out silently, which happened here with Ubuntu's 1.3.204. So one test makes a mistake on purpose. LunarG's package 1.4.313 (5.8 MB) works without root. Checks of synchronisation only for small tests: 4,000 writes took 64 s. The one warning: casters write a color that nothing takes. Windows: `tests/x11.rs` with lavapipe in CI.

## Steps

1. `Shader`, `Depth::Test`, script, files, decoder, hash: 220 lines.
2. Types and functions 450, memory and sending 250, device 650. Tests without windows pass on both drivers.
3. Windows: 250, and 100 in `window/mod.rs` and the shell.
4. naga, and `spirv` in `PixelShader` and `ShaderTexts`: 120.
5. Kernels: 300. Only now the shared part moves into a crate `mosaic_vulkan`.
6. Measure against OpenGL and propose a default.

## Not done yet

This was written when the machine was paused; the text wasn't reviewed again.
- **Never ran:** the window part (`vb/window.c` was only compiled, for its size), a lost device, Windows, Android, AMD, Intel, the repository's own tests on Vulkan.
- **Estimates:** all numbers of lines, the size in Rust, naga's size in the compiler.
- **Not compared:** time to the first picture and for one frame against OpenGL; what `GENERAL` and full barriers cost on other cards.
- **Open:** drivers may allow only 4,096 allocations, and `poses` makes a buffer for each movement (`mosaic_3d/src/gpu/mod.rs:680-690`). Probably a list of free buffers by size, 40 to 80 lines. Should kernels come before windows? Would `NoContraction`, added after naga, make kernels with `+ - *` exact?
- **Next:** the kernels' real WGSL through naga, then step 1.

To run `vb/`: `shaders.py <crates> <folder of glslang and spirv-opt> spv`, `progs.py <programs.glsl> <same folder> prog`, then `gcc -std=gnu11 -o main main.c dev.c -ldl -lm` and `./main 0` (card) or `./main 1` (the next one). `FEW=1` for the layer. Everything through `ci/share.py`.
