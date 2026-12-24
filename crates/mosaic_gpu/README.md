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

## How it paints

- A `Canvas` only writes down what to paint. Nearly everything is an instance of one rectangle, 48 bytes each, for one shader that computes rounded
  shapes, borders, gradients, clips and shadows. Numbers that don't fit are in a texture. So blending, textures and layers are the only reasons for
  another draw call, and a usual window takes one.
- Paths, dashes and glyphs are masks that `mosaic_paint` computes once, with the same coverage as in software. They stay in an atlas until nothing has
  used them for 120 frames. Large ones are cut up, so that what is empty or solid takes no room. The same path at another whole pixel is the same mask.
- Shadows of upright shapes are nine pieces of a small blurred mask. Images up to 128 pixels are in an atlas, larger ones have textures of their own; both
  are sent in the size in which they are seen, which is `mosaic_paint`'s own choice of a smaller version.
- Layers go side by side into two textures, one for odd and one for even depths, all layers of a depth in one pass. A layer that doesn't need to be one is
  painted directly.
- What blurs or blends with its backdrop interrupts the pass for a copy of what is there. Blurs work on smaller copies: a whole window blurred by 30
  pixels touches 5% as many pixels as it has.
- Only what changed is painted: rectangles become disjoint, few enough to be worth it, and larger where a blur would otherwise be cut. The buffers of
  windows are of different ages, so the last frames count too. Where buffers forget, the picture is kept in a texture.
- Nothing is allocated or sent when a frame is like the one before, and only instances are sent when things move.

## Devices

`Device` is what lies underneath: buffers, textures, pipelines and passes, with depth, multisampling, mipmaps, indices and large numbers for shaders and
3D views. `gl` implements it for OpenGL ES 3.0, OpenGL 3.3 and WebGL 2 with one set of shaders. It loads its 67 functions by name and needs no extension,
but uses those for resets and for painting on 16-bit numbers.

| System | Context | Where |
| --- | --- | --- |
| Linux, BSD | EGL: OpenGL ES 3.0, else OpenGL 3.3, for X11 and Wayland | `window/egl.rs` |
| Windows | ANGLE if the program brings `libEGL.dll`, else WGL with OpenGL 3.3 | `window/wgl.rs` |
| Browsers | WebGL 2, with `web/gl.js` in the page | `window/web.rs` |
| macOS, iOS | None yet. `window/metal.rs` says what a device for Metal has to do | |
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

With a part of a frame's name as an argument, the example paints that frame a thousand times without a driver, for profilers.

What it adds to a program with the software renderer, at `opt-level = "z"`, with fat LTO, one codegen unit, `panic = "abort"`, stripped, with everything of
`Painter` in use, but without `mosaic_shell`:

| | Without | With | Difference |
| --- | ---: | ---: | ---: |
| Linux x86-64 | 407,792 | 534,248 | 126,456 |
| WebAssembly | 93,922 | 222,529 | 128,607, compressed 57,679 |

## Tests

`cargo test -p mosaic_gpu` needs a driver for OpenGL, which may be Mesa's software (`apt-get install libegl1 libgl1-mesa-dri`); without one, tests say
`skipped`. For Windows they run in Wine, in an X server with GLX.

| Test | What it does |
| --- | --- |
| `pictures` | Compares all scenes of `mosaic_paint` and random pictures with the software renderer |
| `frames` | Paints parts of windows, counts allocations, loses the context |
| `device` | Uses what 3D views need |
| `torture` | Compares random sequences of all calls, with awkward numbers. What is wrong is made as short as possible and printed |
| `limits` | Full atlases, thousands of clips and layers, all sizes, NaN, a context lost at any call, leaks over thousands of frames |
| `x11` | Changes the size of a window before the program knows. Needs `Xvfb` |

`torture` and `limits` check for errors after every call of OpenGL, fill new textures with noise, and refuse what other drivers might. Variables:

- `MOSAIC_RANDOM=100000` takes more pictures, and `MOSAIC_FIRST=5000000` other ones. One alone is
  `MOSAIC_FIRST=<number> cargo test -p mosaic_gpu --test torture one_picture -- --ignored --nocapture`.
- `MOSAIC_FRAMES=10000` looks for leaks for longer.
- `MOSAIC_PICTURES=<folder>` saves what is painted.
- `GALLIUM_DRIVER=softpipe` takes another renderer of Mesa, and `MESA_GLES_VERSION_OVERRIDE=2.0` makes it use OpenGL 3.3.

In a browser, with as many random pictures as the last argument says:

```sh
RUSTFLAGS="-C target-feature=+simd128" cargo build --release -p mosaic_gpu --example web --target wasm32-unknown-unknown
node crates/mosaic_gpu/tests/web.cjs target/wasm32-unknown-unknown/release/examples/web.wasm 1000
```

The mean difference over the random pictures is 0.006 of 255. These differences remain:

- A line exactly between two pixels may fall on the other one.
- Corners of shapes hardly larger than a pixel differ by up to 25 of 255.
- Blurs differ by up to 5 of 255, and by more where a strong one mixes very different colors: both renderers approximate it.
- Corners whose radii don't fit are only right if they were made with `RRect::with_radii` or `uniform`, which make them fit.
- Outlines longer than about a million pixels are turned a little by the software renderer if they are rotated, and not here.

No real graphics processor has run this yet, only llvmpipe and SwiftShader. Look at one from every vendor first: gaps between neighboring shapes, text while it
moves, resizing, sleep and wake (the context may be lost), two displays, and the energy it takes.
