# `fonts-2`: what is left of the fonts of a package

Taken over by the Mac, 2026-12-25 18:53 UTC.

Status: working
Updated: 2026-12-25 18:58 UTC
Paths: as in [`fonts.md`](fonts.md)

## Native programs

This was part **c** of [`fonts.md`](fonts.md). The code for it is written, with tests. Two small crates of it compile and pass their tests: `cargo test -p mosaic_rt --no-default-features --lib notices` 4 of 4, `cargo test -p mosaic_font --lib` 15 of 15 (its tests in `tests/` didn't run again). `mosaic_tools`, where most of it is, compiles with it (`cargo check -p mosaic_tools --lib --profile test`), and nothing had to be corrected but an import that was never used. **Its tests pass**: 6 of 6 in `native_fonts`, 2 of 2 in `kept` and 2 of 2 in `fonts::tests`, and clippy is clean for both crates (not run for `mosaic_rt`).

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
1. Done: the tests of `native_fonts`, `kept` and `fonts::tests` ran, and nothing in them had to be changed.
2. Give `native_files` the letters. `Shown::of` in `fonts/letters.rs` wants the program after `mono` and `opt`, which `mosaic_c::whole` makes in its private `ready`, and `native::build` calls `native_files` before that. So `native::build` has to run both itself first, as `uses_network` there does with `mono_with` and the target. `letters: None` in `How` then becomes `shown.only()`, a note says `shown.others` if there are any, and fonts whose family isn't in `shown.families` stay out with a note in `leave_out`, which nothing does yet. In `build/library.rs` it stays `None`: the program that calls the library can give it any text.
3. Build `docs/work/local/fonts-2/show.mos` as a package with the fonts of `site/fonts`, `JetBrainsMono.ttf` and `JetBrainsMono-Italic.woff2` in `fonts`, and compare its picture (`MOSAIC_PICTURE`) with that of `mosaic render`. Write down the size of each file, whole and with fewer letters. The program itself was never checked either.
4. `docs/guide/08-look.md`, *Your own font*, still says that a `.woff2` alone is only for pages.

**Found out**
- By the code, `mosaic_rt` needs no change: `own_fonts` reads `fonts/all.txt` line by line with `read_asset`, on phones too. The bundles for macOS, iOS, Windows, Android and Linux take `App::files` and `App::licenses` as they are. None of that was tried.
- With any font of its own a program for Windows is an `.msi` and no `.exe` alone (`kinds` in `native::build`). That was so before.
- `every_kind_of_file_becomes_one_that_a_program_reads` writes a file with `:` in its name, which Windows doesn't allow, so there the test needs another name.
- Cost for packages without the folder: `native_files` calls `Fonts::of`, which tries to open one folder for each package. Not measured.

## Which letters a program can show

This was the beginning of part **b** of [`fonts.md`](fonts.md): `mosaic_tools/src/fonts/letters.rs`. **It compiles and passes its tests, and nothing calls it yet**, so no program and no page gets smaller by it.

Of the programs in `examples/`, all letters are known of `hello` (17), `counter` (37) and `pomodoro` (46). `chat`, `dashboard`, `files`, `glass`, `settings`, `sketch` and `todo` have "people can type text", and `album` has "JSON can have any text". `checkout`, `invite_row` and `kernels` have no `app` that shows them, so they weren't looked at.

**What is there**
- `letters(&program) -> Option<Letters>`, as `fonts.md` asks for it, and `Shown::of(&program)`, which has more: `letters` that are in the program, `others` as the reason why there can be any others (`people can type text`), and `families` that are asked for (`None` if a name is computed). `Shown::uses(&font)` says whether a font can be asked for. The program is the one after `mono` and `opt`.
- `usual(&languages)`: letters that people write in these languages: ASCII and the blocks of Unicode in which the letters of their tables in `mosaic_locale` are, in both cases. For Chinese, Japanese and Korean it has only what the library itself writes, so it is no answer there. This is for the first file of a page whose letters aren't known, see step 3.
- It doesn't follow where a text goes: every constant in the program counts, also one that is never shown. So a letter can be too many and none too few.

**What is known**
- Constants of `string` and `char`, in code, tokens, translations and titles. Not those in patterns, in a constant `panic`, in the name of a family, and constant `href`, `id`, `shared`, `label`, `hint` and `value_text`.
- Numbers, `bool`, colors and sizes as texts; what `encode` writes (all of ASCII, and the names of fields and cases in both cases); dates in ISO form; tags of languages.
- What the library writes in a language: all of the table that a finished program gets for it (`data::packed`), with the ten digits of the language.
- `string.upper` and `string.lower` add the other form of all letters that were found.
- Functions that only hand on what they get, such as `string.slice` and `list.at`. All of these are in `gives`.

**What counts as not known, and then the whole font goes along**
- A `TextInput` or a view of the system in the program, and a handler whose parameter has text and that reads it (`change`, `submit`, `key`, `drop`).
- `http`, `files`, `storage.get`, the clipboard, `string.from_bytes`, `char.from_code`, `decode`, and every function of another language that gives text or gets a function that takes text.
- A page of a route with a part that is text, and **every program that uses `router`**, see below.
- A function of the library that `gives` doesn't name and that has text in its result.

**Where I wasn't sure**
1. **Programs with routes are never known**, because an address goes into `router.path` and somebody could show that. The site is such a program, so it gains nothing yet. Better: count only a `ServiceCell` or `CellKind::Service` of `router` that is read anywhere else than in `router.view(router.path)`, in `Look::app`.
2. `storage.get` counts as unknown, although most programs only store what they know. It has to stay so if anything typed can be stored.
3. A text that `label` gives is left out only if it is a constant. Nothing shows it with a font of the program, but I didn't look at `mosaic_scene` for what is drawn for a view without a picture.
4. `on stop(problem)` has a text from outside. Nothing is drawn after it, so it doesn't count.
5. In text from right to left a bracket is drawn as its mirror. `skera` adds these signs itself, as long as nobody sets `SUBSET_FLAGS_NO_BIDI_CLOSURE`, so they aren't in `Shown`. I only read that in its source.
6. A family in `place.font.family = …` is found by the number of the field and the type `string`, not by the struct, so a family can be too many.
7. `settings` asks for a family that is computed, by what `Shown` says, and I didn't look why. If that is a token which only goes through a function, `Look::family` should follow it.
8. Which of the seven examples really show what is typed, and which only have a view that reads a key: the reason is the same for both. A second reason in `Look::handler` would tell them apart.

**Tests**
- `cargo test -p mosaic_tools --lib fonts`: 20 of 20, of which 9 are of `letters.rs`, before the shared branch of 18:55 was taken in. `cargo clippy --all-targets --no-deps -- -D warnings` was clean for `mosaic_tools` and `mosaic_font` at the same state. With the shared branch in it, `mosaic_tools` compiles without a warning, and **the tests have not run again there**. Of all 243 tests of `--lib`, only 74 had run when the machine was given up, and none of them had failed.
- `every_function_of_the_library_is_known` is the one that matters most. It reads `std/core`: each function that the library has from the runtime gives something without text, or `gives` names it. A new one that nobody has thought about makes it fail. I didn't try whether it does, by taking one out.
- The others: constants and numbers; both cases; months in German and Arabic with their digits; every language with a table; what comes from outside; a type that has itself in it; names of families; three whole programs through the checker, `mono` and `opt`.
- They found three mistakes, all corrected: digits of a region are written in another way in the tables (`n4=٠`), so 1 to 9 would have been left out for Egypt; the tables of a language don't have its whole alphabet (no `ß` in the German one), so `usual` takes whole blocks of Unicode now; and English had a line break among its letters.
- **Missing:** each kind of handler, `router`, `extern`, JSON, services of the program's own in place of those of the library, a program for each language with all functions of `std/core/locale.mos`, and the test that would find most: run every program in `examples/`, collect the letters in the pictures' trees (`mosaic tree`) in all languages, and compare them with `Shown`.

**Next steps for pages**
1. `build/web.rs`, `page`: call `Shown::of(&program)` behind `opt`, and give it to `fonts::for_page` in `build/fonts.rs`. For native programs, `build` in `build/native.rs` calls `native_files` before `mono` and `opt`, so there the program has to be made first, or `native_files` called later: `about` needs its files before the compiler runs, and `kinds` needs to know whether there are any.
2. `build/fonts.rs`: write `for_page` new over `Fonts::of(workspace)` instead of assets. For each font: leave it out with a note if `Shown::uses` says no; whole with a note if `FontFile::fixed` says why; otherwise `kept_smaller`, then `kept(…, "woff2", || to_woff2(…))`. A `.woff2` that stays whole goes along as it is. Names with a hash of the data, `assets/fonts/lato-1a2b3c4d.woff2`, so a server can keep them forever. The licenses (`Fonts::licenses`) go into `assets/fonts/licenses.txt`, and a comment in the CSS isn't needed. Then `packed`, `FontFace` of `mosaic_text` and `stem` go away. The test there says what is expected today.
3. If the letters aren't known: two files for a font, one with `usual(languages)` and the others with the rest, each with `unicode-range` from `Letters::ranges`. A browser loads the second only when a letter of it is shown. Measure whether that is worth it below 100 kB.
4. `mosaic run --target web` (`options.develop`): leave the font as it is, as TrueType or as the `.woff2` that is there, without `smaller` and `to_woff2`. Packing Inter takes 9 s, and `run/page` makes the page again after each change. Not measured: the time from a saved file to the new page with a font and without.
5. `<link rel=preload as=font type=font/woff2 crossorigin>` in the head for fonts of the first screen, at most two. The family and the weight of the first screen are in the CSS that is made in `mosaic_js/src/css/value.rs` (`font`), so the simplest is to preload what the token for the text of a page (`font.body`) names.
6. `size-adjust`, `ascent-override`, `descent-override` and `line-gap-override` in a second `@font-face` with `src:local(…)`, named in `family_list` (`mosaic_js/src/css/value.rs`) behind the family, so nothing jumps when the font comes. The numbers are in `hhea` and `OS/2`, and the mean width comes from `hmtx` over the letters of the program.
7. The site: `site/mosaic.toml` has its three fonts already, and `math.woff2` reserves no name that its family has. Look at its page after step 2.
8. Then the checks that the task asks for: Chromium with a slow network, a second visit that loads nothing, and the widths of 200 texts in the interpreter and in Chromium with the same font.

**Nobody has built any of these eight.** Pages are still as `fonts-mac` made them: WOFF with all letters.
