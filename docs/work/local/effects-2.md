# Effects, part 2: `pixel` and effects in browsers
Status: working
Updated: 2026-12-25 09:40 UTC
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

## How it was tested
@TESTS@

**Not tried:**
- WebGL on a graphics card. The browser of the page tests has none (`--disable-gpu`) and computes shaders itself.
- Safari and Firefox. As far as I know, Safari has no `filter` for a canvas. Then what is behind an effect comes there without `blur` and `backdrop_blur`.

## Questions
- May I run the same headless browser once with the graphics card, for the first point above?

## For others
@OTHERS@

## To go on
- The generator in C: `pixel`, `layer.at`, `image.at`, `image.value`, `image.values`, on `local/effects-3`.
- An effect doesn't see what is typed into a field, lines under texts, the … of a text that is cut off, what is selected, and pictures from other servers.
