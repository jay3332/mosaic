# `fonts-2`: what is left of the fonts of a package

Status: handed over
Updated: 2026-12-25 18:43 UTC
Paths: as in [`fonts.md`](fonts.md)

## Native programs

This was part **c** of [`fonts.md`](fonts.md). The code for it is written, with tests. Two small crates of it compile and pass their tests: `cargo test -p mosaic_rt --no-default-features --lib notices` 4 of 4, `cargo test -p mosaic_font --lib` 15 of 15 (its tests in `tests/` didn't run again). **`mosaic_tools`, where most of it is, was never compiled**, so none of the tests there ran, and clippy ran nowhere.

**What is there**
- `mosaic_tools/src/build/native_fonts.rs` is new: `native_files` has moved there from `build/fonts.rs`, which is only for pages now. It takes `How { in_terminal, develop, letters }` and gives `Files { all, families, notes, notices }`.
  - A `.woff2` is unpacked. A file with several fonts becomes one file for each, if that is smaller. Each font goes through `smaller`, also if the letters aren't known (`Keep { letters: None, hints: false }`), but not with `develop`, because it takes time.
  - `leave_out` takes out a font that has none of the letters, and the second of two that are the same. Each has a note, except `lato.woff2` beside `lato.ttf`.
  - Notes also for what can't be read, for a font that says that it may not be given away (it goes along), and for one that has to stay whole.
  - `free_name` makes names that Windows allows and that differ in more than capital letters. `mosaic_bundle` refuses others (`check_files`).
- `mosaic_font/src/rights.rs`: `FontFile::fixed(face)` says why nothing may be left out: `fsType` of the font, or a reserved name that is in the name of the family. It reads the license beside the font and the names 0 and 13 in the font.
- `mosaic_tools/src/fonts/kept.rs`: `kept` and `kept_smaller` keep what was made in the folder for built parts, by a hash of the font, the letters and the program that asks. Pages can use `kept` for `to_woff2`.
- `Notice::of_font` in `mosaic_rt/src/notices`, and `name` and `text` of `Notice` are `Cow` now. `native::notices` takes the licenses of the fonts, so they are in `licenses.txt` and in every package.
- `parts::with_files` names the families in `--explain-size`. A message about a file of another package names the package (`Fonts::of`).

**Next steps**
1. `cargo test -p mosaic_tools --lib native_fonts`, then `kept` and `fonts::tests`, and correct what doesn't compile. The texts and numbers in the tests are what I expect, and none was seen yet.
2. Give `native_files` the letters. `Shown::of` in `fonts/letters.rs` wants the program after `mono` and `opt`, which `mosaic_c::whole` makes in its private `ready`, and `native::build` calls `native_files` before that. So `native::build` has to run both itself first, as `uses_network` there does with `mono_with` and the target. `letters: None` in `How` then becomes `shown.only()`, a note says `shown.others` if there are any, and fonts whose family isn't in `shown.families` stay out with a note in `leave_out`, which nothing does yet. In `build/library.rs` it stays `None`: the program that calls the library can give it any text.
3. Build `docs/work/local/fonts-2/show.mos` as a package with the fonts of `site/fonts`, `JetBrainsMono.ttf` and `JetBrainsMono-Italic.woff2` in `fonts`, and compare its picture (`MOSAIC_PICTURE`) with that of `mosaic render`. Write down the size of each file, whole and with fewer letters. The program itself was never checked either.
4. `docs/guide/08-look.md`, *Your own font*, still says that a `.woff2` alone is only for pages.

**Found out**
- By the code, `mosaic_rt` needs no change: `own_fonts` reads `fonts/all.txt` line by line with `read_asset`, on phones too. The bundles for macOS, iOS, Windows, Android and Linux take `App::files` and `App::licenses` as they are. None of that was tried.
- With any font of its own a program for Windows is an `.msi` and no `.exe` alone (`kinds` in `native::build`). That was so before.
- `every_kind_of_file_becomes_one_that_a_program_reads` writes a file with `:` in its name, which Windows doesn't allow, so there the test needs another name.
- Cost for packages without the folder: `native_files` calls `Fonts::of`, which tries to open one folder for each package. Not measured.
