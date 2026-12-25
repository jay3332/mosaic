# `fonts`: the fonts of a package

Status: working
Updated: 2026-12-25 16:40 UTC
Paths: `crates/mosaic_tools/src/build/{fonts,native,web,library,parts}.rs`, `src/stage/fonts.rs`, `crates/mosaic_check/src/assets.rs`, `crates/mosaic_preview/src/preview.rs`, `own_fonts` in `crates/mosaic_rt/src/front/mod.rs` and `crates/mosaic_interp/src/tools/test_run.rs`, `FontFace` in `mosaic_text`, `docs/guide/08-look.md`, one sentence in chapter 12, and this

It goes on from `build-6` and has all of it.

## Done
- **A font in the folder `fonts` beside `mosaic.toml` is there everywhere under its name**, without a line of code: in `mosaic run`, `test`, `render` and `tree`, on pages, in native programs on all systems, and in libraries with `--lib`. The fonts of packages that a program depends on come along too.
- **While a program runs**, a font that is added, changed or taken away is seen at once, and the state stays.
- **Pages** get `@font-face` with `font-display: swap` in their head. A `.ttf` or `.otf` becomes WOFF there (Source Sans 3: 152 kB). If there is a `.woff2` with the same name, pages take that. One alone is known by the name of its file, and a note says so.
- **Native programs** have the files in `assets/fonts`, with the list `all.txt`, so nothing changes in `mosaic.h`. Programs for terminals leave them out.
- `mosaic build --explain-size` names `Fonts` and `Files` for native programs, and pages name each file already.
- The explanation of `asset.font` and the guide say where a font belongs.

## How it was tested
- One program with two fonts of the repository: the picture of the interpreter, the page in Chromium 161 and the native program without a window show the same letters.
- Unit tests for which program gets which file, and for a font that comes and goes while the program runs, which fails without the change.
- Not tried: a phone, Windows and Linux with a font of a package. The path is that of pictures, which the examples show there.

## Questions
None.

## To go on
- Only the letters that can be shown. For a page whose texts are all in its source that could be 10 instead of 150 kB, and it needs somebody who takes glyphs out of a font.
- The warning `asset.font` for a family that no file has. The checker would have to read the names in the files.
- WOFF2 made here would be a quarter smaller than WOFF, and needs Brotli.

## For others
- The site in Mosaic: its three `.woff2` are there now as `familjen`, `redditmono` and `math`. With the `.ttf` beside them they get their real names, and `mosaic run` shows them too.
