# Kernels on the card and Scene3D in built programs (design b)

25 December 2026. For "Kernels and shaders in whole programs" in `docs/work/graphics-card.md`. Written from the side of the generators, the
runtime and the drivers: what is there, the least that has to come, what each byte and copy costs. Read at `ab4539ea9`, and `mosaic_c/src/whole`
and `mosaic_tools/src/build` at `dd9724077`. Trials are in `~/mosaic-work/scratch/programs-b`. All times were measured under limits, and vary.

## 0 What isn't as the task says

1. **`await kernel.over(list)` isn't in the language.** The checker says `async.operand`: "this is a `List<int>`, not a task, so there is nothing
   to wait for" (tried). `cores.md` 3 and 20.4 decided it: `over` is a plain function, in a turn it runs on the processor, and
   `await in_background(() => tone.over(blur.over(pixels), 1.2))` is what may go to a card. This design keeps that.
2. **`in_background` is only on `local/background-2`**, and works only in the interpreter there. Both generators answer `unsupported`.
3. **Nothing uses `mosaic_compute` yet**, the interpreter neither: no other `Cargo.toml` names it on the shared branch, nor on the eight branches that
   I looked at (`git grep`). The interpreter calls a kernel item by item. So the interpreter says what is right, and the card is new in all three.
4. **Kernels with `float` or `float32` mostly can't go to a card yet.** `within` of `gpu.md` 4 isn't in the IR (`Verify` has three cases without
   it). Of the 13 kernels in `examples/`, 11 compute with `float`: all those of `ports/fluid`. Only the two with whole numbers are free to go.
5. **Built programs never ask the library for its part for cards** (`features` in `mosaic_c/src/whole/library.rs`). The board changes that now
   (`effects-5`): a part is in a program only if the program uses it. Kernels and scenes go the same way here.

## 1 In short

- A work that only calls kernels is a **chain**. A pass in `mosaic_ir` finds it for both generators. Between its kernels there is no list, so data
  stays on the card without any cost elsewhere: the program can't look at what is between.
- A chain needs none of the hard things of works in general (arenas, a second version of each function, workers), because kernels only touch
  numbers. So it can be built before them, and is the first piece of `in_background` in built programs. **Tried natively and in a page: both work.**
- Natively, a chain is what a foreign async function is today: a block, a function for another thread, and a turn at the end. On the processor this
  needs **no change of the library**. The card is a feature `kernels` of `mosaic_rt`, chosen like `images`.
- In pages, the runtime uses `WebGpu` and `WebGl` of `web/compute.js` directly, without WebAssembly (tried, works).
- **What helps pages most isn't the card, but lists of numbers in one typed array.** With structs, the processor was 3 to 7 times as fast that way.
- Scenes: one renderer, `mosaic_3d`, everywhere. Natively as a feature `space`. In pages as WebAssembly that is loaded when a scene comes near.

# A Kernels

## 2 The chain

```mosaic
shown = await in_background(() => tone.over(blur.over(pixels), exposure))
```

`mosaic_ir::chain::of(program, func) -> Option<Chain>` looks at the function of an `ExprKind::Background` after the optimizer. It is a chain if

- its value is an `over`, and each argument is an earlier `over`, something captured, a constant, or arithmetic on these that can't stop;
- all values of its kernels are plain: numbers, `bool`, `char`, `Color`, enums without payload, and structs and tuples of these. Lists for all items
  (`field[at - 1]`) may be read. No texts, because the thread of the program counts their owners;
- none of its functions calls itself. Cards can't do that, and natively the check for the depth of the stack knows only the program's own (`mos_stack_end`).

`Chain { steps: Vec<Step { kernel, args }> }`, where an argument is `Captured(i)`, `Step(i)` or `Value(expr)`. Any other work stays `unsupported`,
with a message that says what is possible, until step 11 of `cores.md`.

**What a card gets.** A step without a text for this card runs on the processor, in the same chain.

| Numbers of the kernel | OpenGL, Vulkan, WebGPU, WebGL 2 | Metal | CUDA |
| --- | --- | --- | --- |
| Whole numbers, `bool`, `Color`, enums | yes | yes | yes |
| `float32` | only with `within` | yes by `gpu.md`, but `Kernel::exact` doesn't say so yet | yes, where `exact_with_cuda` says so |
| `float`, 64 bits | only with `within` | only with `within` | only with `within` |
| `int64` | no | no | no |
| Lists for all items | yes, but not with WebGL 2 | yes | yes |

## 3 What a program contains

| | Place | Text made when it is built | What the library adds |
| --- | --- | --- | --- |
| macOS, iOS | Metal, a device of its own | Metal | 73 kB with `opt-level` 3 (README), and `-framework Metal` |
| Linux, Windows, Android, first | OpenGL, in a context of its own | GLSL | Not measured. `Gpu::offscreen()` also makes the renderer for 2D (104 kB), so `mosaic_gpu` has to offer a context without it |
| The same, when `local/vulkan` is joined | Vulkan, a device of its own | SPIR-V | 153 kB on Linux (README of that branch) |
| Web | WebGPU, else WebGL 2 | WGSL and GLSL ES 3.00 | 6.2 kB brotli of `compute.js`, not made small, and 1 to 2 kB |
| Terminal, server | As the system | | The same |

- **OpenGL first, because it is there. Vulkan is the better goal, because it compiles without holding up the window.** Never both for kernels: `Compute::new()`
  hides which it is, so programs change only their texts. Tried on the driver of NVIDIA, while a thread painted 120 times a second with OpenGL (`contexts/`):

| Kernels in | a second context of OpenGL | a device of Vulkan |
| --- | --- | --- |
| Opening it held a picture up for | 21 to 453 ms (20 runs) | 58 to 727 ms (4 runs) |
| Compiling a new kernel took | 38 to 302 ms, and a picture waited about as long, in all 14 runs | 11 to 63 ms, and no picture was late (32 kernels) |
| Beside pieces of 7 ms, a picture was done after | 3.3 to 3.5 ms. Alone 1.4 to 1.8, all in one context 13 to 16 | 3.0 ms. Alone 0.9, all in one queue 14.2 (`local/vulkan`, painting with Vulkan) |
| Memory | 5 MB more | 104 MB more |
| Still open when the program ends | No harm | An abort, 9 of 9 times. None if it was closed before, 4 of 4 |

- **CUDA later, and only for `impl cuda` or `requires cuda`**: it is one vendor, and a driver refuses PTX of a newer compiler. **No HLSL**: Windows
  has the other two.
- **Nothing for others, to the byte.** `features` gets `kernels` only if the program has a chain with a text for this system. Then the library, the C
  and the page of all other programs are the same files as before. A test compares them. A finished library (`lib/mosaic/<target>`) has all parts, and
  there `--gc-sections` drops what `mos_chain_start` doesn't reach: to be measured, it could be some hundred bytes.
- `--explain-size` names the part `kernels`.

## 4 Lists and words

A million items, one thread, middle of 21 rounds in C (gcc 12.3 `-O2`, `words/words.c`) and of 11 to 15 in Node 20 (`words/*.mjs`), in ms:

| In C | There | Back | In JavaScript | There | Back |
| --- | ---: | ---: | --- | ---: | ---: |
| 4 `float32`: the bytes are the words | 0.79 | 0.78 | 4 `float32`: objects | 15.3 | 166 to 228 |
| 3 `float32`, 1 `uint8`: a loop | 1.32 | 1.85 | `int`: an array | 1.1 | 30 |
| `uint8`: a loop | 0.15 | 0.13 | A typed array | 0 | 0 |
| 2 `float` to `float32`: a loop | 0.78 | not tried | | | |

**C: no other form.** `int`, `uint32`, `float32`, `Color`, `char` and structs of these have exactly the bytes that a card wants. The thread reads the
list where it is, because the chain is one more owner and whoever changes the list copies first. For the rest the generator writes `pack` and `unpack`.
They cost 0.1 to 0.5 ns per word, as much as sending (0.2 to 0.6, README). Until they are there, such chains run on the processor.

**JavaScript: lists of plain numbers should be one typed array**, by their *type*, so nobody asks which form it is. For a million items of 4 `float32`:

| | Objects, as today | One typed array |
| --- | ---: | ---: |
| A kernel over all of them, on the processor | 224 and 491 in two programs | 31 |
| Reading one field of each, through an object that nobody keeps (three processes) | 13 to 19 | 2 to 5 |
| An addition for a million `int` | 39 | 5.6 |

This is step 12 of `cores.md` ("lists of numbers as typed arrays", large), and I would extend it to structs of numbers. Chains work without it, but the
arrays at both ends then cost as much time as the card, and with structs several times as much.

## 5 Data stays on the card

1. **In a chain, always.** What a kernel gives is a `Data` of `mosaic_compute`. In a page, three hashes over a million `int` took 62 ms with data that
   stays and 280 ms if each result came back and was sent again.
2. **Between chains: the card keeps what it has seen.** A photo is sent once, however often the exposure changes. The thread keeps the buffer of each
   list that it got or gave, and stays one more owner of the list. So nobody can change the list in place, and its address says what it is. The program's
   thread drops lists that have no other owner, at each start and end of a chain, and all of them a second after the last chain. In pages this is a
   `WeakMap`: a captured list went through `share`, so nobody changes it in place. This costs the first change of such a list a copy. It saves sending,
   not reading.
3. **A state that only chains read** (the velocities of a fluid) needn't come back at all. A pass over the whole program finds such cells, and the
   generator gives them another type in C and JavaScript, `mos_there *`, instead of the list. Only finished programs, because development shows and
   keeps states. Last, and only if a program is measured that needs it.

Rejected:

- **A list that isn't here until somebody reads it.** The question at each access isn't the reason: in Node a loop took 14 to 20 ms with it and 13 to 19
  without (`words/ask.mjs`). The reason is that **a page can't wait in the middle of a turn**: WebGPU answers only after the program has returned. Natively it could,
  but then any line that reads a list may hold up the window, and nobody sees which. A `Proxy` took 250 to 274 ms.
- **Protected pages of memory**, read when they are touched: a handler for signals, and not on the web.
- **A type `Buffer<T>` in the language**: everybody has to learn it, and `in_background` says already where one waits.

## 6 Waiting, leaving, stopping

```c
typedef struct mos_kernel {
  bool (*run)(const void *const *lists, const void *common, uint32_t from, uint32_t to, void *out, uint32_t *at); // today's loop, for a piece
  const char *text;                       // for the card of this system, null without one
  uint16_t result, list_count;            // words of an item, how many lists
  const uint16_t *lists;                  // words of an item of each
  void (*pack)(uint32_t *to, const void *from, uint32_t count), (*unpack)(void *to, const uint32_t *from, uint32_t count); // null: the bytes are the words
} mos_kernel;
void mos_chain_start(mos_op *op, mos_work *work, const mos_chain *chain); // with the feature `kernels`; without it, mos_work_start
```

- **Who asks the card again:** natively a thread of its own, "kernels". It owns the `Compute`, which isn't for several threads, and its context. It calls
  `poll`, and sleeps in between. The end is an `Arrival::Called`, which wakes the program in a window, a terminal and without either, and begins a turn
  of its own. This is how foreign async functions end today (`mos_work`, `mosaic_rt/src/foreign.rs`). The window's own context is never touched.
- **When the card is opened matters.** The driver stops a thread that paints with OpenGL while another one opens a card, or compiles with OpenGL (section 3).
  `GL_KHR_parallel_shader_compile` didn't help (5 runs), and a thread that only computes did no harm (3 runs). So a program with a chain and a renderer for
  cards opens both at the start, and with OpenGL compiles all kernels of its chains then. They are known when it is built. Windows are painted by the
  processor meanwhile, and the thread "graphics" of `mosaic_shell/src/gpu.rs`, which prepares the renderer, waits for "kernels" before it says that it is
  ready. That is 2 to 3 ms for a kernel that the driver knows, else 7 to 31 (README), or more. Other programs open the card when kernels have run for 0.2 s.
- **The result's memory** is made at the start, on the program's thread, because `mos_alloc` is only for that one. The count is known. The thread writes
  into it, so the turn that gets the value copies nothing.
- **In a page** the promise of `mapAsync` ends it. Asking by messages for the first 5 ms was faster: 4.7 ms for 100,000 items, 11 to 16 with a timer or
  the promise. WebGL 2 is asked again every 4 ms.
- **Cancelled:** nothing happens in the program. The thread sees it between two pieces, after at most about 12 ms, and `done` with null for `op` frees all.
- **A stop** ends the program in the turn in which the value would have come, with the code, message and place of the processor:
  1. The card only says that some item stopped. The thread then computes the chain again on the processor, and finds the first step that stops and
     its first item. If none stops there, that is the result.
  2. A loop on another thread mustn't end the program. `mos_stop…` already jumps to `mos_trying` if there is one, but that is one variable for all
     threads. With `_Thread_local` the first item was found in 200 of 200 rounds of two threads. As it is today, the program was aborted (`stop/stop.c`).
     Catching costs nothing: 0.305 ms before, 0.309 in 245 pieces.
  3. `done` calls the kernel's ordinary function with this item, on the program's thread. That stops as always. In a page the same with its JavaScript.
     Lists with different counts are seen at the start, and `done` says so (`kernel.counts`).
- **Tried** (`chain/chain.c`): two kernels over a million `int`, written by hand as the generator would, with the C runtime and `_Thread_local` in it, the threads
  of its tests, and nothing new of the library. Of 30 chains, 10 were left, and the program changed its list while the thread read it. All 20 results were right, no block was
  left, and Helgrind found no race. A stop in the first or in the second kernel gave the usual message, with its line and the turn in which values arrive.
- **A lost card:** `mosaic_compute` makes its lists again. In a page the inputs are still there, so the chain runs again, on the processor after a second loss.
- **At the end of the program**, also when it stops, the thread looks at a flag between pieces, and closes the card before `exit`.

**Costs.** Finished programs keep nothing. A kernel is measured while it runs, begins with small pieces whatever it was told before, and the driver
keeps compiled texts itself (2 to 3 ms instead of 7 to 31, README). A file would need a place, a permission and rules for old numbers. If first runs turn
out to matter, `memory()` is one line per kernel for the cache folder. Pages keep nothing.

## 7 Pages

`yield* chain([[kernel, …args], …], count)`, as every `await` is written there, is one function of the runtime, `src/chain.js`. Without a card, before it is found, and for short lists, it runs
the loops of today in slices of 8 ms and returns to the browser between them. So no worker is needed, and the page is never held up for long.

Tried in Chrome 159 without a window, WebGPU on an RTX PRO 6000 (`page/`, 5 rounds, middle, the same words each time):

| Whole time in ms | Arrays, as today | Typed, processor | Card, from an array | Card, typed |
| --- | ---: | ---: | ---: | ---: |
| 3 hashes of 16 rounds, 1,000,000 `int` | 264 | 154 | 83 | 62 |
| The same, 100,000 | 48 | 22 | 35 | 61 |
| 3 light mixes, 300,000 structs of 4 `int`, three runs | 159 to 236 | 44 to 66 | 77 to 200 | 106 to 457 |

- So the card is for heavy kernels over long lists. For light ones a typed array on the processor is best, and the times of the card vary most.
- The page itself is held up 13 to 17 ms for a million `int`: 2 to send, 7 to 10 to start three runs, 4 to 5.5 to copy the answer (`page/where.html`).
  My first page counted less, because it missed what happens after the first wait. The runtime should send and take in pieces, too.
- **Compared:** `mosaic_compute` as WebAssembly would be 15.0 kB compressed besides `compute.js` (README), and lists would be copied once more.
- `compute.js` is a file of its own, which the first chain loads. WebGL 2 was only compiled here for other tests, not tried with chains.

## 8 Development and tests

- `mosaic run` and `mosaic test`: the interpreter, on the processor. Tests of built programs too: they have no feature `kernels`, and run a chain in place
  at its start and end it in a turn of its own.
- `--develop`: `MOSAIC_KERNELS=processor`, `card` or `both`. `both` computes twice, and names the first item that differs, with its values.
- **Bit for bit** against the interpreter: `crates/mosaic_c/tests/kernels.rs` and `crates/mosaic_js/tests` get chains, also of the random kernels of
  `mosaic_shader/tests/common`: once on the processor, once with `card`, where tests without a card take SwiftShader or lavapipe. Each of: a stop in
  the first and in the second step, different counts, no items, a cancelled chain, and a lost card.
- With `within`, results may differ by so many units, and the check says so. A size test: programs without a chain have the bytes of before.

# B Scene3D

## 9 Natively

- **A feature `space` of `mosaic_rt`** turns on `mosaic_scene/space` and brings `mosaic_space`; `space-card` and `space-models` add the renderer for cards and
  glTF. `features` chooses them by what the program uses: `SceneView`, `Model`. `local/space` has done the hard half: without `Scene::use_space`, a
  program has a pointer that is never set.
- **C:** `mos_use_space()` before the first node, only in programs with a scene, and `mos_set_numbers(node, prop, const float *, count)`. For each type of the
  kind `Numbers` the generator writes one function that puts the fields into an array, as the comment of the kind says: the case first, 4 numbers for
  a color, degrees for angles. Later a hit and a drag for `mos_event`.
- **Who paints:** first the processor, on a thread beside the program, then the card of the window (step 6 of `space.md`), into a texture of the
  window's own device, so no picture goes through memory. Never a second device for it. The board gives programs with a scene the renderer for cards with
  every goal of `--optimize`; `space.md` says not with `.size`. I follow the board.
- **Sizes** with `opt-level` "s", in kB: scene 95, `Painter` 212, `GpuPainter` 60 more (report of `local/space-3d`), models 218 (README). So a
  chart costs 307 on the processor. With the card it is 367, and 104 for the window's own renderer for cards, which it then needs (README of `mosaic_rt`).
  A model adds 218. A program without a scene: 0, because the feature is off.

## 10 In pages

**`mosaic_3d` as WebAssembly, not a renderer in JavaScript.**

| | WebAssembly | JavaScript |
| --- | --- | --- |
| Size, compressed | **Built** (`wasm/`), brotli: 89 kB, 75 with a standard library made for size. With models 141 and 120, and 173 with decoders for PNG and JPEG | A small one 20 to 30 (estimate). By memory, three.js 170 and `<model-viewer>` 250 to 300 |
| Code | One renderer. New: about 200 lines around it | 13,000 lines of Rust a second time, and each correction twice |
| The same pictures | The code that is tested | A second one to compare with |

- **What is made:** a crate `mosaic_space_web` with the functions of `mosaic_abi::Space`, `GpuPainter` and `Gl::web()`. As a trial it is written (150 lines) and compiles. It is
  built when Mosaic is, and lies in `lib/mosaic/web/` as `space.wasm` and `space-models.wasm`, because who builds a page has no Rust. `mosaic build` copies one
  of them, with a hash in its name. `gl.js` (8.8 kB as it is) goes into the runtime.
- **When it is loaded:** when a scene is less than a screen away (`IntersectionObserver`). Pages without a scene have no byte of it, and pages whose
  scene nobody sees load no renderer.
- **One WebGL context for all scenes**, in a canvas that isn't shown. Each scene is a `<canvas>` that gets its picture with `drawImage`, as `shader.js` does it for
  `pixel`. So a page may have many scenes, and a picture stays when the context is lost and when the page is printed.
- **While it loads** the canvas has its final size and its `background`, so nothing jumps. Pins appear with the first picture. Later, `mosaic build` could paint
  the first picture itself with `Painter`, for scenes whose state is known then.
- **Without WebGL 2:** a third file with `Painter` (16 kB more), loaded only then, one picture after each change, with 300,000 pixels. Until it is built, the label is shown.
- **Screen readers:** `role="img"` with the label, or a group with hidden buttons for things that can be used, at the boxes of their pictures.
- **Printing:** `beforeprint` paints once more with twice the pixels. A scene that wasn't loaded yet prints its label, because nothing can be loaded then.
- **A page with one model:** the module (141 kB), `gl.js` (2.6), some kB of runtime, and the file, which is mostly the largest part. The build names it in
  `--explain-size`. The browser should decode the model's pictures, which `mosaic_3d` can't take from outside yet. That saves 31 kB of decoders.

## 11 How pictures stay the same

1. **Compare what the renderer is told, not the pixels.** A `Space` that writes its calls into a text (`add`, `describe`, …) is the same few lines for the interpreter,
   a native program and a page. The three texts must be equal. This needs no card and finds nearly all mistakes that a generator can make.
2. Natively on the processor the picture is then bit for bit that of the interpreter, because it is the same crate. One test compares it.
3. On cards and in pages `mosaic_3d/tests/same.rs` has the limits. In a browser a few of its scenes run through the module, as `mosaic_gpu/tests/web.cjs` does.

# C Steps

Each works by itself. "We" are those of this computer. Lines are estimates, without tests. The generators belong to the cloud's engineers: we can hand in new
files, and they need to change only what is in **bold**. Whoever changes `mosaic.h` takes `MOS_INTERFACE` 20.

| | What works after it | Files and lines | Who |
| --- | --- | --- | --- |
| 0 | `in_background` on the shared branch, in the interpreter | `local/background-2` | Coordinator |
| 1 | Chains are found, and other works get a better message | `mosaic_ir/src/chain.rs`, new, 180 | We |
| 2 | Native programs run chains on another thread, on the processor. The window goes on | `mosaic_c/src/code/chain.rs`, new, 220, after `externs/later.rs`, and in its runtime `mosaic/kernel.h` and `chain.c`, new, 70. **`code/task.rs` 30, `code/kernel.rs` 60, `runtime/include/mosaic/base.h` and `src/base.c` 2**. The library stays as it is. For `async computed` also `Known` and `func.once`, whose simplest answers are right (`background-2.md`) | We, cloud looks |
| 3 | Pages run chains in slices | `mosaic_js/src/code/chain.rs`, new, 140, `runtime/src/chain.js`, new, 70. **`code/tasks.rs` 15** | We, cloud looks |
| 4 | Native chains on the card, for whole numbers | `mosaic_compute`: lists that are lent, 120. `mosaic_gpu`: a context without the renderer, 25. `mosaic_rt/src/kernels.rs`, new, 260. **`mosaic_rt/Cargo.toml` 3, `mosaic_rt/src/stop.rs` 3, `mosaic_shell/src/gpu.rs` 10, `mosaic.h` 25, `mosaic_c/src/whole/library.rs` 15**: the feature, `-framework Metal`, and the new crates in `CRATES`, or a change in them makes no new library | We |
| 5 | Chains on the card in pages | `web/compute.js`: two exports. `chain.js` 100 more. **`mosaic_js/src/output.rs` 20** for a second file | We |
| 6 | `uint8`, `bool`, enums on the card | `mosaic_c/src/code/chain.rs` 80, `mosaic_compute` 60 | We |
| 7 | The card keeps lists between chains | `kernels.rs` 80, `chain.js` 30 | We |
| 8 | Kernels with `float` on the card | `within`: `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_prove`, chapter 17, 200 | We |
| 9 | Lists of numbers, then of structs of numbers, as typed arrays in pages | **`mosaic_js` with its runtime, large** (`cores.md`, step 12) | Cloud |
| 10 | Native programs show scenes, painted on the processor | `mosaic_c/src/views/numbers.rs`, new, 160. **`views/nodes.rs`, `style.rs` 30, `mosaic_rt/src/convert.rs`, `scene_api.rs`, `events.rs` 100, `whole/library.rs` 10** | We, cloud looks |
| 11 | On the card of the window | `gpu/src/renderer.rs`, `mosaic_space`; **`mosaic_shell/src/gpu.rs` 10** | We (step 6 of `space.md`) |
| 12 | Pages show scenes | `crates/mosaic_space_web`, new, 200. `runtime/src/space.js`, new, 250. **`css/form.rs`, `css/layout.rs`, `css/web.rs`, `code/view/element.rs` 100, `mosaic_tools/src/build/web.rs` 60** | We, cloud looks |
| 13 | Terminals, a third module without WebGL, first pictures from the build | `tui` and the above | Later |

**The least that the cloud's engineers do themselves** for A: look at steps 2 and 3, about 110 changed lines in files that exist, and about 75 in steps 4 and 5. Step 9 is theirs alone, helps every
page with lists of numbers, and needs none of the others. Steps 1 to 3 can begin when step 0 is done, and 10 when `local/space` is joined.
Ours in 4, 8 and 12 (`mosaic_compute`, `within`, the crate for pages) can begin now.

# D What others do

By memory, not looked up. **Futhark** gives C code whose arrays stay on the card, and one calls a function to get the values. **Halide** has one buffer with two marks, which side
is newer, and copies when told. **SYCL** copies when an accessor for the processor is made, which waits. **Taichi** has fields that live on the card, and `to_numpy()`. **Slang** only
makes texts for all places. All of them have a word for "bring it here". Ours is the `await`, and what is between two kernels has no name in the program.

# E Not tried, and not sure

- The renderer as WebAssembly was built (`opt-level` "z", and "s" for the 89 kB), but not run in a browser. It has no hits, drags or pins yet, and stands on
  `local/space` with three files changed in a copy (`wasm/tree.diff`): the painter for the processor and the decoders became parts that one can leave out.
- Native chains: only by hand, with a stand-in for the library's threads, on Linux, on the processor. No generator writes them yet, and no chain of a built program
  has run on a card. Metal, Windows, Android, iOS: nothing here ran there. `_Thread_local` needs another word with older compilers of Microsoft.
- `float32` with Metal: `gpu.md` says it is equal. Cards may take numbers below 1.2e-38 for 0, and the tests of edges that `local/cuda` has should run there first.
- Times in a page come from one browser and one card. Those for structs vary by a factor of four, and I don't know why.
- How large the texts of a kernel are, and what a finished library with all parts costs a program that uses none.
- That everything is opened and compiled before a window changes to the card is read in `mosaic_shell`, not tried in a window. Mesa and other systems weren't
  measured. My kernel takes longer to compile than most. Texts of `pixel` and effects that are compiled later must hold up a window in the same way.
- `chain::of` only sees what the optimizer leaves as one expression. With `let` in the lambda it has to follow names; loops around `over` are no chain.
