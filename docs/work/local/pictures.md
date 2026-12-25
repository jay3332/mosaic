# Pictures, letters and paths
Status: working
Updated: 2026-12-25 03:30 UTC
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

RESULTS

## Questions

1. Is the order `image.pixels(data, width: 2)` right? The other way is a parameter `data:` with a name, `image.pixels(width: 2, data: bytes)`. Meanwhile it stays as it is.
2. Should `Path.parse` give what is there up to a mistake, as browsers do? Meanwhile it gives `none`, because a program can then say that the text is wrong.

## For others

OTHERS
