# mosaic_gpu

Paints with a graphics processor what `mosaic_paint` paints without one. `Canvas` implements the same `Painter`, so programs don't notice which one
they have, and the software renderer defines what is right.

```rust
let gpu = unsafe { Gpu::new(display, handle) }?;               // handles of raw-window-handle, or Gpu::offscreen()
if gpu.info().software { /* mosaic_paint is faster */ }
let mut window = unsafe { Window::new(&gpu, handle, width, height) }?;
window.paint(width, height, &changed, &mut |p| scene.paint(p))?;  // Err(Lost): make both again
```

Programs with `mosaic_shell` use its feature `gpu`: `mosaic_shell::gpu::Graphics` does this and goes back to pixels when it doesn't work.

Loading a driver and compiling the shaders can take half a second. `Prepared::new` does both on any thread, and `Gpu::prepared` uses the result, so that
`mosaic_shell` can open windows with pixels at once and change them when it is done. With Metal the result is the graphics processor itself; with OpenGL it is
the compiled programs, if the driver gives them away. On a computer with two graphics processors each may have another driver, so it is told whether
windows are those of X11 or of Wayland.

## How it paints

- A `Canvas` only writes down what to paint. Nearly everything is an instance of one rectangle, 48 bytes each, for one shader that computes rounded
  shapes, borders, gradients, clips and shadows. Numbers that don't fit are in a texture. So blending, textures and layers are the only reasons for
  another draw call, and a usual window takes one.
- Paths, dashes, glyphs and the rare shapes whose corners are too large for them are masks that `mosaic_paint` computes once, with the same coverage as in
  software. They stay in an atlas until nothing has used them for 120 frames. Large ones are cut up, so that what is empty or solid takes no room. The same
  path at another whole pixel is the same mask.
- Shadows of upright shapes are nine pieces of a small blurred mask. Images up to 128 pixels are in an atlas, larger ones have textures of their own; both
  are sent in the size in which they are seen, which is `mosaic_paint`'s own choice of a smaller version. Those whose pixels stay hard when they are
  enlarged are in a second atlas, because the texture decides how it is read.
- Layers go side by side into two textures, one for odd and one for even depths, all layers of a depth in one pass. A layer that doesn't need to be one is
  painted directly.
- What blurs or blends with its backdrop interrupts the pass for a copy of what is there. Blurs work on smaller copies: a whole window blurred by 30
  pixels touches 5% as many pixels as it has.
- Shaders of the program (`draw` with `pixel`, and `effect`: `Painter::computed` with `runner: &SHADERS`) paint on a sheet before the rest, and what they gave
  is painted like a large picture, with clips, edges and layers. Effects run in the middle, because they look at a copy of what is behind them. Shaders are
  compiled when they are first used, on the thread that paints, and stay until nothing has used them for 1000 frames. If the device refuses one, the
  processor computes the pixels, but an effect changes nothing, and `Renderer::refused` says why. After `Renderer::watch`, `Renderer::stops` gives the
  stops of functions, one for every 8 by 8 pixels at most: this paints twice, so it is for developing.
- `Canvas::texture` paints a texture of the same device among all of this, for 3D views.
- Only what changed is painted: rectangles become disjoint, few enough to be worth it, and larger where a blur would otherwise be cut. The buffers of
  windows are of different ages, so the last frames count too. Where buffers forget, the picture is kept in a texture.
- Nothing is allocated or sent when a frame is like the one before, and only instances are sent when things move.

## Devices

`Device` is what lies underneath: buffers, textures, pipelines and passes, with depth, multisampling, mipmaps, indices and large numbers for shaders and
3D views. `gl` implements it for OpenGL ES 3.0, OpenGL 3.3 and WebGL 2 with one set of shaders. It loads its 69 functions by name and needs no extension,
but uses those for resets and for painting on 16-bit numbers. `metal` implements it for macOS and iOS. `build.rs` translates the same shaders for it, so there is
only one version of them to change, and the system compiles them when they are first used. `vulkan` implements it for Linux and Windows, from version 1.3 on.
It is only there with the feature `vulkan`, and only used if `MOSAIC_RENDERER=vulkan` is in the environment, for pictures that aren't shown. Its shaders are
`src/shaders/packed.spv`: after each change of a shader, `python3 ci/spirv.py <folder with glslang, spirv-opt and spirv-val>` writes that file again, and a
test says when somebody has forgotten it.

| System | Context | Where |
| --- | --- | --- |
| Linux, BSD | EGL: OpenGL ES 3.0, else OpenGL 3.3, for X11 and Wayland | `window/egl.rs` |
| Windows | ANGLE if the program brings `libEGL.dll`, else WGL with OpenGL 3.3 | `window/wgl.rs` |
| Browsers | WebGL 2, with `web/gl.js` in the page | `window/web.rs` |
| macOS, iOS | Metal, in a `CAMetalLayer` inside the layer of the view | `window/metal.rs` |
| Android | The code for EGL compiles, but nobody has tried it | |

Another device implements the trait, adds its language to `Shader`, and is chosen in `window/mod.rs`.

## Numbers

`cargo run --release -p mosaic_gpu --example bench`: the window of `mosaic_paint`'s benchmark, 1920 by 1080 with 60 cards and 400 pieces of text. Overdraw is
painted pixels per changed pixel, not counting the background, which becomes a clear. Times are those of this crate alone, without a driver, on one
busy core.

| Frame | Draw calls | Passes | Instances | Bytes sent | Overdraw | Blurring | Processor time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| The first | 1 | 1 | 5,584 | 277,892 | 1.34 | | 0.48 ms |
| The same again | 1 | 1 | 5,584 | 0 | 1.34 | | 0.12 ms |
| A list scrolls | 1 | 1 | 721 | 34,608 | 0.18 | | 0.05 ms |
| One card changes | 1 | 1 | 78 | 0 | 1.39 | | 0.04 ms |
| A box moves | 1 | 1 | 134 | 6,432 | 1.69 | | 0.04 ms |
| All at half opacity | 2 | 2 | 5,585 | 0 | 3.34 | | 0.11 ms |
| All blurred by 6 pixels | 5 | 5 | 5,585 | 0 | 2.34 | 0.75 | 0.13 ms |
| All blurred by 30 pixels | 5 | 5 | 5,585 | 0 | 2.34 | 0.05 | 0.12 ms |

With Metal on an M1 Max, the same frames take 0.10, 0.04, 0.04, 0.04, 0.11, 0.13 and 0.13 ms of the processor, from *the same again* on, of which this crate
needs 0.09, 0.03, 0.03, 0.03, 0.10, 0.09 and 0.09 ms. That was the same in three runs, while other programs were busy.

Whole frames there, until the graphics processor is done, next to `mosaic_paint`. Medians in milliseconds of the second of two runs, which hardly differed, on
a computer that was busy with other things. At 3840 by 2160 there are four such windows side by side:

| Frame | 1920 x 1080, Metal | `mosaic_paint` | 3840 x 2160, Metal | `mosaic_paint` |
| --- | ---: | ---: | ---: | ---: |
| Everything | 0.69 | 2.41 | 1.73 | 11.53 |
| A list scrolls | 0.33 | 0.11 | 0.50 | 0.30 |
| A box moves | 0.31 | 0.09 | 0.41 | 0.18 |
| All at half opacity | 0.85 | 4.15 | 2.00 | 16.27 |
| All blurred by 30 pixels | 0.99 | 9.72 | 3.27 | 42.22 |

The first use of a graphics processor takes about 30 ms on that computer, nearly all of it in the system's search for one. The very first time that a
program runs, compiling the shaders adds about 170 ms, and 270 ms at the first blur; then the system keeps them.

With a part of a frame's name as an argument, the example paints that frame a thousand times without a driver, for profilers.

With OpenGL on an RTX PRO 6000 Blackwell Max-Q (driver 580.159.04) and a Xeon w5-2465X, 25 December 2026. Middle values of 60 frames, 60 in a second, in
milliseconds: the processor until the driver has everything (commands), the card by its own clock (`GL_TIME_ELAPSED`), and `mosaic_paint` with one thread, in
turns. The program had 12 threads with low priority and at most a third of the card. The system saw the card at 345 of 2,280 MHz in the middle for the small
window, and at 1,102 for the large one, but mostly between two frames: at which clock it worked isn't known.

| Frame | 1920 x 1080: commands | The card | `mosaic_paint` | 3840 x 2160: commands | The card | `mosaic_paint` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| The same again | 0.38 | 0.013 | 3.86 | 1.11 | 0.058 | 16.9 |
| A list scrolls | 0.17 | 0.0033 | 0.29 | 0.41 | 0.0033 | 0.48 |
| One card changes | 0.17 | 0.0035 | 0.16 | 0.40 | 0.0035 | 0.35 |
| A box moves | 0.17 | 0.0033 | 0.44 | 0.42 | 0.0039 | 0.43 |
| All at half opacity | 0.52 | 0.030 | 4.95 | 1.30 | 0.12 | 21.7 |
| All blurred by 6 pixels | 0.76 | 0.074 | 13.2 | 1.25 | 0.24 | 84.4 |
| All blurred by 30 pixels | 0.72 | 0.072 | 12.2 | 1.28 | 0.32 | 64.0 |
| A bar that blurs what is behind it | 0.76 | 0.041 | 4.32 | 1.28 | 0.14 | 19.0 |

So small changes cost the processor about the same with both, and whole windows, layers and blurs cost it 6 to 70 times less with a card. The spreads, frames
without a pause and starts at 3840 by 2160 are in [`bench/machines`](../../bench/machines/linux-xeon-w5-2465x.md).

Ten starts there with a window of 1920 by 1080 (`--example bench start`). Times in milliseconds, memory in MB after the first blur:

|  | Another thread | Connecting | First frame | First blur | Memory in MB, its own part | On the card |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| The card, and its driver has kept nothing |  | 285 | 3.45 | 233 | 130, 129 | 53 |
| The card, and its driver has kept the shaders |  | 80.2 | 3.65 | 3.96 | 52, 52 | 53 |
| The same, prepared by a thread: nothing was kept | 536 | 42.2 | 3.53 | 5.76 | 119, 118 | 53 |
| Prepared by a thread, and the shaders were kept | 102 | 36.8 | 3.42 | 3.97 | 55, 54 | 53 |
| `mosaic_paint` |  |  | 6.93 | 14.5 | 20, 19 |  |

`--example effect` paints `examples/glass.mos` at 1920 by 1080, where functions of the program compute most pixels. In milliseconds, on the same machine:

|  | Least | Middle | By the clock of the card |
| --- | ---: | ---: | ---: |
| The interpreter, one thread, everything | 3,752 | 4,013 |  |
| The interpreter, one thread, the round glass | 48.2 | 49.4 |  |
| The card, the first frame, if the driver has kept nothing | 2,214 | 3,244 |  |
| The card, the first frame, if it has kept the shaders | 19.0 | 28.4 |  |
| The card, everything, until it is painted | 0.12 | 0.15 | 0.079 |
| The card, the round glass, until it is painted | 0.032 | 0.032 | 0.0092 |

So an effect over a whole window needs a card, and its first frame takes 2 to 3 s once, until the driver has compiled the shaders. The first frames are from ten
starts for each row, and everything until it is painted from 21. Programs that `mosaic build` makes weren't measured.

What it adds to a program with the software renderer, at `opt-level = "z"`, with fat LTO, one codegen unit, `panic = "abort"`, stripped, with everything of
`Painter` in use, but without `mosaic_shell`:

| | Without | With | Difference |
| --- | ---: | ---: | ---: |
| Linux x86-64 | 407,792 | 534,248 | 126,456 |
| macOS arm64 | 402,608 | 520,448 | 117,840 |
| WebAssembly | 93,922 | 222,529 | 128,607, compressed 57,679 |

## Card or processor

Today `mosaic_shell` changes every window to the card as soon as that is ready. By these numbers it should do this instead:

- **Begin with `mosaic_paint`**, as it does. Its first frame takes 7 ms, and connecting to a card 80 to 285 ms.
- **Get the card ready when a window needs it**: when frames of `mosaic_paint` took more than a quarter of the time between two pictures (4 ms at 60 Hz) several
  times, or when there is an effect, a 3D view or a blur. Every other window saves 35 MB of memory (100 if the driver had to compile), 53 to 125 MB on the card,
  and 0.1 to 0.5 s of another thread at each start. It still has each picture in time, though a whole one takes up to 4 ms of the processor instead of 0.4.
- **Change while nothing moves.** The thread that paints still needs about 40 ms to connect, which is two or three pictures.
- **Never take an emulated card**, as it does.

## Tests

`cargo test -p mosaic_gpu` needs a driver for OpenGL, which may be Mesa's software (`apt-get install libegl1 libgl1-mesa-dri`); without one, tests say
`skipped`. For Windows they run in Wine, in an X server with GLX. On a Mac they use Metal, and `MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1` lets the system check
every call and every access of a shader. For iOS they run in a simulator that has been started:

```sh
CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUNNER="xcrun simctl spawn booted" cargo test -p mosaic_gpu --target aarch64-apple-ios-sim --lib --tests
```

| Test | What it does |
| --- | --- |
| `pictures` | Compares all scenes of `mosaic_paint` and random pictures with the software renderer |
| `frames` | Paints parts of windows, counts allocations, loses the context |
| `device` | Uses what 3D views need, and textures of the program among other views. With Mesa it looks whether freed memory is given back |
| `programs` | Compares functions as shaders with the interpreter: clips, layers, turned, effects, stops, refused shaders. `programs.glsl` has the texts for browsers, and `MOSAIC_BLESS=1` writes it again after `mosaic_shader` has changed |
| `prepared` | A graphics processor that another thread got ready paints the same |
| `sessions` | Programs in the interpreter with drawings that have `pixel` show the same with a card |
| `torture` | Compares random sequences of all calls, with awkward numbers. What is wrong is made as short as possible and printed. Nothing old may be seen: pictures after others in white, black and faint colors are the same to the last bit |
| `limits` | Full atlases, thousands of clips and layers, all sizes, NaN, pictures longer than a texture, a refused shader, a context lost at any call, memory after huge frames, leaks over thousands of frames |
| `vulkan` | All of these but `prepared` again, with the device for Vulkan. Without a driver it takes SwiftShader from Chrome |
| `windows` | On macOS and iOS, without showing any: two windows that change their size, have none, and miss frames show the newest picture |
| `x11` | Changes the size of a window before the program knows, also with OpenGL 3.3, and prepares the driver that windows have. Needs `Xvfb` |

`torture` and `limits` check for errors after every call of OpenGL, fill new textures with noise, and refuse what other drivers might. Variables:

- `MOSAIC_RANDOM=100000` takes more pictures, and `MOSAIC_FIRST=5000000` other ones. One alone is
  `MOSAIC_FIRST=<number> cargo test -p mosaic_gpu --test torture one_picture -- --ignored --nocapture`. With `MOSAIC_RANDOM=<count>`, it is painted once more
  after that many before it, which shows whether something of them stays behind.
- `MOSAIC_FRAMES=10000` looks for leaks for longer.
- `MOSAIC_PICTURES=<folder>` saves what is painted.
- `GALLIUM_DRIVER=softpipe` takes another renderer of Mesa, and `MESA_GLES_VERSION_OVERRIDE=2.0` makes it use OpenGL 3.3.
- `VK_ICD_FILENAMES` chooses the driver for Vulkan, and `VK_LAYER_PATH` says where the validation layer is. If that is there, everything that it says is a
  failure.

In a browser, with as many random pictures as the last argument says:

```sh
RUSTFLAGS="-C target-feature=+simd128" cargo build --release -p mosaic_gpu --example web --target wasm32-unknown-unknown
node crates/mosaic_gpu/tests/web.cjs target/wasm32-unknown-unknown/release/examples/web.wasm 1000
```

The mean difference over the random pictures is 0.006 of 255 with Mesa, and 0.027 with Metal. These differences remain:

- Graphics processors blend colors that aren't rounded yet, so that one channel in 40 is off by 1. Mesa rounds them before, as the software renderer does.
- A line exactly between two pixels may fall on the other one.
- Corners of shapes hardly larger than a pixel differ by up to 25 of 255.
- Blurs differ by up to 4 of 255: both renderers approximate it.

The real graphics processors that have run this are that of an M1 Max and an RTX PRO 6000 of NVIDIA, the second one without a window. The others were llvmpipe,
SwiftShader and the simulator of iOS. Look at one from every vendor first: gaps between neighboring shapes, text while it
moves, resizing, sleep and wake (the context may be lost), two displays, and the energy it takes.
