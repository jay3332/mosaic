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

Not a goal: replacing CUDA or PyTorch. Those are reached with `extern` and `platform`. Games are a goal since December 2026, in a package of their own: [reach.md 5](reach.md#5-games).

## 1 Drawing the interface

`mosaic_gpu` implements the `Painter` trait: rounded rectangles, shadows, gradients and glyphs as instanced quads evaluated by distance functions, paths by coverage masks,
layers and blur as passes. One set of shaders is written in Mosaic's shader form and translated to WGSL, GLSL ES 3, SPIR-V, MSL and HLSL. The renderer is chosen at startup: GPU when it is
present and not a software emulation, otherwise the CPU renderer. [`mosaic build`](native.md) only puts it into programs that gain from it, and `renderer` in `mosaic.toml` decides otherwise.

## 2 Shaders

A `draw` with a `pixel` function instead of `paint` is a shader. It is an ordinary pure function from a position to a color.

```mosaic
import std.drawing.{Point, Size}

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
  compiler round `a * b + c` once and divide by multiplying, so the last digits can differ there. `sin`, `pow` and the like are the graphics card's, except with CUDA for `float32`, where they give the processor's bits. `multiply_add` for `float32` is rounded once in all of them, as on the processor:
  with an instruction for Metal and CUDA, and with whole numbers in the others, whose `fma` may round twice. That takes 60 times as long there.
  Arithmetic that gives NaN, such as `0.0 / 0.0`, may give any number there. What is NaN is compared as everywhere, also by `min`, `max`, `clamp`, `match` and `is_nan`, except in a browser whose
  WebGL or WebGPU has no NaN, which their standards allow.
- A card can't stop, so a run notes its first stop, and what comes after doesn't count. While developing, such a pixel is magenta, and the problem is shown with its place. In a finished program it is clear.
- The loops of one pixel have at most 65,536 rounds together, those of one item of a kernel 16,777,216. More stops with `gpu.too_long`, because a shader that doesn't end freezes the screen.
- Without a GPU the same function runs on the CPU: in parallel bands once it is compiled, and on one thread while it is interpreted. Compiled for a system, it is the text of the shader in C: with 32 bits, the same stops, and the same limit for loops. It only gets the numbers
  that a card gets, so it can run after the drawing was painted and on any thread. The interpreter and JavaScript compute with 64 bits and don't count the rounds.
- An effect sees what is in the same group: what is behind it since the nearest view around it that has `opacity`, `blur` or `blend`. Terminals leave effects out.
- In browsers all shaders share one WebGL 2 context, because a page can only have about 16. Where there is none, the function runs as JavaScript for each pixel, with the same colors. No browser tells a page what is behind an element, so for an effect
  the runtime paints that once more into a canvas, from what the page says about itself, whenever something there may have changed. This leaves out the line that shows where one types. A picture
  from another server can only be read by `pixel`, and be seen by an effect, if that server allows it (CORS), and is clear otherwise.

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

- `tone_map.over(pixels, exposure: 1.2)` runs it for every item, on the CPU and at once. `await in_background(() => tone_map.over(blur.over(pixels), exposure: 1.2))` doesn't hold up the window ([cores.md](cores.md#3-many-at-once)). There the runtime picks the CPU version, the portable GPU version or a vendor version by data size and hardware, and data stays on the GPU between kernels. [How programs do it](#in-finished-programs).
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

## In finished programs

What `mosaic build` makes of kernels and of `Scene3D`, natively and for the web. `pixel` and effects are built. What follows isn't.
A program does the same as in the interpreter: that goes before everything else. One without kernels in works and without a scene stays the same to the byte. Then come size and speed, and then how little the generators have to change.

### Kernels

**Which ones.** A kernel gets to a card if it says `impl gpu` and a work uses it: `await in_background(() => …)`. In a turn, `over` runs on the processor and gives its list at once. So a program shows what is in it, and where `impl gpu` can't work, the checker says why.
Results with whole numbers, `bool`, `Color` and enums without parts are the same bits on every card. With `float32` or `float`, a kernel needs `verify … within n`, because most cards round in another way. Both can be written since step 3.

**A work with kernels becomes an async function.** Both generators can write those, with `await` in loops, branches and arguments. A pass at the end of `mosaic_ir`, `works`, makes one of each work that gets to an `over` by plain calls. All others stay what `in_background` makes of them.

```mosaic
total = await in_background(() => {
  var light = photo.map(p => p.light)               // in a turn of its own, like a work without kernels
  for _ in 0..<20 {
    light = tone.over(blur.over(light), exposure)   // waits here: for another thread, or for the card
  }
  return light.filter(l => l > 0.5).count           // in the turn in which the value arrives
})
```

It begins with `await in_background(() => {})`. That gives it the turn, and in a test the time that the `TestClock` says. `over`s that use each other's results are one *chain*. A chain is an async function too, with nothing in it but `over`, so a generator that doesn't know chains still makes a right program: it computes them in the turn.
These stay in the turn of the work:
- `over` in a lambda, or in a computed value that isn't known when the work starts. A `for` waits, `map` doesn't.
- A kernel that does more than compute with numbers: one that makes a list or a text, prints, reads a list of lists, or calls itself. Memory and the depth of calls belong to the thread of the program.
- All kernels of a work that prints, because its lines appear together.

An argument that can stop ends the chain before it if a kernel in there can stop too. So the first stop is that of the interpreter.
When works have threads of their own (step 11 of [cores.md](cores.md#19-order-of-building)), native programs don't need this pass: `over` waits there for the same chain. Pages always need it, because they never wait in a turn.

**Kernels in a row become one.** `b.over(a.over(xs))` is one loop over `b(a(x))` if nothing else reads the list in between, neither has other versions, and at most one of them can stop. Otherwise another item could stop first. This needs no card and helps in turns too: six kernels over 1.7 million pixels took 19 ms instead of 51 with `-O2`, and 5.7 instead of 46 with AVX2.

This is built, as `mosaic_ir/src/opt/rows.rs`, for programs in release. What it adds to the rules above:

- It also looks through a `let` with a name for the list, if the statement behind it is the only one that reads it.
- The lists of both have to be known to have the right counts. That is so if the other lists of `b` are some of those that `a` gets, or if `a` gets one list and can't stop: then the new kernel says about the counts what `b` would have said.
- Either both have `impl gpu` or neither, and none of them has `within`, because its limit is for the result of one kernel.
- On pages the versions of a kernel don't matter, because only references run there.

Six kernels in a row over 1.7 million `float32`, on one core of the processor here: 3.6 ms before, 0.9 with this (29 December 2026).

**Natively**, a chain is what an async function of a C library is today: a block with all that it needs, `run` on another thread, `done` in a turn. Its first 0.2 ms run in the turn, so that a short list needs no thread: 4,000 chains over 64 items took 0.5 to 0.7 ms, and with a thread for each 70 to 83. In tests, all of it runs in the turn. As many chains run at once as there are cores without one, and the others wait in their order. A hundred at once, with a thread for each, were done after 106 to 144 ms on 8 processors, and with 7 at a time after 39.
`mosaic_c` writes a constant for each kernel: its loop for a part of a list, how many words an item has, and the text for the card of this system.

| | Place | In the program | What the library gets more |
|---|---|---|---|
| macOS, iOS | Metal | Metal's text | 73 kB |
| Linux, Windows | Vulkan | SPIR-V, 1 to 4 kB for most kernels | 153 kB. It opens the driver by its name |
| Android, Linux with musl | The processor | Nothing | Nothing |
| Web | WebGPU | WGSL | About 3 kB, compressed |

A thread of `mosaic_rt`, "kernels", owns the card with a device of its own. It waits for the card, so nobody has to ask again, and a window, a terminal and a program without either work in the same way. The processor computes until the card is open, and whenever it is faster or there is no card.
- *Opening.* If a card paints the windows, the thread opens its device before they change over to that card. Otherwise it does so when the kernels have run for as long as opening takes.
- *Nobody waits any more.* The thread looks at a flag between two pieces of 6 ms. Nothing arrives, and the work doesn't go on.
- *A stop.* A card only says that an item stopped. The processor computes the chain again, finds the first kernel that stops and its first item, and calls the kernel with it in the turn in which the list would have come: the same code, message and place. If nothing stops there, that is the result, because only cards count the rounds of loops.
- *A lost card.* `mosaic_compute` makes the lists again, on the card or on the processor.
- *The end.* The program tells the thread to close the card and its `VkInstance`, and waits for at most 1 s. Then it writes out what was printed, and ends without the driver's own cleaning up (`_exit`).

**Lists.** In C, a list whose items have only fields with 32 bits is what a card reads, so it is sent as it lies there. Others are written word by word (step 6). In a page, each `List` of numbers or of structs of numbers becomes one typed array, by its type, when it goes to a kernel (lists themselves stay arrays there, except for `Bytes`; step 12 of `cores.md`): a kernel over a million structs then takes 31 ms on the processor instead of 224.
**What stays on the card, as it is built** (step 7, 29 December 2026). The thread of the work holds the lists that it has sent and got, and not the thread "kernels": owners of blocks stay with one thread that way, and a work that is left needs nothing special. `mos_holds` has up to 8 lists with 256 MB together, each from 64 kB on, and a number for each that the card's thread knows it by. Before each call the work gives up those that nobody else has, and all of them when it ends. If three in a row weren't used again, only one in 16 is still tried, because a list that is kept has to be copied by who changes it. Lists whose items aren't words with 32 bits are sent each time. A list of 4 million `int` with 100 kernels one after the other, twice: 1.30 s before, 0.85 with this. The result still comes back after each call.

**What stays on the card, as it was planned.** Inside of a chain there are no lists, so nothing comes back. Between two chains the thread keeps what it has sent and got, as one more owner of these lists. Whoever changes one of them gets a copy, as always, and nothing else in the program pays. It gives a list up when nobody else has it, and all of them after a second without work. Later, a loop with nothing in it but a chain goes to the card as a whole.
**What was learned about speed** isn't kept. A kernel is measured while it runs, and a try on the card never costs more than the card could have saved until then.

**In pages**, `yield* chain(…)` runs the loops in slices of 8 ms. If the first slice shows that the rest takes longer than 30 ms, WebGPU gets the work. A slice goes on with a message, because timers and frames stand still while another tab is in front. A page without WebGPU stays with the loops. A lost card starts the chain again: nobody has seen anything of it.

**In pages, as it is built** (step 5, 29 December 2026, [page-kernels.md](../work/local/page-kernels.md)). Works run in workers now, and can be left at a long loop and run once more with its list. Kernels do the same, so there is no pass, no chain and no slice: a work that comes to an `over` that is worth it is left, WebGPU makes the list, and the work runs again and gets it. A kernel in a lambda works too. The lists stay on the card until the work ends. What it costs: everything between the kernels runs again each time, so a work with much of that stays with the processor, and all lists of a work together have at most 30 million items.

**While developing**, 1,000 items of each list are computed on the processor too, and a difference that `verify` doesn't allow stops the program with the kernel, the item and both values. `MOSAIC_KERNELS=processor`, `card` or `both` is for tests: `both` compares every item. `mosaic run` and `mosaic test` compute the references, which is what a kernel means.

**What is built** (29 December 2026, steps 3 and 4, [card-kernels.md](../work/local/card-kernels.md)). Works have threads of their own now, so natively there are no chains and no pass: the thread of the work asks "kernels" and waits. Each `over` sends its lists and gets its result. Not built yet: the card of a window before its first picture. Items with `uint8`, `bool` and enums are there (step 6).

### Scenes

[`mosaic_3d`](../../crates/mosaic_3d/README.md) paints scenes everywhere, behind the trait `Space` of [space.md](space.md).

**Natively** it is a feature of `mosaic_rt`, `space`, with another one for models. A program with a scene calls `mos_use_space()` first. `mosaic_c` writes a function for each type of the kind `Numbers`, which puts its fields into an array for `mos_set_numbers(node, property, numbers, count)`. The painter for the processor comes first, on a thread beside the program, and then the one for the card that paints the window, on the same device. With `opt-level = "s"` a scene takes 307 kB, models 218 more, and the card 164 more.

**In pages, as it is built** (step 10, 30 December 2026, [page-scenes.md](../work/local/page-scenes.md)). The module has the tree of things and their motion too, so it takes 154 kB compressed, or 236 with models. A page loads it when the first scene comes into sight. Browsers without WebGL 2 get one that paints with the processor. Not built: giving back pictures that are far from the screen, painting all scenes before a page is printed, and the first picture in the page.

**In pages, as it was planned,** it is WebAssembly: 89 kB compressed, or 141 with models. The file comes with `mosaic`. A page loads it, with 3 kB of `gl.js`, when a scene is less than a screen away, and doesn't wait for it.
- One WebGL 2 context paints all scenes, and each has a `<canvas>` with a copy of its picture. One that is more than a screen away gives its picture back, so a long list of scenes needs hardly more memory than those that are seen.
- Screen readers get an image with the label, or a group with hidden buttons for things that can be used, at the places of their pictures. Before a page is printed, all scenes are painted, with fewer pixels if they would take more than 100 MB together.
- Until the renderer is there, the canvas has its size, its background and the label. Later the build paints the first picture with the interpreter, for a narrow and a wide window, light and dark. It is there without scripts too. Browsers without WebGL 2 get a third file with the painter for the processor.

**Tests.** A `Space` that writes down its calls gives the same text in the interpreter, a native program and a page. That finds what a generator does wrong, without a card. Beside it, one native picture is equal to the last bit, and those of a card and of a browser stay within the limits of `mosaic_3d/tests/same.rs`.

### What was chosen

Two designs were made independently. Where they differed or measured something else, it was tried again. The numbers are from the eighth machine, beside other work, so they compare two ways and promise nothing.

| Chosen | Why | Not chosen |
|---|---|---|
| `impl gpu` decides | The text shows what a program contains, and nobody wonders why a kernel stays on the processor | Every kernel that can |
| A work with kernels becomes an async function | Kernels can stand anywhere in it, and both generators write such functions already. In C, by hand: 150 works, 60 of them left at each of their waits, and stops. All right, and nothing left behind | Only the kernels that a work begins with: about 1 kB less for a work, but nothing gained for one that makes its list first. `over` that simply waits: a page can't, and a window stands still until works have threads |
| Vulkan alone on Linux and Windows | One text for each system. Compiling a new kernel held up no picture | OpenGL, where each new kernel held one up for 38 to 302 ms. HLSL: drivers for Windows have Vulkan too |
| The card is opened before the windows are painted with one | Opened later, it held up a picture of OpenGL for 103 to 225 ms, 6 of 6 times | Always at the first need: 100 MB less for programs that never compute much |
| It is closed before the program ends, the instance too | With OpenGL and Vulkan open in one process, 14 of 14 programs were aborted at their end, and 4 of 4 that closed only the device. None of 12 were that closed both or used `_exit` | Leaving it to the driver |
| One more owner for lists on the card | No access pays anything | Lists that aren't here until somebody reads them: 4 to 20 % in C, and a page can't wait in a turn. Protected memory. A type `Buffer<T>` |
| The WebGPU part of `compute.js`, as a file of its own | 2.0 kB, tested, and as fast as a new script with 1.1 kB | All of it with the crate as WebAssembly: 23 kB. WebGL 2, which can't read whole lists |
| Slices that go on with messages | Behind another tab, 20 slices took 166 ms. With a timer 13 took 6.8 s, and frames stood still | Workers, which copy every list. They come for works in general |
| Our renderer as WebAssembly | The same pictures and hits, by the same code | One in JavaScript: smaller, but a second renderer that has to stay the same. Three.js has 173 kB and other pictures |
| Pictures far from the screen are given back | 200 scenes: 1.3 GB for the whole browser, as with one, and 2.2 without it | Keeping them |

### Steps

After each one everything works. Lines are estimates without tests, first those in new files, then those in files that are there. *Cloud* and *Mac* own the files by the board, *ours* are those of the eighth machine. Whoever changes `mosaic.h` first takes `MOS_INTERFACE` 20.
Step 1 needs `in_background` in both generators, which `local/background-3` is building. Steps 2, 3 and 9 wait for no other step.

| | Then this works | Files and lines | Whose files |
|---|---|---|---|
| 1 | Kernels don't hold up a window or a page any more | `mosaic_ir/src/works.rs` 350 new. `mosaic_c`: `code/chain.rs`, `runtime/{include/mosaic/kernel.h,src/chain.c}` 290 new; `code/{function,kernel}.rs`, `base.{h,c}` 60. `mosaic_js`: `code/chain.rs`, `runtime/src/chain.js` 150 new; `code/mod.rs`, `runtime.rs` 10 | Mac, cloud |
| 2 | **Built.** Kernels in a row are one | `mosaic_ir/src/opt/rows.rs` 380 new; `opt.rs` 10 | Mac |
| 3 | **Built.** `impl gpu` and `within` can be written. Together with `impl cuda` | `mosaic_syntax`, `mosaic_check/src/kernels.rs`, `mosaic_ir`, `mosaic_prove`, `editors` 330; chapter 17 | Mac, `mosaic_prove` cloud |
| 4 | **Built**, without chains. Native programs compute on the card. Needs 1, 3, `local/vulkan` and `local/effects-6` | `mosaic_rt/src/kernels.rs` 280 new; its `Cargo.toml` and `stop.rs`, `mosaic.h`, `mosaic_c/src/whole/{card,library}.rs`, `code/chain.rs` 130; `mosaic_shell/src/gpu.rs`, `mosaic_ir/src/card.rs` 30; `mosaic_compute` 120 | Cloud, Mac, `mosaic_compute` ours |
| 5 | *Done*, also with structs, enums and `bool`, in another way than planned. Pages do, with lists of numbers and colors | `mosaic_compute/web/webgpu.js`, only moved; `runtime/src/chain.js` 110; `mosaic_js/src/{output,code/chain}.rs` 50 | Ours, cloud |
| 6 | **Built** with 4. Items with `uint8`, `bool` and enums get to the card | `mosaic_c/src/code/chain.rs` 80; `mosaic_compute` 60 | Cloud, ours |
| 7 | **Built** natively. A list is sent once for many calls | `mosaic_rt/src/kernels.rs` 80; `chain.js` 30 | Cloud |
| 8 | Pages are fast with lists of structs, on the processor and on the card | `mosaic_js` with its runtime, large: step 12 of `cores.md`, with structs | Cloud |
| 9 | Native programs show scenes. Needs `local/space` | `mosaic_c/src/views/numbers.rs`, `mosaic_rt/src/space.rs` 280 new; `views/{nodes,style}.rs`, `whole/library.rs`, `mosaic_rt/src/{scene_api,convert,events}.rs`, `mosaic.h` 170 | Cloud |
| 10 | **Built**, with `mosaic_stage` and `runtime/src/scene.js`. Pages show them | `mosaic_space_web` (a new crate), `runtime/src/space.js`, `mosaic_js/src/code/view/numbers.rs` 570 new; `css/{form,layout,web}.rs`, `code/view/element.rs` 100; `mosaic_tools/src/build/web.rs` 60 | Ours, cloud, tools the seventh |
| 11 | The card of the window paints them: step 6 of `space.md` | `mosaic_space`, `mosaic_gpu`, `mosaic_shell/src/gpu.rs` | Ours, Mac |
| 12 | The first picture is in the page, and browsers without WebGL 2 have scenes (this part is **built** with 10) | `build/web.rs`, `space.js`, `mosaic_js/src/first` 250 | The seventh, ours, cloud |

Later: loops that stay on the card as a whole (`ports/fluid` is the measure), kernels in CUDA, cards on Android, and models that the build has read already.
