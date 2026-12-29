# A picture and its pixels from the bytes of a file

Status: working
Updated: 2026-12-29 23:23 UTC
Paths: std/core/style.mos (`image.decode`, `Pixels`, `ImageError`), crates/mosaic_image/src/straight.rs, crates/mosaic_interp/src/{platform/pictures.rs,intrinsics/look.rs}, crates/mosaic_rt/src/services/pixels.rs, crates/mosaic_js/runtime/src/pixels.js, examples/darkroom.mos

## Design

`image.bytes(data)` shows a file already, and says nothing about it: a broken one is an empty place. What is new is an answer, the size, and the pixels.

```mosaic
match await image.decode(data) {
  case ok(photo) => …         // photo.width, photo.height, photo.data, photo.picture
  case error(e) => note = e.message
}
let file = await photo.png()?
```

- **`image.decode(data, within: 2048, most: 67_108_864)`** is `async` and gives `Result<Pixels, ImageError>`.
- **`Pixels(width:, data:)`** has the bytes as `image.pixels` takes them: red, green, blue and alpha, not multiplied, sRGB. Also `height`, and `picture` to show it.
- **`ImageError`**: `.unknown` (no PNG, JPEG, WebP, GIF or SVG), `.broken(why)`, `.too_large`.
- **`pixels.png()`**, `async`, gives the bytes of a PNG file.
- **Limits.** `most` is how many pixels the file may have, by its head, before anything is decoded. 2^26 is what `image.bytes` allows, and takes 256 MB. It can't be more than 2^29 - 1, because a list has at most 2^31 - 1 bytes. `within` is for a small picture of a large file: neither side gets longer.
- **Upright.** What a camera says about turning it (Exif) is applied, as `image.bytes` does it: in JPEG and PNG, not in WebP. A profile of colors is converted to sRGB. An animation gives its first frame.
- **Not multiplied.** The decoders give multiplied pixels, and so do browsers, so a pixel that is nearly clear has lost some of its color. This is the same everywhere to a step or two, and nothing is lost where a picture is opaque.
- **Beside the window.** Natively each file is decoded on a thread of its own, and its pixels go to the program without a copy. In a page the browser decodes beside the page, and the pixels are read in strips, with room for frames in between.
- **Pages** load the file in an `<img>`, which knows the size before anything is decoded, and turns it. `createImageBitmap` decodes first, and doesn't take SVG. The kind is decided by the first bytes as natively, so that a page doesn't take an AVIF that no other system takes.
