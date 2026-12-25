# GPU: drawing, shaders, 3D and compute

Requested by Jay on 2026-12-24. Decision: yes to all four parts below, with one rule.

**The rule: everything that runs on a GPU has a plain definition that runs without one.** The definition is what tests, proofs and
machines without a suitable GPU use. Target-specific versions (Vulkan, Metal, CUDA) are additions that must match it. This is rule 2 of the language, and it is
what lets a program tuned for CUDA still run on a phone.

| Part | Why it is worth having |
|---|---|
| Drawing the interface on the GPU | Smooth scrolling and animation at 4K and 120 Hz. Blur and large shadows become cheap |
| Shaders | Expressive interfaces without a second language, with types, tests and previews |
| 3D | Product viewers, data, maps, games-like interfaces, in the same tree, state and events as everything else |
| Compute | Images, video, audio, particles, simulation and local models without leaving the language |

Not a goal: replacing CUDA, PyTorch or a game engine. Those are reached with `extern` and `platform`.

## 1 Drawing the interface

`mosaic_gpu` implements the `Painter` trait: rounded rectangles, shadows, gradients and glyphs as instanced quads evaluated by distance functions, paths by coverage masks,
layers and blur as passes. One set of shaders is written in Mosaic's shader form and translated to WGSL, GLSL ES 3, SPIR-V, MSL and HLSL. The renderer is chosen at startup: GPU when it is
present and not a software emulation, otherwise the CPU renderer. `renderer = .cpu` or `.gpu` in `app` forces it; size-focused builds can leave the GPU renderer out.

## 2 Shaders

A `draw` with a `pixel` function instead of `paint` is a shader. It is an ordinary pure function from a position to a color.

```mosaic
draw Aurora(time: Duration, low: Color, high: Color) {
  func pixel(at: Point, size: Size) -> Color {
    let x = at.x / size.width
    let y = at.y / size.height
    let wave = (x * 6.0 + time / 1s).sin() * 0.1
    return low.mix(high, 100% * (y + wave).clamp(0.0, 1.0))
  }
}
```

- Used like any view: `Aurora(time: elapsed, low: color.accent, high: color.surface, height: 200px)`. Parameters become uniforms.
- An `effect` form receives what is underneath: `func pixel(at: Point, size: Size, behind: Layer) -> Color`, with `behind.at(p)`.
- Allowed in shader code: numbers, `bool`, `Color`, enums whose cases hold nothing, structs and tuples of these, lists whose count is known, `for`, and pure functions made of the same. Not `while` and
  not recursion. Anything else is the error `gpu.unsupported`, naming the construct and the calls that lead to it.
- It reads up to 4 pictures, which are parameters of the type `image`: `picture.at(x, y)` and, for one number per pixel from `image.values(numbers, width: …)`, `picture.value(x, y)`. The four
  nearest pixels are mixed in the shader itself, so that all cards and the processor give the same. A picture that isn't loaded yet is clear.
- Integers are exact, and stop where they do on the processor. `float` is computed in 32 bits there. `float32` makes that explicit, and is equal on the processor with Metal and CUDA. GLSL and WGSL let the
  compiler round `a * b + c` once and divide by multiplying, so the last digits can differ there. `sin`, `pow` and the like are the graphics card's, except with CUDA for `float32`, where they give the processor's bits.
- A card can't stop, so a run notes its first stop, and what comes after doesn't count. While developing, such a pixel is magenta, and the problem is shown with its place. In a finished program it is clear.
- The loops of one pixel have at most 65,536 rounds together, those of one item of a kernel 16,777,216. More stops with `gpu.too_long`, because a shader that doesn't end freezes the screen.
- Without a GPU the same function runs on the CPU: in parallel bands once it is compiled, and on one thread while it is interpreted. Compiled for a system, it is the text of the shader in C: with 32 bits, the same stops, and the same limit for loops. It only gets the numbers
  that a card gets, so it can run after the drawing was painted and on any thread. The interpreter and JavaScript compute with 64 bits and don't count the rounds.
- An effect sees what is in the same group: what is behind it since the nearest view around it that has `opacity`, `blur` or `blend`. Terminals leave effects out.
- In browsers all shaders share one WebGL 2 context, because a page can only have about 16. Where there is none, the function runs as JavaScript for each pixel, with the same colors. No browser tells a page what is behind an element, so for an effect
  the runtime paints that once more into a canvas, from what the page says about itself, whenever something there may have changed. This leaves out what is typed into a field, lines under texts, the … of a text that is cut off, what is selected, and pictures from other servers. A
  picture from another server can only be read by `pixel` if that server allows it (CORS), and is clear otherwise.

## 3 3D

`Scene3D` is a view that holds things in space, such as `Mesh`, `Model` and `Light`. They take part in state, `for`, `if`, animation, events and accessibility like other views, and a renderer for the processor paints the same picture in tests, terminals and on machines without a GPU. **[Things in space](space.md)** has the design with six programs, and [`mosaic_3d`](../../crates/mosaic_3d/README.md) is the renderer.

## 4 Compute

Kernels gain a data-parallel form and GPU versions.

```mosaic
kernel tone_map(pixel: Pixel, exposure: float32) -> Pixel {
  reference {
    let c = pixel.rgb * exposure
    return Pixel(c / (c + 1.0), pixel.a)
  }
  impl gpu
  impl cuda "tone_map.cu"
  impl metal { … }
  verify sampled(100000) within 1
  keep if self.speedup >= 1.5x
}
```

- `await tone_map.over(pixels, exposure: 1.2)` runs it for every item. The runtime picks the CPU version, the portable GPU version or a vendor version by data size and hardware, and data stays on the GPU between kernels.
- A list that is one value for all items is a buffer: `blurred.over(places, field)` lets each item read `field[at - 1]`. An index outside of it stops the program for the first such item, as everywhere. The card reads 0 there and notes the stop. WebGL 2 has no such buffers, so the processor computes these.
- `impl gpu` without a body is generated from the reference and works on every GPU (WebGPU, Vulkan, Metal, Direct3D 12). With a body it is hand-written portable compute code with workgroups and shared memory.
- `impl cuda`, `impl metal`, `impl vulkan`, `impl d3d12` are for one kind of GPU, written in Mosaic with that platform's operations or given as a source file. They are chosen only where they exist, match and win.
- `requires cuda` on an `app` makes a target explicit for software that has no use without it. It is reported at startup in words, never as a crash.
- Floating-point versions are compared `within` a stated number of units in the last place, because GPUs round differently. Such kernels are reported as tested, not proved.

## 5 Vulkan

A third device beside OpenGL and Metal, behind the same traits, for Linux and Windows. Most of all it gives kernels a card there, which `Compute::new` doesn't find today. OpenGL stays the default: on the card here
(RTX PRO 6000 Blackwell, driver 580.159.04), Vulkan opens in 170 ms instead of 65, and a program then takes 140 MB of memory instead of 45. So nothing turns on the Cargo feature `vulkan` of `mosaic_gpu` and
`mosaic_compute`, and `MOSAIC_RENDERER=vulkan` chooses it. If it can't be opened, everything goes on as without it. Nothing changes on Android, where 27 % of the devices have 1.3.

`mosaic_vulkan`, a small crate below both, opens the loader when it is needed, and has the functions, the card, memory, submissions and errors. The card is the first in the loader's order that isn't a processor
and has the version, because the system and its user decide that order.

| Decision | Why | Not chosen |
|---|---|---|
| Kernels need Vulkan 1.1. Painting needs 1.3, where a pass needs no object of its own | 80 % of the reports from Windows and 97 % of those from Linux have such passes (gpuinfo.org). Other cards still have OpenGL | Render passes, or the extension for 1.1, which needs two more |
| Numbers lie in a uniform buffer. Textures and buffers are in sets from pools | Every version has them. Push constants may have only 128 bytes, and a draw needs 272 | Push descriptors: some 50 lines less, but the Raspberry Pi and 10 % of the reports from Windows lack them |
| Memory comes in blocks of 1 to 64 MB, for textures and for buffers. Large things get their own | Drivers may allow only 4,096 allocations, as Mesa's for NVIDIA does, and every mesh and pose has buffers | An allocation for each: 60 µs instead of 0.3 |
| If the processor reaches all memory of a card, kernels get their lists written directly into it | 40 MB arrive in 2.3 ms instead of 3.5, and memory for them is there after 1 ms instead of 14 to 25. The card reads them as fast | Always a copy, which cards with a small window still need. Results are copied everywhere, because the processor reads from there with 0.1 GB/s |
| Long results come in parts of 2 MB, two on their way at once | New memory that the card and the processor reach takes longer than everything else: the 33 MB of a picture in 4K need 62 ms with it, and 2 without | Keeping memory for the longest result. Parts of 1 MB, which take 1.7 times as long, because the processor copies small pieces in another way |
| Each buffer in a block is an object of its own, with robust access | A wrong index can't write into another list | One large buffer for all |
| What is written goes into mapped memory of the submission, and is copied in order | Nobody has to know what the card still reads | Writing into streams directly |
| Textures rest in the layout for shaders. Passes and copies change it and change it back, with barriers for just the stages that matter | `draw` needs no barrier, and compression stays on every card. A pass takes 1.3 µs of the card, and 3.4 with barriers that wait for everything | One layout for all (`GENERAL`): some 50 lines less, and as fast here, but Mesa promises that neither for Intel nor for AMD before RDNA 3 |
| Every pass stands alone | One more costs 3 µs in all, and Vulkan itself clears and resolves parts of a target | Joining passes, as with Metal |
| A submission has commands and a fence, which are used again once it is done. So are the pools and the mapped memory of each frame and of each kernel. Painting waits for the third last. After 10 s, the device counts as lost | The painter counts in threes already | Timeline semaphores: 1.1 has none, and they only replace the fence |
| Painting and kernels open a device each, which everybody shares who does the same, on one `VkInstance` that stays until the program ends | While kernels run in pieces of 7 ms, a picture is done after 3.0 ms here. With a queue for each in one device it takes 4.5, and in the same queue 14, which is the only one that many cards have. A kernel that hangs loses its own device. That of the windows stays, unless the system resets the whole card. On Wayland, drivers of NVIDIA are [reported](https://forums.developer.nvidia.com/t/331981) to crash after an instance that had a window is gone | One device for both: saves 0.1 s on a thread that nobody waits for, 10 MB, and 85 µs whenever the card goes from kernels to painting or back |
| Whoever makes a pipeline has the queue meanwhile, so nobody submits anything to that device | Vulkan doesn't ask for it, but with the driver 580.159.04 of NVIDIA the card can wait forever if two threads do both at once, and is lost after 5 s | A lock for pipelines alone, which doesn't help. Threads with kernels wait for each other's compiler now, while pictures don't, because their device is another one |
| `Compute` opens a card when its kernels have run on the processor for as long as that takes, on a thread of its own | Most programs that compute need no card, and nothing waits for it | Opening it for the first long kernel, which would often be done before |
| Windows are painted on a texture that is kept, and copied to the image that is shown. `MAILBOX`, else `IMMEDIATE`, else `FIFO` | The copy also turns pixels into the window's format, which the system chooses. The shell paces frames, so showing shouldn't wait | Painting on these images: all pipelines once more for their format |

**Fixed shaders.** `ci/spirv.py` makes 14 modules with `glslang` and `spirv-opt` from the texts for OpenGL, and packs them: 8 kB for the interface, 22 kB more for 3D. They are checked in, because programs are built without
these tools, and a test compares a hash of the texts and the script. Each variant (`BEHIND`, `HOLES`, `TINT`) is a module. One module with a constant for them would save 1 and 5 kB, but then Vulkan would run a text that OpenGL
never sees. Numbers with 16 bits arrive as integers and are converted in the shader, because drivers don't have to do that.

**Functions of programs** become SPIR-V in the tools: the crate `mosaic_spirv` uses `naga`, and adds `NoContraction` to sums, differences and products, which are then the processor's bit for bit. Of 14 million results here none was
different, but a card may take numbers below 2^-126 for 0, as this one does. Without it, 12 % of `a * b + c` differ. Quotients differ in 30 % and roots in 17 % of all cases, so kernels with them stay `nearly`. An exact
kernel that rounds anything also asks for rounding to even. Where a driver doesn't promise that, as SwiftShader, the processor computes it. Kernels with quotients, roots or angles don't ask for it: a division or a tangent
together with it ends the compiler of this driver with SIGILL. Kernels with more buffers than a card takes go to the processor too: 4 are promised, and the largest have 8.

That compiler also computes wrong numbers in short branches: it gives each instruction the condition instead of jumping over all of them, and mixes up old and new values. Up to 3 % of random functions with such a branch were wrong.
So `mosaic_spirv` writes a barrier for the subgroup into each branch that changes variables, and behind what may leave a round of a loop, which keeps the jump. Most kernels take as long as before, loops that branch all the time a
quarter longer, and one that only swaps numbers three times as long. `Card::module` leaves the barriers out for the drivers of others. Choices without a jump (`OpSelect`) and `DontFlatten` don't help, and `DontInline` hangs the card.

**`Device`** changes little. `Shader` gets a field for the packed words. `Depth::Ignore` is only for passes without distances, so the background of a scene takes `Test`, which looks the same because it is painted first.
`write_buffer` is only called outside of passes, as everybody does already.

**Steps.** Each has the same suites as the other devices, here and on lavapipe, without a message of the validation layer. The layer is asked for by name, and one test makes a mistake on purpose, because one that can't be
loaded may be left out silently.

1. `mosaic_vulkan`, `mosaic_spirv` and kernels: `Compute::new` computes on cards on Linux and Windows, compared with the interpreter.
2. The script and the painter without windows: the pictures are those of `mosaic_paint`, also with functions of programs.
3. 3D: the suites of `mosaic_3d` pass.
4. Windows on Wayland, X11 and Windows: `MOSAIC_RENDERER=vulkan` shows every program.
5. Time to the first picture and for a frame, memory and size next to OpenGL, and a proposal for the default.

## Order of work

1. `Painter` GPU implementation with GL ES 3 / WebGL 2, then Vulkan, Metal and Direct3D.
2. Shader subset checker, and translation to GLSL and WGSL, with CPU execution by the interpreter and the C backend.
3. `Scene3D` on the same device layer, with the CPU rasterizer.
4. Data-parallel kernels, `impl gpu`, then vendor versions.
