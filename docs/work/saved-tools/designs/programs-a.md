# Kernels and scenes in whole programs: design A

Read at `ab4539ea9` (14:01 UTC), with `local/background-2`, `local/space`, `local/space-3d`, `local/vulkan`, `local/cuda`, and the shared branch `dd9724077` for what changed.
Trials are in `~/mosaic-work/scratch/programs-a`, on an RTX PRO 6000 Blackwell with driver 580.159.04, gcc, node 20.20.2 and Chrome. *Measured under limits, times vary*: the middle, and the least in brackets.
"By memory" is what nobody looked up. "Computed" and "estimate" are not measurements.

## 1 In short

1. **Waiting needs nothing new.** `f.over(…)` stays a pure function. `await in_background(() => f.over(…))` keeps the window free.
2. **The best list is one that is never made.** Kernels in a row become one kernel, in the program in between, for all targets. Six for a photo: 45 ms became 5.6, without a card.
3. **Painting is the first problem of a simulation, not computing.** 100,000 stars take 18 to 29 ms to move in a page, and 360 to 446 to paint. One new function of the canvas that takes a list paints them in 7.4.
4. **In C, `over` stays one call.** It asks the library whether a card does it, and has its loop otherwise. A thread of `mosaic_rt` owns the card, with a device of its own.
5. **Lists stay on the card in two ways.** The library remembers which lists it has sent or got. Inside of a work, the compiler gives lists that only kernels read another type. No other list pays anything.
6. **Pages use WebGPU through a small script** (1.2 kB with brotli in the trial), or the loop. No WebAssembly for kernels.
7. **Scenes are our renderer everywhere**: natively in `mosaic_rt`, in pages as WebAssembly that is loaded when a scene comes near the screen. The build paints the first picture into the page.
8. A program without `over` or `Scene3D` stays the same to the byte, but for the number of the interface.

## 2 What the task assumed, and isn't so

- **`await kernel.over(list)` doesn't exist and won't.** The checker says "this is a `List<int>`, not a task, so there is nothing to wait for" (tried). `cores.md` decided: "`await kernel.over(…)` isn't added; `in_background` does it". `gpu.md` 4 still shows it and has to follow.
- **The interpreter doesn't use a card.** `mosaic_interp/src/kernel.rs` is a loop over the reference. No program uses `mosaic_compute` yet, on any branch.
- **`mosaic_js` and `mosaic_c` refuse `in_background`** (`local/background-2`). Everything here that keeps a window free waits for that.
- **Few kernels may go to a card today.** Without `within` in `verify`, only those with whole numbers are the same on every card. The board has decided on `within`, and nobody has built it. The first two programs below use `float32`, so they need it.
- **Built programs never paint with a card today**: `whole/library.rs` never asks for `gpu`. The board has decided when they do (`effects-5`).

## 3 Three programs

**A simulation**, 100,000 stars, painted in each frame.

```mosaic
kernel moved(star: Star, one: Pull, two: Pull, three: Pull, dt: float32) -> Star {
  reference { … }
  verify sampled(100000) within 2
}
mount {
  while true {
    await clock.frame()
    stars = await in_background(() => moved.over(stars, sun, moon, comet, float32(0.004)))
  }
}
draw Sky(stars: List<Star>) {
  canvas.fill_circles(dot.over(stars))        // new: a list of `Dot(x, y, radius, color)`
}
```

**An editor for photos**, six kernels in a row, a new picture for each move of a slider.

```mosaic
func developed(photo: List<Light>, wish: Wish) -> List<Color> {
  let bright = curved.over(warmed.over(exposed.over(photo, wish.exposure), wish.warmth), wish.curve)
  return shown.over(contrasted.over(colored.over(bright, wish.color), wish.contrast))
}
async computed colors = in_background(() => developed(photo, wish))
```

**A product to turn around**: `ChairPage`, the first program in `space.md`, as it stands there.

What people see, and what it takes:

| | Today | With this, without a card | With a card |
|---|---|---|---|
| Stars, native | One thread computes a step in 0.24 ms. 100,000 calls of the canvas take about 8.6 ms with the painter for cards (computed), which built programs don't have yet | The same step, one call to paint | Not worth it: 0.5 to 1.7 ms there and back (computed) |
| Stars, page | 18 to 29 ms (9.8), and 360 to 446 (137) to paint | A step on flat lists 1.2 ms (a simpler one, node), painting 7.4 (3.7) | 10.1 ms (2.4) for a step with reading |
| Photo with 1.7 million pixels, native | 45 ms (40), six lists | 5.6 ms (5.3), one kernel | Not tried |
| The same with 24 million | 1,102 ms with 8 threads | 143 ms, or 105 with 8 threads | 15 ms or more, most of it to read the result, if the photo is there already (computed from the README) |
| Photo, page | 198 ms (101) for 0.4 million pixels | 136 ms (124) for 1.7 million: one kernel, flat lists, in node. Six flat lists: 219 (160) | 16.5 to 25.4 ms (10.3) for 1.7 million. Read and sent again after each kernel: 149 to 173 (86) |
| Chair, native | `program.unsupported` | 71 to 296 ms a picture on four threads (README) | 0.3 to 0.5 ms at 1080p (README) |
| Chair, page | `program.unsupported` | A picture that stands still | As native, with about 0.2 MB for the renderer |

The native numbers are from trials in C with AVX2, written like the loops of `mosaic_c`, and not from built programs. Those in pages are from pages that `mosaic build` made, where the column says "Today".

So a card isn't what the simulation needs, nor a photo of this size in a native program. In a page the photo does need it. So does a kernel that computes much for each item: with 1,000 rounds and a million items, 29.5 ms on 12 threads are 1.34 on the card (README).
For the preview of a photo alone, a `pixel` function is better still, and exists: it computes while it paints, and nothing comes back. Kernels are for the numbers: the saved file, the histogram.

## 4 Kernels

### 4.1 One kernel instead of several

A new pass, `mosaic_ir/src/opt/fuse.rs`: `k2.over(k1.over(xs, a), b)` becomes `k12.over(xs, a, b)`, whose reference is `k2(k1(x, a), b)`. The passes that are there put both bodies together. It holds if

- nothing else reads the list in between, and `k2` doesn't take it as a whole list;
- at most one of the two can stop the program, and if that is `k1`, nothing in between can stop or do anything, not even the check that lists have as many items. Otherwise another item could stop first. `opt/facts.rs` knows this for each function;
- neither has versions of its own (`impl avx2 …`), and either both may go to a card or neither;
- together they have at most 6 lists and 60 numbers.

It is right on the processor bit for bit, because C computes `float32` without contraction. In JavaScript, six lists and one kernel gave the same 1,707,200 colors. It helps in turns as well, before `in_background` can be built.

| *Measured*: 1,707,200 pixels of four `float32` | Six lists | One kernel |
|---|---|---|
| One thread, new memory for each list, two runs | 47.5 (44.9), 45.1 (40.4) ms | 5.6 (5.4), 5.6 (5.3) |
| One thread, memory that is kept | 27.8 (20.7) | 6.5 (6.0) |
| Eight threads, two runs | 51.9 (42.8), 22.2 (16.7) | 6.6 (6.0), 2.0 (1.7) |

About 20 of the 45 ms are new memory. How much threads help differed too much between the runs to say.

### 4.2 C: one place for everything

`mosaic_c/src/code/kernel.rs` writes `NAME_over` today. It stays the only thing that callers know:

```c
static R_list shown_over(L_list xs, float by, mos_at at) {
  const shown_with with = {xs.items, by};
  R_list out = R_list_new(xs.count);
  if (!mos_card_over(&shown_card, &with, xs.count, out.items)) mos_split(xs.count, shown_piece, &with);
  return out;
}
```

- `shown_piece(with, from, to)` is today's loop with lanes. One thread, several threads (`mos_split` of `cores.md` 14, a plain call until then) and the item where a card stopped all use it.
- `shown_card` is a constant: the text for this system, how many words an item has, which arguments are lists, whether results are exact, and `shown_piece`. `views/pixel.rs` does the same for `pixel` already.
- Kernels that no card may compute get neither the constant nor the question.
- `over` waits for the card. It only asks it inside of a work: in a turn the processor computes, as `cores.md` has decided. The library knows whether a work runs. A work has a thread of its own after step 11 of `cores.md`, and until then its turn takes some ms instead of hundreds. *Not chosen:* works as state machines around each kernel. They free the window before step 11, but are thrown away after it.

**Places and texts.** One for each system, made by `mosaic build`:

| System | Place | In the program |
|---|---|---|
| macOS, iOS | Metal | Metal's text |
| Linux, Windows | Vulkan (`local/vulkan`), else the processor | SPIR-V. No GLSL beside it: `Compute::new` never opens OpenGL there |
| Any of these, if the kernel has `impl cuda` and the build finds a compiler | CUDA, opened by name | PTX, 2 to 58 kB for each kernel (`cuda-b.md`) |
| Android | The processor at first | Nothing |
| Web | WebGPU | WGSL, only for kernels that may go there |

No HLSL: no device of ours runs it, and Vulkan is there on Windows.

**In the library**: a feature `compute` of `mosaic_rt`, over `mosaic_compute`. `features` in `whole/library.rs` turns it on if a kernel with `over` can go to a card, and `CRATES` gets `compute` and `gpu`. It adds 73 kB on macOS (README); Linux isn't measured. With `optimize = .size` or `.memory` it stays out: a kernel without a card is slower, but right, and Vulkan alone takes 140 MB of memory. `--explain-size` names it. `mosaic build --lib` for functions without a window has no works, so it keeps to the processor.

### 4.3 Who owns the card, and who asks

One thread, "kernels", in `mosaic_rt/src/kernels.rs`. It begins with the first list that is worth it, opens the card, and is the only one that touches `Compute`, which isn't for several threads. Whoever calls `over` gives it the arguments and waits. It never counts the owners of a list, because that isn't for several threads either.

- **Nobody polls in a window.** The thread waits for the card itself. A window that paints, a program in a terminal and a test all work the same way.
- **Its own device.** Beside kernels, a picture is done after 3.0 ms with a device for each, and after 14.2 in one queue (`gpu.md` 5, on `local/vulkan`).
- **Cancelled**: the job is dropped. Pieces of at most 6 ms that run already end, no new one begins, and nothing arrives.
- **A stop**: the card notes the least item that stopped. `shown_piece(with, i, i + 1)` computes it again, and stops with the same code, message and place. If it doesn't stop there, the processor computes the whole list. In a row of kernels, the first kernel that stopped counts, then the item.
- **A lost card, or one that hangs**: `mosaic_compute` makes lost lists again, or the processor computes them. This is built, and tested with `lose()`. After two losses, the program leaves the card alone.

### 4.4 Lists as words

**C.** The memory of a list is what the card reads, if all fields have 32 bits: `float32`, `int32`, `uint32`, `Color`, and structs of these. It goes there as it is. Everything else is written word by word by a generated function for the type.

| *Measured*, gcc -O2, one thread | |
|---|---|
| 1,000,000 structs of four `float32`: copied / turned into other numbers and back | 1.3 ms (1.0) / 4.3 (3.7) and 3.7 (3.3) |
| 1,000,000 structs with two `float32`, an enum and a color, field by field | 2.7 (2.4) |
| 4,000,000 `uint8` to words, and back | 2.0 (1.9), 2.6 (2.4) |

No type is worth another form in memory in C. Only lists of bytes could go there packed, four in a word; that is for later.

**Pages.** A list is an array of objects, and that is the problem:

| *Measured*, node | |
|---|---|
| 1,000,000 objects with four numbers into a `Float32Array` | 11.6 ms (10.3) |
| **Back into objects** | **142.9 (100)**; 100,000 of them 11.8 (8.4) |
| A step of a simulation, 100,000 objects | 5.6 (3.9) |
| The same from one `Float32Array` to another | 1.2 (1.1) |
| The same, with an object made for each item that is read | 0.9 (0.8) |

So the type decides: **if a program gives a `List<Star>` to a kernel, and `Star` has only numbers, bools, colors and enums without parts, then every `List<Star>` in that program is one typed array.** The compiler knows it everywhere, so nothing is asked while the program runs. Reading an item makes an object. This is step 12 of `cores.md`, for structs too. In the page of the stars, flat lists alone didn't help (23 ms instead of 24): the kernel itself makes objects and tuples. So kernels on flat lists have to be written with a variable for each field, as `mosaic_shader` does.

### 4.5 What stays on the card

**1. The library remembers.** It knows up to 16 lists of 64 kB or more that are on the card too: those it sent, and results it made. It is a second owner of each. So whoever changes such a list gets a copy, by the rule that lists have anyway, and what is on the card stays right. At the end of a turn, lists with no other owner are freed on both sides. So a photo is sent once for all moves of a slider, and the next step of a simulation sends nothing. In pages a `WeakMap` does the same. The only cost: a program that changes a list in place after a kernel read it copies it once.

**2. Inside of a work, the compiler knows.** A pass in `mosaic_ir` (`far.rs`) looks at locals that hold the result of `over`. If only `over`, `count` and `indices` read one, it gets the type `Far(T)`. Everywhere else the pass puts `here(x)`, and `there(xs)` where a loop begins with a list. So 20 rounds of a solver stay on the card, though they can't become one kernel. The generators get four intrinsics: `over` for such lists, `here`, `there`, `count`. What leaves a work is brought here, so a turn never waits.

| Not chosen | Why |
|---|---|
| Every list may be "not here yet", and reading looks | *Measured in C*: 4 to 20 % more in most loops, up to 70 % in one (0.056 to 0.095 ms for 100,000 items). In a page it can't work: a card answers later, and reading can't wait |
| Memory that faults when it is read | Signals, one way for each system, nothing in pages |
| Lists on the card in a cell, between works | Would save 0.5 to 1.7 ms a frame for 100,000 stars (computed). Later, if a program shows that it matters |

### 4.6 Pages

- **How a page waits.** A pass gives each work with kernels a second version that is async, as `background.rs` does already with functions. `mosaic_js` writes async functions as generators, so `over` becomes `yield* over(…)`. Only the end of the work is a turn.
- **`runtime/src/kernel.js`**, about 200 lines: WebGPU, lists that stay, stops, pieces of 6 ms so that the page can paint. The trial without pieces has 3,106 bytes, 1,198 with brotli. `mosaic_compute` as WebAssembly with `compute.js` has about 21 kB. Only pages with such a kernel get it.
- **Which one**: the loop runs for 1 ms. If the rest would take more than 8, the card gets it. Without WebGPU the loop goes on, later in workers (`cores.md` 13).
- **No WebGL 2 for kernels.** It can't read whole lists, needs rows of a texture, and is slower where it was measured (9 instead of 5 ms).
- **A lost card**: the page throws the work away and begins it again without a card. A work is pure, and nobody has seen anything of it.
- Opening WebGPU and making the first kernel took 30 to 180 ms.

### 4.7 One call for many dots

`canvas.fill_circles(dots: List<Dot>)`, with `Dot(x, y, radius, color)`, and `image.colors(colors, width:)`. Both mean what a loop means, and the interpreter does just that. *Measured* in Chrome, 100,000 stars, to paint one picture:

| | |
|---|---|
| Today: `beginPath`, `roundRect` and `fill` for each | 446 ms (137) |
| `fillRect` for each, one color | 92 (64) |
| **One call of WebGL with 100,000 instances, then `drawImage`** | **7.4 (3.7)** |

Without WebGL, the page paints them one by one. Natively, `mosaic_gpu` takes them as instances of 16 bytes instead of 48. Both names are proposals for `additions.md`.

### 4.8 What was learned about speed isn't kept

A native program begins without `memory()`. Learning takes about 1 ms for each kernel, beside the program, and the driver keeps compiled kernels itself (2 to 3 ms instead of 7 to 31). A file would be written that nobody asked for, and one interrupted measurement could keep a kernel from the card forever. `local/nvidia-choice` changes these rules right now. If a real program shows that the first second matters, `remember()` goes into its cache folder, under the card, the driver and the kernel.

### 4.9 The same results

- `mosaic run` and `mosaic test` compute the reference in the interpreter, as now. That is what a kernel means.
- **Finished programs** use a card only for kernels that are exact there (whole numbers; `+ − ×` of `float32` with SPIR-V's `NoContraction` or CUDA), or whose author wrote `within`. Nothing is compared while they run.
- **Development builds** (`--develop`) compute 1,000 items of each list on the processor too. A larger difference than allowed stops the program and names the kernel, the item, both values, the card and the driver.
- `MOSAIC_KERNELS=processor|card` chooses for a test. `card` leaves out the question whether it is worth it.
- **Tests**: `mosaic_fuzz` makes works with rows of kernels, stops in the middle, whole lists and empty ones, and compares the interpreter, C and JavaScript, each with `processor` and `card`. The golden files of programs without kernels must not change.

## 5 Scenes in native programs

- **What brings them in**: `first_scene(program)` in `mosaic_ir` (on `local/space`). Then `mosaic_rt` gets the feature `space`, and `models` if a `Model` is used.
- **What links them**: the program calls `mos_use_space()` before its first scene. It sets the one table behind the trait `Space`, by `Scene::use_space`. Without the call, the linker drops everything.
- **Numbers**: one function, `mos_set_numbers(node, slot, const float *numbers, uint32_t count)`, beside `mos_set_f32`. `mosaic_c` writes a function for each type that turns a struct, an enum, a color or an angle into numbers, in the order of `ValueKind::Numbers`: fields one after the other, the number of the case first, colors as four numbers from 0 to 1, angles in degrees. Things of a scene are nodes like all others, so `mos_node_new` and handlers stay. `Hit` and `Drag3D` are two structs of `mos_event`.
- **Who paints**: the device of the window, if the program has one, into a texture that the window then shows. Otherwise `Painter` on a thread beside the program, with `paint_until`, first with fewer pixels. In a terminal too, at most 10 times a second (`space.md`).
- **Size**, `opt-level = "s"` (report of `local/space-3d`; models from the README): the scene 95 kB, `Painter` 212, the painter for cards 60, models 218 at most (`images` has part of it already), and `gpu` 104. So 307 kB without a card, and 471 with one.
- By the board, `Scene3D` always brings the renderer for the card. `space.md` says that `optimize = .size` has none. I follow the board; that line has to change.

## 6 Scenes in pages

### 6.1 One renderer, as WebAssembly

| | With brotli | |
|---|---|---|
| **`mosaic_space`, `mosaic_3d` and `mosaic_gpu` as WebAssembly** | 150 to 180 kB (estimate), and `gl.js` 2.6 | Pictures, hits, boxes, motion and pins are the interpreter's, by the same code |
| Three.js 0.180 with its reader, hands and room | 173 kB (*measured*: 144 + 20 + 7 + 1; the reader isn't minified) | Other pictures, other materials, no `Material` or poses of ours |
| `<model-viewer>` 4.1 | 215 kB (*measured*) | One model, no scene |
| Our own renderer in JavaScript | 40 to 60 kB (a guess) | Some 5,000 lines beside 15,777 in Rust that change every day. Two of everything to keep the same |

Its own renderer in JavaScript would be the smallest. It isn't chosen because a program has to do the same everywhere, and that counts more than 100 kB that only pages with a scene load.

- `scene.wasm` comes with the compiler, like `libmosaic_rt.a`: a finished file, or built from the source of Mosaic. Its name has a hash, so a browser keeps it until the compiler changes it.
- `scene.js`, about 350 lines, is loaded with `import()` when the first scene is less than one screen away. It loads `gl.js` and `scene.wasm`. The rest of the page never waits for it.
- One WebGL context paints all scenes. Each is copied to its own flat `<canvas>`. Browsers print those, and allow only some 16 contexts in a page (both by memory).

### 6.2 The first picture is in the page

The build runs the program in the interpreter, at 390 and 1,280 px, light and dark, and writes the picture of each scene as a file. The page shows it in an `<img>` at the place of the scene, with the scene's `label`.

- **While it loads**: this picture. The canvas then takes its place. At the two widths nothing jumps; at others the picture is fitted in, so the chair may change its size a little.
- **Without WebGL or scripts**: it stays. Buttons for things with a name still work, only turning doesn't.
- **Screen readers**: an image with a name, or a group with hidden buttons for things that can be used, as `space.md` says.
- **Printed**: the last picture, or this one.
- **Size**, *measured* on three pictures of the renderer, 640 px wide: WebP 11 to 20 kB, PNG 73 to 97. We only write PNG today, so an encoder for WebP is worth its own task (about 900 lines, estimate).
- If the interpreter and the page don't agree on the number of scenes, there is no picture. Never a wrong one.

A page with one chair: 2 to 8 kB for the page and 20 for its picture. When the scene comes near: about 0.2 MB for the renderer, and the model.

### 6.3 Models are read by the build

`asset("chair.glb")` is known when the program is built. So the build can read it with `mosaic_3d` and write what the renderer needs, with textures as pictures that the browser decodes. Then a page needs neither the reader for glTF nor our decoders: about 90 kB less with brotli (computed). A second step, not tried. Models from addresses need the reader, as a second WebAssembly file.

### 6.4 Tests

- Native: the picture of the headless program is compared with the interpreter's, byte by byte with `Painter`, and with the limit `same` of `mosaic_3d` on a card.
- Pages: Chrome's picture against `Painter`'s, with the same limit, on SwiftShader and on a card. Hits, boxes and pins have to be equal.
- The page of a program without a scene stays the same to the byte.

## 7 How others do it (by memory)

- **Halide** puts each step into the next one unless told otherwise. **Futhark** joins maps in a row, and copies only at the edges of a program. Sections 4.1 and 4.5 are the same two ideas.
- **SYCL** has a type for memory and one for reading it, written by hand. Ours is found by the compiler. **Taichi** keeps fields on the card, and each read from Python is a copy.
- **Slang** makes one text for each target when it builds, and describes the arguments beside it, as `shown_card` does.
- **Three.js** paints many dots from one flat array. **`<model-viewer>`** has `poster` and `loading="lazy"`; ours makes the poster itself.

## 8 Steps

After each one everything works. "We" are the agents here, "the cloud" are the owners of the generators. Lines are estimates, with tests.

| | What | Files | Lines | Who |
|---|---|---|---|---|
| 1 | Kernels in a row become one | `mosaic_ir/src/opt/fuse.rs` | 400 | We |
| 2 | Works in place: the six things in `background-2.md` | `mosaic_js/src/code/{expr,tasks}.rs`, `runtime/src/{task,test}.js`; `mosaic_c/src/code`: `await_`, `spawn` | 700 | **The cloud** |
| 3 | `fill_circles` and `image.colors` | `std/ui`, `mosaic_paint`, `mosaic_gpu`, `mosaic_interp`, `mosaic_rt`; `canvas.js`; one intrinsic each in `mosaic_c` and `mosaic_js` | 600 | We; the cloud looks at 60 |
| 4 | `within` | Parser, checker, `Verify`, tools | 300 | Whoever has the checker |
| 5 | The card natively | `mosaic_rt/src/kernels.rs`, `Cargo.toml`, `mosaic.h`; `mosaic_c/src/code/kernel.rs`, `whole/library.rs` | 1,100 | We; the cloud looks at 250 in `mosaic_c` |
| 6 | Lists that stay there inside of a work | `mosaic_ir/src/far.rs`; `mosaic_c`, `mosaic_js` | 700 | We; the cloud looks at 200 |
| 7 | Flat lists in pages, kernels without objects | `mosaic_js/src/code`, `runtime/src/value.js` | 900 | **The cloud**, with step 12 of `cores.md` |
| 8 | WebGPU in pages. Needs 2, 4, 6 and 7 | `runtime/src/kernel.js`, `mosaic_ir`; `intrinsics.rs` | 600 | We; the cloud looks at 100 |
| 9 | Scenes natively. Needs steps 3 to 6 of `space.md` | `mosaic_rt/src/space.rs`, `mosaic.h`; `mosaic_c/src/views/{numbers,nodes,style}.rs` | 1,000 | We; the cloud looks at 350 |
| 10 | Pages with a scene that stands still | `mosaic_tools/src/build/web.rs`; `mosaic_js/src/css/{form,layout,web,finish}.rs`, `code/view/element.rs` | 450 | We; the cloud looks at 200 |
| 11 | Pages with a scene that turns | `mosaic_space/web`, `runtime/src/scene.js`; numbers in `mosaic_js/src/code/view` | 900 | We; the cloud looks at 150 |
| 12 | Models read by the build, WebP | `mosaic_3d`, `mosaic_image`, tools | 1,400 | We |

After 1, a photo is developed 8 times as fast in C. After 3, stars move smoothly in windows, and after 7 in pages. After 5, long kernels run on cards. After 9 to 11, the chair is there. **The least that the cloud has to do itself is 2 and 7**, about 1,600 lines; both are theirs already in `cores.md`. All steps together are about 9,000 lines. The number of the C interface is 20 for whatever of ours comes first.

## 9 Not tried, and unsure

- **`scene.wasm` was not built** in the time of this task. Its size is computed from `mosaic_gpu` as WebAssembly (1.24 times the native size, 0.45 of that with brotli). `scratch/programs-a/scene_web/all.sh` builds six variants.
- Fusing was tried by hand in C, not as a pass. The loops are like those of `mosaic_c`, not made by it. Kernels in a page were written by hand in WGSL.
- Nothing was tried on macOS, Windows, a phone, or a small card.
- The middle of a kernel in a page is up to four times the least. Chrome's process for the card took part of it, and I don't know how much.
- Whether the interpreter may run a program at build time whose services ask for something: `mosaic_js/src/first/visitor.rs` has rules for that, which the pictures should share.
- `fill_circles` with WebGL has slightly other edges than a canvas. The tests need a limit for it, as for `pixel`.
- For the board: whether `optimize = .size` leaves the card out for kernels, as proposed here, though it doesn't for painting. And both new functions of 4.7.
- Two kernels that both can stop aren't joined. How often that happens in real programs isn't known.
- The programs in section 3 can't be checked as they stand: `in_background`, `within` and `fill_circles` are on other branches or not there. Without these three, the first two pass `mosaic check` and build for the web.

**What was run**, in `scratch/programs-a`: `quiet ./c/words`, `./c/access`, `./c/chain2` (-O2), `chain3` and `chain4` (-O3 -mavx2; kept memory with `MALLOC_MMAP_THRESHOLD_`); `quiet node js/words.mjs` and `js/photo.mjs`; `quiet node js/page.cjs out/<page> <seconds>` for `today`, `flat`, `rects`, `dots`, `photo` (built from `mos/photo-loop.mos`), `gpu`, `gpu2` and `webp`, on the card with `--use-angle=vulkan`; `node js/weigh.cjs <files>` for sizes with brotli 11. The first runs of `gpu` and `webp` went through `small`.
