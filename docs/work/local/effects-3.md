# Effects, part 3: `pixel` and effects in C
Status: joined
Updated: 2026-12-25 11:12 UTC
Paths: `mosaic_c`, `mosaic_rt`, one function in `mosaic_shader`, `tests/pixels/behind.mos` of `mosaic_js`, `docs/design/gpu.md`, and this report

## WebGL on a graphics card
Asked for in `effects-2`, and tried once, for 29 seconds: the headless browser of the page tests with `--use-angle=metal` in the place of `--disable-gpu`, on an Apple M1 Max. WebGL called itself "ANGLE Metal Renderer: Apple M1 Max". Each page was opened a second time without WebGL, where `pixel` runs as JavaScript, which the tests of `effects-2` compare with the interpreter.

- `tests/pixels/shapes.mos` in three states, in a development and a release build: all seven drawings are at most 1 of 255 away from JavaScript, and that in at most 24 pixels of a drawing.
- `examples/glass.mos` at 900×620, a release build, before and after "Next song": at most 1 of 255 away, in 672 of the 32,400 pixels of the round glass or fewer, and in 27 of 558,000 of the evening or fewer.
- Stops are told in the console in the development build, with their places. Nothing else is said there, and nothing in the release build.
- The shader of the sky, for which the browser needs more than 7 minutes without a card, is no problem with one.
- Time to paint everything in `glass.mos` anew at 1920×1080, in a development build, until the second frame after it. Each shader runs twice there, because the first run looks for stops. The load average was about 70, from others.

| | least | middle | most |
|---|---|---|---|
| WebGL on the card, 200 times | 13.6 ms | 20.6 ms | 41.6 ms |
| JavaScript, 4 times | 2,008 ms | 2,031 ms | 2,046 ms |

## Done
Native programs paint `pixel` and effects. The processor's half is tested, the one for graphics cards only compiles (see *To go on*). Until now a drawing with `pixel` was painted in squares of 1 px, and an effect not at all.

- **The shader** of a drawing is a constant in the program: Metal for systems of Apple, GLSL for all others, and none is translated when the program starts.
- **The same function in C** is the text of the shader too, from `mosaic_shader` in its form for CUDA, with a few words replaced (`mosaic_c/src/views/pixel.rs`). So it computes with 32 bits, stops where a card stops, counts the rounds of loops, and only gets the numbers that a card gets. The library calls it after the drawing was painted and on several threads, for which nothing of the instance has to be kept.
- **`layer.at`, `image.at` and `image.value`** ask the library (`mos_sight_behind`, `mos_sight_picture`, `mos_sight_value`), which mixes pixels as for the interpreter. `image.values` makes a picture of numbers (`mos_image_values`).
- **Stops**: such pixels are magenta in a development build, and the program says each place once: ``int.divide_by_zero: `pixel` stops here for some pixels, which are magenta, at shapes.mos:28``. In a finished program they are clear, and nothing is said.
- **An effect is painted again** when something changes that its `pixel` reads. The generator had looked at `paint`, which is empty for effects.
- `canvas.clip` couldn't be translated to C: the generator only knew the name that it had before `clip_rect` and `clip_path`.
- `docs/design/gpu.md` and the README of the C runtime say how it works.

## How it was tested
On an Apple M1 Max, with the shared branch until `dcc1c2a2` taken in. All pictures are painted by the processor, without windows.

- `mosaic_c`, `programs`, `pixels`: 2 of 2. They compare pictures of native programs with the interpreter, in two states each: `shapes.mos` as a development build, a finished one, and with the sanitizers for addresses and undefined behavior; `behind.mos` and `layers.mos` as a development build and with the sanitizers. At most 2 of 255 may differ.
- `examples/glass.mos` is the same as in the interpreter, within these 2 of 255. In one picture of 800×600, 773 of 480,000 pixels differed, one of them by 2 and the others by 1.
- `mosaic_c`: `lib` 18 of 18, `driver` 3 of 3. `mosaic_shader`: 8 of 8. `mosaic_rt`: `lib` 32 of 32, `layout` 2 of 2, `programs` 8 of 8, `core` 6 of 7 (see *For others*).
- `mosaic_js`, `pixels`, in a headless browser without a card: 4 of 4, with the changed `behind.mos`.
- `mosaic_rt` compiles for WebAssembly and with `gpu`. Neither was run.
- The C of the drawings in these tests has no warnings of its own with clang and with gcc for Windows, `-Wall -Wextra`. What gcc still says there is about `paint` and `arrange` of ordinary drawings and layouts, and about constants.
- One picture of `glass.mos` at 1920×1080, C with `-O2`: 0.53 to 0.86 s for the whole run of the program, 0.51 s of it computing, on one thread.
- Not run: `blocks`, `kernels`, `random` and `tasks` of `mosaic_c`, other systems than macOS, and anything in a window.

## To go on
- **On a graphics card, a native program doesn't say where `pixel` stops.** The pixels are magenta. `Renderer::stops` in `mosaic_gpu` knows the places, but nothing in `mosaic_shell` asks it. The numbers that it gives are the ones that `mos_shader.stops` has.
- A native program in a window with a card is not tried, because no windows are opened here. The texts are the ones that the tests of `mosaic_gpu` run.

## Questions
None.

## For others
- **`MOS_INTERFACE` is 12**: 9 is in `moments-2`, 10 in several branches, and 11 in `library-2-grid`.
- **A picture that only an expression in a view has is never shown in native programs**: `Image(image.pixels(colors, width: 2))`. The program ends its owner right after `mos_set_image`, and the library forgets the picture. The same without my changes (`5ea57bc9`). It works if the picture is in a `computed`, which is what `behind.mos` does now. A string given to the library changes owners, a picture doesn't. `background: .picture(…)` has the same problem, and by its code also `canvas.image`, which I haven't tried.
- `mosaic_shader`, of the eighth machine: one new function, `translate_pixel`, which gives the function of a `Pixel` by itself in any language. Nothing else changed there.
- `mosaic_c/src`, of the cloud: the new module `views/pixel.rs`; `views/gesture.rs` and `views/codes.rs` call it; `views/themed.rs` and `views/site.rs` let it read tokens and cells; `code/intrinsic.rs` has `image.values`; `file.rs` includes `<math.h>` for shaders; `context.rs` and `views/build.rs` know the new names `pixel` and `shader`. `mosaic_c` depends on `mosaic_shader` now, and `mosaic_rt` with `gpu` on `mosaic_gpu`.
- `mosaic_c/tests`: the pictures of programs with `pixel` may be 2 of 255 away from the interpreter, which computes with 64 bits. All others still have to be the same. `Native::build_with` takes a `Kind`.
- Red without my changes as well, compared with `dcc1c2a2` alone, with the same tests.
  - `mosaic_c`, `programs`: `album`, `checkout` and `invite_row` (`export.private_type`), `board`, `calendar`, `sheet`, `settings`, `gallery`, `gallery_choices`, `gallery_dates` and `gallery_panes` (the C has `mos_node_named(f->root, self)` where there is no `self`), `chat`, `player`, `gallery_fields` and `kernels`. `glass` was red as well, and isn't any more.
  - `mosaic_c`, `golden`: `views.c` isn't up to date (`ligatures` in `Font`). `compilers`: gcc for Windows misses braces in the program of the library.
  - `mosaic_rt`, `core`, `order`: line 276, a pointer at 0 instead of 16. It came with the commits after `cb6c4f8d`.
- **Still red, and not seen before**: `mosaic_c`, `std`, `functions_of_the_library`. It used to end at `image.values`, before it compared anything. Now it compares, and only `zone_offset` is wrong: `fake_scene.c` always answers one hour, and the interpreter 0. I haven't changed either.
