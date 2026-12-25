# mosaic_image

Turns image files into pixels, makes other sizes of them, and writes PNG.

```rust
use mosaic_image::{Animation, Options, decode, encode_png, mipmaps, probe, resample};

let info = probe(&bytes);                                   // Format, size, alpha, frames. Decodes nothing.
let pixels = decode(&bytes, Options::default())?;           // Premultiplied sRGB, 8 bits, RGBA.
let small = decode(&bytes, Options { target: Some((200, 150)), ..Options::default() })?;
for frame in Animation::new(&bytes, Options::default())? {  // Whole pictures with their durations.
    let frame = frame?;
}
let other = resample(&pixels, 640, 480)?;                   // Up or down.
let levels = mipmaps(&pixels)?;                             // Half the size, a quarter, ... one pixel.
let file = encode_png(&pixels)?;
```

It ends up inside people's apps and reads files from the network. So it is safe Rust (`forbid(unsafe_code)`) without
dependencies, and every format can be left out.

| Feature | On by default | Adds |
|---|---|---|
| `png`  | yes | PNG and animated PNG, and `encode_png` |
| `jpeg` | yes | JPEG |
| `webp` | yes | WebP: lossy, lossless, animated |
| `gif`  | yes | GIF |
| `svg`  | no  | a subset of SVG without text |

## What is supported

- **PNG**: all color types and depths, palettes, `tRNS`, interlacing, APNG. Colors from `cICP` (Display P3) and `iCCP`.
  16 bits become 8. `gAMA` and `cHRM` are ignored. Checksums are not checked, as a wrong one says nothing about whether
  the pixels are usable, and compressed data may lack its end when all rows are there.
- **JPEG**: baseline and progressive, any sampling factors, grayscale, YCbCr, RGB, CMYK and YCCK (inverted, as Adobe
  programs write them), restart markers, and single pictures of a video, which lack the tables. Bit for bit what
  libjpeg-turbo gives. Not supported: 12 bits, arithmetic coding, lossless. A progressive file that ends early is an
  error, where others show a coarse picture.
- **WebP**: bit for bit what libwebp gives, and like browsers in what counts: profile and transparency only when the
  header announces them, and nothing behind the end of the file that it states.
- **GIF**: missing rows of a damaged file stay transparent.
- **Color profiles**: ICC profiles made of a matrix and curves, which covers Display P3 and Adobe RGB, are converted to
  sRGB, as are gray pictures with a curve. Others are ignored.
- **Orientation**: applied as in browsers: the first one in a JPEG, one before the pixels in a PNG, and none in a WebP.
  `Info` has the size after that.
- **Animations**: frames come out as they look when shown, with all ways of disposal and blending. A frame that lasts
  10 ms or less lasts 100 ms, as in browsers.
- **SVG**: shapes, paths, groups, transforms, `use`, `switch`, nested `svg`, strokes with all joins, caps and dashes,
  linear and radial gradients, opacity, `clipPath`, `mask`, the background of the whole picture, and style sheets with
  simple selectors. Files are UTF-8 or UTF-16, with any prefix for names, and can declare entities. Left out: text,
  filters, patterns, markers, pictures inside, `foreignObject`, scripts, animation. What is left out is not drawn, the
  rest is. `left_out` says whether there was text, a picture, a `foreignObject` or a `use` without its target.

  Smaller things that have no effect: selectors that depend on other elements, attributes or states (`.a .b`, `[d]`,
  `:root`), values of variables (only the fallback in `var()` counts), `paint-order`, `mix-blend-mode`,
  `transform-box`, the properties `translate`, `rotate` and `scale`, a transform on `symbol`, and elements inside
  entities. A `switch` takes the child for all languages, as nobody says which one the person reads.

## Sizes

`Options::target` is the size that will be shown. The result has exactly this size, but is never larger than the
picture. This also takes less memory, as rows are made smaller while they are decoded, except in animations. A JPEG is
decoded at 1/2, 1/4 or 1/8 of its size when that leaves at least twice the target. An SVG has no pixels of its own, so it
is drawn at this size even if it is larger.

`Options::raw` gives the numbers of a still picture as the file has them, for pictures that aren't colors.

Smaller sizes are averages over the area of each new pixel, in linear light and premultiplied. Larger ones are
Catmull-Rom.

## Limits

Files with more pixels than `Options::max_pixels` (2^26 unless changed) are refused before decoding, and so are those
that are so wide that a few rows take more memory than such a picture. No input may make the crate panic. JPEG files
with many times more scans than programs write are refused, as each one costs time however small it is. Decoding takes
4 to 10 bytes per pixel besides the file, and 16 at most, which a turned progressive CMYK JPEG needs. Pictures of a
few pixels can take some megabytes for tables.

For SVG, the size of the file and of the picture say little about the work, so there are budgets, after which it fails
with `Error::Unsupported` or `Error::TooLarge`:

- **Time**: everything is counted in steps of about a nanosecond. A small picture gets a quarter of a second, and more
  with its size and that of the file, but none gets more than about two seconds on a laptop, or two to three times that
  in WebAssembly.
- **Memory**: canvases, clips and masks take at most 16 bytes for each of `max_pixels` together. Lines and elements take
  up to 40 MB, less with a smaller `max_pixels`, and up to 100 times the size of the file.

## Own decoders or crates

Every format was measured with the crates that exist. Size is what a stripped x86-64 Linux program grows by when it can
decode the format too, in kB: `release` with `opt-level = 3` and thin LTO, `small` with `opt-level = "s"`, fat LTO and
one codegen unit. Speed is time per decode in milliseconds, of CPU time on one core of a shared 2.1 GHz Xeon, the best of
many runs. That machine was busy with other work, so differences below 10% mean nothing. The other crates use SSE4 and
AVX2 where they have code for it. Ours has no such code, only loops that the compiler turns into SSE2.

| Added size | release | small |
|---|--:|--:|
| **own PNG** | **79** | **56** |
| zune-png 0.5.4 | 115 | 92 |
| png 0.18.1 | 129 | 110 |
| **own JPEG** | **77** | **47** |
| jpeg-decoder 0.3.2 | 194 | 129 |
| zune-jpeg 0.5.19 | 425 | 295 |
| zune-jpeg 0.5.19 without SIMD | 324 | 228 |
| **own WebP** | **133** | **86** |
| image-webp 0.2.5 | 252 | 141 |
| **own GIF** | **42** | **27** |
| gif 0.14.2 | 53 | 24 |
| **own PNG, JPEG, WebP and GIF together** | **225** | **148** |
| **own SVG subset** | **189** | **132** |
| resvg 0.51.0 without text and pictures | 1240 | 1069 |
| **own PNG encoder** | **37** | **24** |

Our numbers include profiles, orientation, premultiplying and making pictures smaller while decoding, which the others
leave to the caller. The parts for that are shared, so four formats take less than the sum.

| Decoding, ms | own | own, small | best crate | Pillow |
|---|--:|--:|--:|--:|
| Photo, JPEG 4:2:0 | 13.7 | 33.8 | 9.6 zune-jpeg, 13.1 jpeg-decoder | 11.8 |
| Photo, JPEG 4:4:4 | 18.8 | 49.8 | 15.0 zune-jpeg, 17.5 jpeg-decoder | 18.2 |
| Photo, progressive JPEG | 33.4 | 60.0 | 31.3 zune-jpeg, 38.1 jpeg-decoder | 30.2 |
| Photo, PNG | 32.3 | 70.8 | 23.8 zune-png, 29.8 png | 91.1 |
| Screenshot, PNG | 9.2 | 19.5 | 7.2 zune-png, 9.9 png | 25.7 |
| Screenshot, PNG with palette | 2.1 | 2.2 | 1.8 zune-png, 2.3 png | 3.3 |
| Photo, lossy WebP | 70.4 | 111 | 63.5 image-webp | 38.0 |
| Photo, lossless WebP | 76.0 | 112 | 74.5 image-webp | 79.4 |
| Screenshot, lossless WebP | 14.3 | 14.9 | 9.2 image-webp | 15.6 |
| Screenshot, GIF | 10.9 | 11.0 | 12.8 gif | 6.1 |

The photo has 2048 × 1536 pixels, so 13.7 ms are 230 million pixels or 918 MB of RGBA per second. The screenshot has
1600 × 1200. For the PNG photo that is 389 MB/s, for lossy WebP 179, for lossless WebP 165, for GIF 703.

So all decoders are our own. They are smaller than the crates, except for GIF, where it makes no difference, and at most
1.6 times as slow as the fastest crate. The largest gain would be zune-jpeg, which saves 5 ms on a photo and adds five
to six times as much code.

resvg is far more complete, but would be larger than the rest of an app. The subset here costs about an eighth. On
drawings of 448 × 336 pixels both took between 0.3 and 2.1 ms, ours from 0.4 to twice as long as resvg, and ours has
become 1.5 to 2.7 times as fast since then. For a drawing with text or filters, convert it to another format when
building the app.

| Other work | ms |
|---|--:|
| JPEG photo decoded for 1024 × 768 | 24 |
| JPEG photo decoded for 512 × 384 | 12 |
| JPEG photo decoded for 200 × 150 | 6.4 |
| `resample` 2048 × 1536 to 512 × 384 | 14 |
| `resample` 1600 × 1200 to 1066 × 800 | 14 |
| `resample` 1600 × 1200 to 3200 × 2400 | 77 |
| `mipmaps` of 2048 × 1536 | 20 |

`encode_png` compared with zlib as used by Pillow, on opaque pictures:

| | own | Pillow, level 3 | Pillow, level 6 | Pillow, level 9 |
|---|--:|--:|--:|--:|
| Photo | 3944 kB, 490 ms | 4244 kB, 285 ms | 3876 kB, 941 ms | 3807 kB, 3693 ms |
| Screenshot | 392 kB, 46 ms | 425 kB, 39 ms | 399 kB, 66 ms | 395 kB, 471 ms |
| Screenshot with few colors | 131 kB, 31 ms | 354 kB, 37 ms | 341 kB, 61 ms | 337 kB, 406 ms |

The last one is small because it is written with a palette, which Pillow does only when asked.

## Tests

- `tests/corpus.rs` compares decoded pixels with those of Pillow, ImageMagick and, for SVG, resvg.
- `tests/target.rs` checks smaller sizes, limits, raw numbers, and files that end early.
- `tests/drawings.rs` checks how single features of SVG look, and that drawings take neither long nor much memory.
- `tests/hostile.rs` changes the files at random and checks that nothing panics, takes long, or allocates much.

`tests/data/generate.py` makes the files again, which needs Pillow, NumPy, resvg_py and ImageMagick. It gives the same
bytes each time with the same versions. It also makes a larger corpus with real photos, and there is more to turn:

```sh
python3 tests/data/generate.py --large DIR [PHOTO]
MOSAIC_IMAGE_CORPUS=DIR cargo test -p mosaic_image --test corpus
MOSAIC_IMAGE_CASES=3000000 MOSAIC_IMAGE_SEED=1 cargo test -p mosaic_image --test hostile
MOSAIC_IMAGE_FILES=svg- cargo test -p mosaic_image --features svg --test hostile
```
