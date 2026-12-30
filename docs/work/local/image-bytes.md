# A picture and its pixels from the bytes of a file

Status: working
Updated: 2026-12-30 00:43 UTC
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

- A file whose end is missing gives the part that is there if the browser shows that. Natively, a PNG, a WebP and most JPEGs are `.broken`, while a GIF and a progressive JPEG give what is there.
- A browser that refuses the pixels of a canvas gives `.broken` with its words.
- Some browsers change pixels a little against tracking. WebKit says so for private windows of Safari, and for all windows with a setting ([Private Browsing 2.0](https://webkit.org/blog/15697/private-browsing-2-0/)). Making a PNG uses no canvas, so nothing is changed there.

## Hostile files

| File | What stops it | Test |
|---|---|---|
| A head that says 60,000 × 60,000, with few bytes | `max_pixels`, by the head. Below the limit, a PNG or a progressive JPEG with too few bytes for its size gets no memory | `a_head_that_lies`, `a_tiny_file_does_not_get_much_memory`, and in pages `files that have no pixels` |
| A frame of a WebP or PNG that is larger than the picture | It has to be inside, or the file is `.broken` | new: `a_frame_is_not_larger_than_the_picture` |
| The same in a GIF | The first picture makes the canvas larger, and `max_pixels` counts for that. What later ones have outside is ignored | the same, and `only_what_is_inside_the_canvas_counts` |
| A PNG that unpacks to far more than its size | Only the rows of the picture are unpacked, 64 kB at a time. A color profile is unpacked up to 1 MB, and isn't used if it has more | new: `a_stream_with_more_than_the_picture_is_not_unpacked`, 1 MB for 165 MB |
| A JPEG with very many scans | A budget for each picture | `many_scans_that_say_nothing_are_refused` |
| `use` of itself, or of others again and again | Depth 128, and a budget of steps, about two seconds | `drawings_that_use_themselves_come_to_an_end`, `small_files_cannot_ask_for_endless_work` |
| A billion laughs | Entities in entities stay as they are, and all together add at most eight times the text | new: `declarations_stay_small`, and `entities_are_replaced_once` |

Two holes were found and closed:

- **Natively:** each `<!…[…]>` sorted all entities again, so the time grew with the square of the file. A file has one document type, and only the first counts now.
- **In pages:** the browser reads the XML in the thread of the window. An SVG is `.broken` now, before the browser puts its entities in, if they are in one another or add too much, or if it declares values of attributes. It is also `.broken` if its elements are nested more than 128 deep, or if `use` makes more than a million elements of them.

The first version of the check in pages could be deceived by a comment with half a quote in front of a declaration. Each declaration is looked at by itself now, with a test for that.

Not bounded: what a browser needs to draw patterns, masks and filters in one another. It has no limit that a page can set. A tiny file may still ask for `max_pixels` × 4 bytes, for example a GIF with a large canvas. Programs that open files of strangers should set a smaller `max_pixels`.

## HEIC

- Safari on iPhones converted each HEIC of a file input to JPEG. Since [bug 267277](https://bugs.webkit.org/show_bug.cgi?id=267277) (March 2024) it does so only if the types that are asked for have no HEIC. So `files.choose(types: ["jpg", "png"])` should give a JPEG in a page there. Nobody has tried it. This is in the tracker of WebKit and not in its documentation, so the documentation of `decode` doesn't say it.
- For programs on iOS, Apple's picker for photos has the mode `compatible`: "The system uses the most compatible representation if possible." `files.choose` opens the picker for documents instead, which gives the file as it is.

## Left out

**Pasting a picture.** Each system has another way: PNG over X11 and Wayland, `CF_DIB` on Windows, `NSPasteboard`, `UIPasteboard`, a content address on Android, and `clipboard.read()` in pages. The service would need a function such as `clipboard.read_image() -> Bytes?`. Dropped pictures work already: `File`, then `files.read_bytes`.

## How it was tested

Nothing has run yet. The library and the example were checked with stand-ins for the two functions of the platform.

- `crates/mosaic_image/tests/target.rs`: every file of the test data as straight pixels, smaller, with the limit, and back as a PNG; heads that lie; the size of drawings.
- `crates/mosaic_interp/tests/library/pictures.mos`: 6 tests, for the interpreter, for programs in C, and in Chromium.
- `mosaic_image`: hostile files, as above.
- `runtime/tests/platform.page.js`: 3 tests. The first compares what Chromium decodes with what the native decoders are tested against, with all eight ways to turn a photo, and Display P3.
- `examples/darkroom.mos`: opens a photo, and says why it can't.

## Questions

None.

## For others

Nothing.
