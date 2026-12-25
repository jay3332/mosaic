# mosaic_paint

Paints without a graphics card: shapes, borders, shadows, gradients, pictures, paths, glyphs, layers and blurs, into 32-bit pixels. It also defines
`Painter`, the interface to every renderer, and what is right: `mosaic_gpu` has to give the same pictures.

```rust
let mut renderer = Renderer::new();                       // keeps memory, shadows and masks from frame to frame
let mut canvas = renderer.paint(&mut pixmap, changed);    // only this part is touched
canvas.shadow(&card, &shadow);
canvas.fill_rrect(&card, &Color::WHITE.into());
```

A `Target` stands for any other memory, such as that of a window: with blue first (`Order::Bgra`), and with rows that are longer than the picture is wide.

`ParallelRenderer` does the same with several threads. The feature `png` reads and writes PNG files. There are no other dependencies.

## How it paints

- Everything with an edge becomes an outline of lines in 1/256 pixel (`path.rs`, `stroke.rs`, `border.rs`), and `raster.rs` computes from it which part of
  each pixel is covered. Equal pixels and equal rows are found on the way and painted at once, so a large box costs little more than its edges.
- A border whose edges differ in color or style (`sides.rs`, `Painter::border_sides`) is painted edge by edge, each inside the part of the frame between
  the lines from the outer to the inner corners. An edge goes on under the next one if that is solid and opaque, so no background shows between them.
- Outlines are computed in 64 bits and cut where they leave what can be painted, so a line keeps its direction however far it goes.
- `Compose` (`compose.rs`) mixes colors, gradients and pictures into the pixels, through masks if there are clips. `kernels` does that for whole rows, with
  AVX2, SSE2, NEON, SIMD of WebAssembly or without any.
- The order of the colors is chosen once, when the canvas is made. Colors, gradients and layers have it from the start, and all kernels treat red and blue
  alike. Only the rows of pictures are turned around, after they were sampled.
- Shadows of upright shapes are computed, not blurred: a gaussian over a box is a product of two integrals, and rounded corners are cut into slices.
  A few are kept.
- Pixels that a function computes (`Painter::computed`) are computed in bands, one for each thread. An effect gets a copy of what is behind it.
- Large blurs work on smaller copies, so they take less time than small ones.

The same calls give the same bytes on every system, with all kernels, in one piece or in parts, with one thread or many. So nothing here uses the math
functions of the system or fused multiplication.

## How exact it is

`tests/reference` computes exact areas and integrals slowly, and `tests/exact.rs` compares random pictures with them: shapes smaller than a pixel, corners of
all sizes, turned, skewed and mirrored, up to numbers at the limits. The largest differences found, of 255 levels for black on white:

| | Largest difference | Allowed |
| --- | ---: | ---: |
| Rectangles | 2.0 | 2.6 |
| Rounded rectangles | 3.8 | 4 |
| Borders, solid | 3.2 | 4 |
| Paths | 4.8 | 5 |
| Lines | 2.4 | 4 |
| Lines along curves | 5.7 | 12 |
| Dashes | 2.6 | 5 |
| Dashes along curves | 9.9 | 12 |
| Shapes that go millions of pixels beyond the picture | 5.7 | 6.5 |
| Shapes within two clips | 3.4 | 5 |
| Shadows | 2.7 | 3 |
| Shadows that are turned or skewed | 3.0 | 4 |
| Gradients | 0.5 | 0.75 |
| Pictures, enlarged, reduced or turned | 1.3 | 2 |
| Blurs of what is behind, up to 6 pixels | 2.0 | 2.5 |
| Stronger ones | 2.7 | 4 |

These are known:

- Coordinates are rounded to 1/256 pixel, colors to whole levels after each step.
- If parts of an outline overlap within a pixel that both only touch, their areas are added up. This shows where a line turns tighter than it is wide.
- Nothing is painted farther than 4 million pixels from the origin. Coordinates may be any numbers. What is not a number is left out.
- Dashes along curves may start up to 0.03 pixels from where they should. With more than about 200,000 dashes in sight, a line has no gaps.
- Blurs with a deviation of more than 500 pixels are painted like those with 500.

## How fast it is

`cargo run --release -p mosaic_paint --example bench` paints a window of 1920 by 1080 with 60 cards, 60 shadows and 400 pieces of text, and then single
things. With `scalar` or `sse2` as an argument, it uses only those kernels. Processor time of the best of ten runs on a very busy computer, two for the plain
kernels:

| | AVX2 | Plain |
| --- | ---: | ---: |
| The first frame | 9.4 ms | 13.0 ms |
| The next ones, all of the window | 4.7 ms | 10.2 ms |
| One card changes | 0.07 ms | 0.09 ms |
| All pixels in one color | 0.34 ms | 0.36 ms |
| in a translucent one | 0.59 ms | 4.5 ms |
| with a diagonal gradient | 2.5 ms | 23 ms |
| with a picture, enlarged | 8.3 ms | 27 ms |
| blurred by 2 pixels | 17 ms | 139 ms |
| blurred by 30 pixels | 12 ms | 29 ms |
| A rounded rectangle, 258 by 84 | 4.8 µs | 4.9 µs |
| Its border | 5.3 µs | 9.0 µs |
| Its shadow, blurred by 8 pixels, once it is kept | 14.5 µs | 32 µs |
| An icon of 24 pixels | 4.3 µs | 6.7 µs |
| A glyph of 14 pixels from its mask | 0.075 µs | 0.23 µs |

## Tests

`cargo test -p mosaic_paint --features png` runs them all. `tests/orders` paints every picture twice, with red and with blue first, and both have to be the
same.

| Test | What it does |
| --- | --- |
| `--lib` | Every part alone, and every set of kernels against the plain one |
| `canvas` | What `Painter` promises, call by call |
| `exact` | Compares random pictures with the reference. With `-- --nocapture` it says how far they are off |
| `golden` | Compares the scenes in `tests/scenes` with the pictures in `tests/golden`, byte by byte, whole and in parts |
| `robust` | Random and senseless calls: nothing panics, all kernels and all parts agree |

- `MOSAIC_RANDOM=10000` takes that many of everything in `exact`.
- `MOSAIC_BLESS=1 cargo test -p mosaic_paint --features png --test golden` stores new pictures. Look at them first. `git diff` shows which ones changed.
- `crates/mosaic_paint/tests/compare.sh <folder>` paints all scenes, lets Chromium paint them too, prints how much they differ, and puts everything into the
  folder. The `sheet` pictures there show both and the difference side by side. Needs Node with Playwright.

In WebAssembly, with Node, and on ARM, with QEMU:

```sh
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/crates/mosaic_paint/tests/wasm.cjs" RUSTFLAGS="-C target-feature=+simd128" \
  cargo test -p mosaic_paint --all-features --target wasm32-unknown-unknown
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER="qemu-aarch64 -L /usr/aarch64-linux-gnu" \
  cargo test -p mosaic_paint --all-features --target aarch64-unknown-linux-gnu
```
