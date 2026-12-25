# A second look at pictures from strangers
Status: ready
Updated: 2026-12-25 00:58 UTC
Paths: this report and `crates/mosaic_image`

## Done

Five readers who hadn't written the crate took one format each, and compared it with browsers, libjpeg-turbo, libwebp, zlib and Pillow. They found 55 things, some of them twice: 9 serious, 22 that people can meet, and 24 small ones. All but those under *Left as it is* are corrected.

**Serious: a small file stops the program or takes all its memory**

| File | Before | Now |
| --- | --- | --- |
| PNG of one pixel, made of empty blocks | 4 s for each MB | 0.01 s for the test that took 10.4 s |
| Progressive JPEG of 423 kB with thousands of scans | 17 s | refused |
| Lossless WebP of one pixel | up to 299 MB | 2.6 MB |
| SVG of 1 to 180 kB, five kinds: nested `use`, text that is read again, layers | from a minute to practically forever | refused in less than a second |
| SVG of 400 kB with dots | 1.7 GB, and a web page ended | 22 MB |

Two more were about ordinary drawings:

- **Large SVG pictures were refused**: 16 shapes above each other at 3840 × 2160, or 60 thin lines at 1600 × 1600. Work is now counted close to what it costs, so 8000 × 4500 takes 0.06 to 0.16 s.
- **Holes of clips and masks were filled**, because what is inside of `clipPath` and `mask` didn't take over properties from around it. Design programs write such files.

**What people can meet**

- **PNG**: colors of an APNG whose palette comes after its first frame header; pictures of exactly 8192 × 8192 on 32 bits, so in browsers; an encoder that panicked for very wide pictures.
- **JPEG**: single pictures of videos (Motion JPEG), and a gray or colored edge at the right and bottom of small versions.
- **Orientation**: WebP isn't turned any more, nor is a PNG whose orientation comes behind its pixels. Browsers turn neither.
- **GIF**: the fourth way to remove a frame brings back what was there, so moving parts leave no trails. Small frames on a large canvas only cost what they change.
- **SVG**: opacity, transform and background of the first element; files with long comments at the start, other prefixes or UTF-16; entities; rectangles with one radius; `switch`; `inherit`.

The README says what of SVG has no effect, and what decoding costs at most.

**Left as it is**

- A JPEG that ends early is an error, where browsers show the part that is there. The README says so.
- A GIF with one frame keeps its duration.
- In SVG, values of variables (only the fallback in `var()` counts) and `transform-box: fill-box`.
- In WebAssembly, the worst SVG files that we could make take up to 4.3 s and 1.1 GB before there is a picture or an error. On this Mac it is 2.0 s and 1.07 GB. A lower `max_pixels` lowers both.

## How it was tested

- 37 new tests in `strangers.rs` and `drawings.rs`. With the old source, 19 of the first 21 fail, and 13 of the 15 for SVG do. The others guard what is new.
- Damaged files: 3,000,000 of all formats before the last merge and 1,000,000 after it, and about 2,000,000 SVG files each in debug, release and WebAssembly. None panics.
- 92 of 94 WebP files are equal to libwebp. The two others differ on purpose, by a profile and by transparency that their headers don't announce.
- Ordinary PNG, JPEG, WebP and GIF pictures take as long as before, within 3%. Ordinary SVG drawings are 1.5 to 5.6 times as fast from 448 × 336 on; one of small lines at its own size takes 29 µs and not 23.
- The programs grow: SVG adds 189 kB to a stripped one for Linux instead of 149, and 132 instead of 100 when built for size. The other formats weren't measured again.
- With the shared branch taken in, all tests of `mosaic_image` pass in debug and release, as do those of `mosaic_bundle`, `mosaic_3d`, `mosaic_rt`, `mosaic_interp` (without the feature `check`) and those in the source of `mosaic_scene` and `mosaic_shell`. Format and Clippy are clean, also for each format alone.
- **Not tried**: SVG files exported by real design programs, only ones written like theirs. The comparison with resvg in the README is the old one.

## Questions

1. Are 40 kB more for SVG fine? About half is the counting that keeps files from taking forever. Meanwhile it stays.

## For others

- `Format::detect` reads past long headers of SVG, so it needs more than the first kilobyte of such a file.
- `mosaic_layout` and `mosaic_gpu` have their second look on `local/look-layout` and `local/look-gpu`. `mosaic_text` is free, best after `local/punctuation` is merged.
