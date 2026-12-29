# A picture and its pixels from the bytes of a file

Status: working
Updated: 2026-12-29 23:36 UTC
Paths: std/core/style.mos (`image.decode`, `Pixels`, `ImageError`), crates/mosaic_image/src/straight.rs, crates/mosaic_interp/src/{platform/pictures.rs,intrinsics/look.rs}, crates/mosaic_rt/src/services/pictures.rs, crates/mosaic_js/runtime/src/pixels.js, examples/darkroom.mos

`MOS_INTERFACE` is 43.

## Design

`image.bytes(data)` shows a file already, and says nothing about it: a broken one is an empty place. What is new is an answer, the size, and the pixels.

```mosaic
match await image.decode(data, max_side: 2000) {
  case ok(photo) => …         // photo.width, photo.height, photo.data, photo.picture
  case error(e) => note = "${e.message}"
}
let file = await photo.png()?
```

- **`Pixels(width:, data:)`** has the bytes as `image.pixels` takes them: red, green, blue and alpha, not multiplied, sRGB. Also `height`, and `picture` to show it.
- **`ImageError`**: `.unknown(format)`, `.broken(why)`, `.too_large`. `format` is the name of a kind that isn't read, if the head says it: HEIC, AVIF, TIFF, BMP, JPEG XL, PSD, PDF.
- **`max_side`** makes a larger picture smaller, as it is read. **`max_pixels`** is checked against the size in the file, before anything is decoded or made smaller. The names are as `max_size` of `http` and `max_lines`. The usual limit is 2^26 pixels, 256 MB, as for `image.bytes`. It can't be more than 2^29 - 1, because a list has at most 2^31 - 1 bytes.
- **`await pixels.png()`** makes a PNG file without loss.

| | Interpreter and native programs | Pages |
|---|---|---|
| Formats | PNG, JPEG, WebP, GIF, SVG, with `mosaic_image` on every system | The same five, told apart by their first bytes. AVIF and HEIC are refused, also where the browser knows them |
| Turned photos (Exif) | Upright, in JPEG and PNG. `width` and `height` are those of the upright picture | The browser does it |
| Color profiles | Converted to sRGB if they are a matrix with curves, as Display P3 and Adobe RGB. This was there already, and is tested against lcms. Others are ignored | The browser converts all |
| GIF, WebP and PNG with several pictures | The first | The first |
| SVG | The size that it says, else that of its `viewBox`, else 300 × 150. Nothing outside of the file is loaded. No text | The same size, which is written into the SVG before the browser gets it. An `<img>` loads nothing from outside. With text |
| Beside the window | A thread for each file. The pixels go to the program without another copy there | The browser decodes. Pixels are read in pieces of 1024 × 1024, with room for a frame after each. PNG files are made in strips |

A page loads the file in an `<img>`, which knows the size before anything is decoded. `createImageBitmap` alone would decode first, and doesn't take a file with an SVG. It is used after that, for a decoded picture that stays.

Decoders and browsers have multiplied pixels, so one that is nearly clear has lost some of its color. Nothing is lost where a picture is opaque.

## What is different on pages

- A file whose end is missing may give the part that is there. Elsewhere it is `.broken`.
- A browser that refuses the pixels of a canvas gives `.broken` with its words.
- Some browsers change pixels a little against tracking. WebKit says so for private windows of Safari, and for all windows with a setting ([Private Browsing 2.0](https://webkit.org/blog/15697/private-browsing-2-0/)). Making a PNG uses no canvas, so nothing is changed there.

## HEIC

- Safari on iPhones converted each HEIC of a file input to JPEG. Since [bug 267277](https://bugs.webkit.org/show_bug.cgi?id=267277) (March 2024) it does so only if the types that are asked for have no HEIC. So `files.choose(types: ["jpg", "png"])` should give a JPEG in a page there. Nobody has tried it. This is in the tracker of WebKit and not in its documentation, so the documentation of `decode` doesn't say it.
- For programs on iOS, Apple's picker for photos has the mode `compatible`: "The system uses the most compatible representation if possible." `files.choose` opens the picker for documents instead, which gives the file as it is.

## Left out

**Pasting a picture.** Each system has another way: PNG over X11 and Wayland, `CF_DIB` on Windows, `NSPasteboard`, `UIPasteboard`, a content address on Android, and `clipboard.read()` in pages. The service would need a function such as `clipboard.read_image() -> Bytes?`. Dropped pictures work already: `File`, then `files.read_bytes`.

## How it was tested

Nothing has run yet. The library and the example were checked with stand-ins for the two functions of the platform.

- `crates/mosaic_image/tests/target.rs`: every file of the test data as straight pixels, smaller, with the limit, and back as a PNG; heads that lie; the size of drawings.
- `crates/mosaic_interp/tests/library/pictures.mos`: 6 tests, for the interpreter, for programs in C, and in Chromium.
- `runtime/tests/platform.page.js`: 3 tests. The first compares what Chromium decodes with what the native decoders are tested against, with all eight ways to turn a photo, and Display P3.
- `examples/darkroom.mos`: opens a photo, and says why it can't.

## Questions

None.

## For others

Nothing.
