# Pictures, letters and paths
Status: ready
Updated: 2026-12-25 04:54 UTC
Paths: as on the board; besides, in `mosaic_interp`, `mosaic_ir`, `mosaic_c`, `mosaic_rt`, `mosaic_js` and `mosaic_prove` only what these three things need

## Done

**`image.pixels(data, width: 2)`** (132) makes a picture of red, green, blue and alpha for each pixel, not multiplied.

- The order isn't that of the design, `image.pixels(width: 2, bytes)`: by the rule `call.order`, an argument without a name can't follow one with a name, so that call doesn't compile.
- Data that is no picture (no bytes, a width below 1, a row that isn't whole) shows nothing, like a broken file. It never stops the program.
- Two pictures of the same pixels are equal, on every target.
- The interpreter used to keep every picture it had ever shown. Now it forgets those that nobody shows, once they take more than 64 MB, so a video doesn't fill the memory.
- C: `mos_image_pixels`. The picture is there at once, so nothing flickers between two frames, and no decoder gets into the program.
- JavaScript: `showPicture` puts a `<canvas>` in the place of the `<img>`. In CSS, where a canvas can't be used, `pictureAddress` gives a PNG. Views aren't generated yet, so this part is functions of the runtime and what `CSS.md` says about them.

**`Font.ligatures`** (135) is `true`, and `false` in `font.code`. It turns off `liga`, `clig` and `calt`, as `font-variant-ligatures: none` does. In JavaScript the style sheet says it only in programs that have such a font. A canvas in a browser has no setting for it that works everywhere, so there the text is drawn in pieces, cut where a font could join signs. Text that is read from right to left stays whole on a canvas, and keeps its ligatures.

**`Path.parse(text) -> Path?`** (99) knows every command of SVG, also relative ones, numbers without spaces and flags of arcs that stick together. Arcs become cubic curves, one for each eighth. It is written in Mosaic, so it is the same everywhere and isn't in programs that don't use it. Where browsers draw a wrong path up to the mistake, this gives `none`, as our reader of icons does.

Documented in `language.md` of the design and of `mosaic docs`, chapters 5 and 12 and appendix B of the specification, `CSS.md`, and the skills `mosaic` and `mosaic-port`.

## Canvas or Blob

A frame of 1280 × 720 from a list of numbers in JavaScript, on an Apple M1 Max with macOS 26.3 while other agents were building (load 40 to 55). Medians in ms: until the script goes on, until the picture is ready, and until the frame after it is shown.

| | Chrome 159, headless | Firefox 152, headless | WebKit, a view without a window |
| --- | --- | --- | --- |
| `<canvas>` with `putImageData` | **3.3, 3.3, 16.7** | **7, 7, 9** | **5, 5, 9** |
| Canvas from an `ImageBitmap` | 4.7, 4.8, 17.0 | | |
| `Blob` of a BMP | 3.6, 13.1, 16.7 | 7, 7, 9 (31 the first time) | not shown at all |
| `Blob` of a PNG | 5.5, 12.0, 16.8 | | 18, 29, 33 |
| `data:` of a PNG | 9.0, 10.1, 16.7 | 10, 10, 11 | 18, 20, 27 |

Shown together with the next frame, Chrome doesn't tell them apart. Without its limit of frames, the first picture was shown after 3.5 ms on a canvas and 18.2 ms from a `Blob`. So it is a canvas. In WebKit without a window nothing reaches a screen, so its last number is only the next frame of the page. An empty field wasn't measured, or not kept.

Native, for the same frame in `mosaic_rt`: 2.2 to 3.5 ms for recognizing it, and 1.4 to 1.8 ms for multiplying with alpha.

## How it was tested

On an Apple M1 Max with macOS 26.3, with the builds and tests of other agents beside them (load 60 to 220). No window was opened.

| | |
| --- | --- |
| `cargo test -p mosaic_interp --features check --test library` | The new tests pass: `drawing`, `pictures_from_numbers_are_painted`, `a_new_picture_in_every_frame`, `ligatures_can_be_off`, `paths_are_read_as_icons_are`, `a_path_from_svg_is_painted`. With `MOSAIC_KEEP=<folder>` three of them write their pictures, and I looked at them. They are right |
| `paths_are_read_as_icons_are` | `Path.parse` gives the same as our reader in Rust, up to 0.02 percent of each number, for all 2,212 paths of Lucide and 4,000 random texts, of which 1,861 are no paths. In one icon half of a circle has four curves instead of five, because the numbers of `Path.parse` are more precise |
| `cargo test -p mosaic_c --test std drawing` and `cargo test -p mosaic_js --test library drawing` | The tests in `library/drawing.mos` run in C and in Node, and everything in them gives what the interpreter gives |
| `run.mjs` of the browser runtime, in headless Chrome with rolldown 1.5.1 (the project asks for 1.6.0) | `pictures from numbers` and `draw: text without ligatures` pass, and everything else but one old test, below |
| `drawText` of the runtime with JetBrains Mono, in Chrome, Firefox and WebKit | With `$ligatures: false`, `a != b -> c <= d --help` has the same pixels as when each character is drawn alone. With ligatures about 300 pixels differ |
| `cargo clippy --all-targets --no-deps -- -D warnings` | Nothing in what I changed. It stops at older lines of `mosaic_c` and `mosaic_prove`, below |

The other tests of the crates that I changed. "Last" is the shared branch of 23:40 local time with this branch in it; "earlier" is one of the two merges before it, from 22:19 and 23:00.

| | |
| --- | --- |
| `mosaic_interp`: `--lib`, `--test library`, `blocks`, `components` | Library, last: 21 pass, `numbers` fails (an `expect` in the block of a `for` on one line, which the helper of the test doesn't turn into a function). Earlier: all of `--lib` pass, and `examples` in `blocks`, `examples` and `library` in `components` fail; none of their messages is about pictures, fonts or paths |
| `mosaic_scene`, `mosaic_text`, `mosaic_ir`, only `--lib` | Last: all pass (473, 42, 27) |
| `mosaic_rt` | Last: `--lib` 28 and `layout` 2 pass. `programs`: 7 pass, with `every_function_is_there`. `todo` fails: a `TextInput` that is being edited has the focus, and the expected text doesn't say so. That is about the focus, which the shared branch has changed |
| `mosaic_c` | Last: `golden` and `drawing` pass. `functions_of_the_library` failed before the merges, in functions that were on the list of known failures; I stopped it afterwards, because it ran for minutes without an end. Earlier: `callbacks`, `driver`, `externs` and `kernels` pass, `no_compiler_warns` fails, below. `later`, `locale`, `random`, `rust_js` and `tasks` haven't been run to their end |
| `mosaic_js` | Last: `drawing` passes, 3 tests of `--lib` and 9 of `--test css` fail for one reason, below. Earlier: 12 of 12 in `css`, with `fonts_can_be_without_ligatures`, all of `library`, `random`, `golden` and `tests` pass, and `survives_reading_and_writing` in `runtime` fails: its copy of `value.node.mjs` in `target/tmp` looks for `addresses.txt` of `mosaic_abi` by a path that is only right in the original folder |
| `mosaic_prove` | Last: `agree` passes. `certain_steps_can_be_made` and `problems_are_told_in_these_words` fail, as on the list |
| `mosaic_tools` | Last: 131 pass, 3 of the documentation fail: `a_component_has_everything_about_it`, `a_package_comes_before_the_library` and `every_component_can_be_shown`. They are about `Button`, `Calendar`, `DetailLayout` and `ListBox` |

Two of my own mistakes came out late, and are corrected since the last merge of this branch: the prover's random runs read the size of a font from the wrong place, and two expected programs in C have another name for a type, as the library has a `Point?` now.

Nobody has tried: a real window on any system, Safari itself, a phone, and Windows or Linux. WebKit was only tried as a view without a window.

## Questions

1. Is the order `image.pixels(data, width: 2)` right? The other way is a parameter `data:` with a name, `image.pixels(width: 2, data: bytes)`. Meanwhile it stays as it is.
2. Should `Path.parse` give what is there up to a mistake, as browsers do? Meanwhile it gives `none`, because a program can then say that the text is wrong.

## For others

1. **`mosaic.h` has changed.** `mos_image_pixels` is new (`6f14b343`), and with `8270c0e8` `mos_font` has `ligatures` as its last field. Whoever writes a `mos_font` by hand has to add it, or gets a font without ligatures.
2. `docs/design/additions.md`, line 705, shows `image.pixels(width: 2, bytes)`, which can't be written.
3. `docs/design/css-mapping.md` has `canvas { contain: size; }` for `Canvas`. A `<canvas>` that shows the pixels of an `Image` must not get that, or it has no natural size: `canvas:not(.pic)` would do. I didn't change it.
4. The generator of views in JavaScript has to use `showPicture` and `pictureAddress` when `Facts.has_pixels` is true. `CSS.md` says how.
5. Since `35f1d481`, the tests of the library in `mosaic_js/tests/library.rs` aren't run any more: a program made without `tests: true` leaves out every `test`, so only the functions of the library are called with random values. To see it, look for a text of `text.mos` in `target/tmp/library_text_dev`. For `drawing` I make functions of the tests again, with `functions_of_tests`, and the others could use it too.
6. `crates/mosaic_js/runtime/tests/platform.page.js`, "small things of the system", fails west of Greenwich: `utcOffset(0) % 900000` is `-0` there, and `0` is expected.
7. **`layout.css` stops the generator of CSS** since `cf2d0a25`: `.limit > :empty` begins with a pseudo-class, and the reader in `css/rules.rs` takes it for a class without a name ("layout.css has a class  that isn't known here"). 12 tests of `mosaic_js` fail because of it. `.limit > *:empty` may be enough, or the reader has to learn it; I tried neither.
8. `no_compiler_warns` in `mosaic_c`: MinGW's compiler misses braces in `.as.ok = {0}` for `Result<Part?, RegexError>`, in the program made of the library.
9. Lines that clippy 1.98 stops at: `mosaic_c/src/driver/mod.rs:186`, `mosaic_prove/src/scene/text.rs:398`, `mosaic_prove/src/scene/mod.rs:73`, `mosaic_prove/src/states/walk.rs:259`.

## To go on

- **Finished:** all three things, in the interpreter, in C and in JavaScript, with tests and documents. Nothing is half done in a file.
- **What comes next:** the views of JavaScript with `image.pixels` (number 4 above), once views are generated. Then a real window: a video of 1280 × 720 with `image.pixels`, and `font.code` in Safari. The tests of `mosaic_c` that I haven't run to their end.
- **Not built:** `image.pixels` with a `List<float32>` and `picture.at` for `pixel`, which `additions.md` asks for since then.
- **What didn't work:** a BMP in a `Blob` isn't shown by WebKit at all. On a canvas, `fontVariantLigatures` in the style of the element works in Chrome and WebKit, but only for a canvas in the page and before the font is set; `textRendering` and a tiny `letterSpacing` only in Chrome, U+200C between the signs only in WebKit, and none of them in Firefox. So the text is cut into pieces.
