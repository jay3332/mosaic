# Effects, part 2: `pixel` and effects in browsers
Status: ready
Updated: 2026-12-25 09:59 UTC
Paths: `mosaic_js/src/code/shaders.rs`, `mosaic_js/runtime/src/{shader,effect,canvas}.js`, `mosaic_js/tests/pixels.rs` with `tests/pixels` and `tests/browser/{pixels,behind}.mjs`; small changes in `mosaic_js/src/{output,runtime}.rs`, `mosaic_js/src/code`, `mosaic_ir` (`intrinsics.rs`, `opt`), `gpu.md` and the runtime's README

## Done
- **`draw` with `pixel` in browsers**: the same shader as everywhere, from `mosaic_shader`, with WebGL 2. All drawings of a page share one context, because a page can only have about 16. Where there is no WebGL 2, or no graphics card behind it, `pixel` itself runs as JavaScript, with the same colors.
- **A pixel that stops** is magenta in a development build, and the console says once for each place why and where: `` `pixel` stops here for some pixels, which are magenta: program.panic, "too low" shapes.mos:27:22 ``. In a release build it is clear.
- **`image.values`, `image.at`, `image.value`, `layer.at`**, also with pictures in structs, tuples and lists.
- **Effects.** No browser tells a page what is behind an element. So the runtime paints that once more, from what the page says about itself: colors, gradients, pictures, borders, both kinds of shadows, round corners, clips, texts, icons, drawings, layers, turns, `opacity`, `blur`, `backdrop_blur` and `blend`. It does so again when something there may have changed, and in each frame while something moves by itself.
- **`canvas.clip`** works again on the web. The library's intrinsics have been called `canvas.clip_rect` and `canvas.clip_path` since `effects`, and the generator still knew the old name.

Found on the way and corrected:
- **Development builds never had what is meant for them.** The generator didn't ask for the runtime's part `DEV`, so these warnings never came: two items of a `for` with the same key, a place without a route, a value that doesn't fit into `storage`, and HTML of another program.
- **Pictures of numbers in `Image` and in backgrounds** were broken pictures on the web. As a text, such a picture is now its own address.
- **Computed icons were filled in release builds**: the rule for them asked for `$stroke`, a name that is shortened there.
- **Shaders of optimized programs**: the optimizer put the library's 64-bit `hypot`, `sin` and the like into `pixel`, where the graphics card has its own. That gave `gpu.unsupported` for `examples/glass.mos`. With shaders or kernels in the program, these thirteen functions now stay calls.

## Time for a frame
The example `examples/glass.mos` at 1920×1080, from `cargo run --release -p mosaic_gpu --example effect` on an Apple M1 Max, in six runs in the hour when nobody else used the machine. It wasn't quite still: Spotlight kept the load average at 15 to 25, with about 77% of the processor idle.

| | least | middle |
|---|---|---|
| Card, everything | 2.85 to 3.05 ms | 3.15 to 3.20 ms |
| Card, only the round glass | 0.28 to 0.32 ms | 0.33 to 0.38 ms |
| Card, the first frame with its shaders | 234 ms the first time, then 8.4 to 12.7 ms | |
| Processor, everything | 3,018 to 3,036 ms | 3,022 to 3,070 ms |
| Processor, only the round glass | 50.5 to 51.1 ms | 50.8 to 51.3 ms |

These are native. Browsers aren't measured.

A small program with a `draw` has 1,631 bytes of JavaScript after compression, with `pixel` in the place of `paint` 3,238, and with an effect 7,124.

## How it was tested
All in the headless Chromium of the page tests, on the Mac, while its load average was between 40 and 120.

- `cargo test -p mosaic_js --test pixels`: 4 of 4.
  - `drawings_look_the_same`: colors, pictures, values, stops, clips with a hole and effects in and over each other, in three states. With shaders and without, in development and release builds, each of the seven drawings is at most 1 of 255 away from the interpreter. This includes `clipPath`, which had never run in a browser.
  - `glass_looks_the_same`: `examples/glass.mos` without shaders. All 32,400 pixels of the round glass are equal to the interpreter's.
  - `effects_see_the_page`: an effect that changes nothing, over everything that can be behind it, against the browser's own picture of the page. At one pixel for each px, 0 and 50 of 201,600 pixels are off by more than 24 of 255, and at two 199 and 221 of 806,400: edges, by up to 57.
  - `effects_follow`: over something that scrolls and in a dialog, no pixel is off by more than 24. Over something that pulses, the effect had changed in 8 of 8 looks.
- Page tests: `platform` 31 of 31, normal and small, with a new one for `image.values`.
- `mosaic_ir`: 27 of 27 in `opt` and 34 of 34 in the crate itself. `mosaic_shader`: 8 of 8 in the crate itself.
- The other suites of `mosaic_js` pass, except for four tests that fail on the shared branch without this work too (`c5450fd`), named below. `leaving` failed once while everything ran, and passed by itself.

**Not tried:**
- WebGL on a graphics card. The browser of the page tests has none (`--disable-gpu`) and computes shaders itself.
- Safari and Firefox. As far as I know, Safari has no `filter` for a canvas. Then what is behind an effect comes there without `blur` and `backdrop_blur`.

## Questions
- May I run the same headless browser once with the graphics card, for the first point above?

## For others
- **Red on the shared branch**, in `mosaic_js`: `first::html::tests::there_and_back`; and in `views`: `scenarios` (`a_root_that_is_replaced.mos` is now the error `layout.cyclic`), `test_blocks` (three tests of `apps/notes` and one of `apps/board`), and `shows_the_same` (`files`, `dashboard`, `apps/stack`).
- **`mosaic_ir`**: `intrinsics::ON_CARDS` has the functions of the library that a graphics card has itself. The optimizer leaves their calls alone in programs with shaders or kernels, and a test in `mosaic_shader` keeps the list equal to `NATIVE`. A new entry there belongs into both.
- **`mosaic_shader`** (eighth machine): only a comment and that test.
- **Shaders without a graphics card**: SwiftShader, with which Chromium computes shaders itself, took more than 7 minutes to compile the sky of `glass.mos`, because it puts every call in its place, and the page stood still. The runtime therefore uses JavaScript there. Smaller helpers in `mosaic_shader` would help all compilers.
- **The first screen as HTML**: a program with any `draw` has none, because `canvas.js` asks for `document.fonts` at once.
- **The generator**: `Gen` has `sources` now, for places that people see. The runtime has `showPicture`, which shows a picture of numbers in the same frame, and the generator doesn't use it yet: an `Image` gets its address, which takes the browser a moment longer.

## To go on
- The generator in C: `pixel`, `layer.at`, `image.at`, `image.value`, `image.values`, on `local/effects-3`.
- An effect doesn't see what is typed into a field, lines under texts, the … of a text that is cut off, what is selected, and pictures from other servers.
