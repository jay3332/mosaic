# `fonts-2`: only the letters of a font that a program shows

Taken over by the Mac, 2026-12-25 18:53 UTC.

Status: ready
Updated: 2026-12-25 19:47 UTC
Paths: `mosaic_tools/src/fonts`, `mosaic_tools/src/build/{fonts,native_fonts,native,web,library,parts}.rs`, `mosaic_font/src/rights.rs`, `Notice` in `mosaic_rt/src/notices`, *Your own font* in `docs/guide/08-look.md`

What was left of [`fonts.md`](fonts.md): parts **b** and **c**. Of b, what makes pages faster at the first visit isn't here, see *What is left*.

## Done
- **`mosaic build` leaves out the letters that a program never shows**, on pages and in native programs, and also the hints that native programs never follow. If the letters can't be known, all of them stay, and a note says why: "The fonts have all of their letters, because people can type text."
- **Pages have WOFF2** in place of WOFF, under names with a hash of the data, `assets/fonts/Inter-5c4a6d95.woff2`, so a server can let browsers keep them forever. A font in the folder as `.ttf`, `.otf`, `.ttc` or `.woff2` is on the page under its real name. Before, a `.woff2` alone was there by the name of its file.
- **A font that the program never asks for isn't on the page**, with a note. In native programs it stays, because they look there first for letters that another font doesn't have.
- **Licenses that are beside the fonts go along:** `assets/fonts/licenses.txt` on pages, `licenses.txt` with all others in native programs.
- **Whoever may not be cut stays whole**, with a note: a font that says so itself, or whose license reserves a name that its family has.
- **`mosaic run` and `mosaic build --develop` do none of this**, because packing takes seconds. They take the files as they are.
- What was made is kept in the folder for built parts, so the next build doesn't pack again.
- `--explain-size` names the families in native programs.

| | Before | Now |
| --- | --- | --- |
| Page, Inter with a few lines of text | 316.2 kB | 21.4 kB |
| Page, JetBrains Mono with a line of code | 66.1 kB | 20.4 kB |
| Page, Inter, and people can type | 316.2 kB | 248.5 kB |
| Page, all fonts of [`show.mos`](fonts-2/show.mos), five files | 200.6 kB | 59.1 kB |
| macOS, Inter with a few lines | 592.6 kB | 38.7 kB |
| macOS, all fonts of `show.mos`, five files | 442.1 kB | 122.3 kB |
| Fonts of the site, whose letters aren't known | 46.7 kB | 45.8 kB |

"Before" on pages is computed for the `.ttf` files (each table packed with zlib), and the size of the file for each `.woff2`. For macOS it is the whole fonts, unpacked, as `--develop` takes them along. The first build with the whole Inter took 6.4 s and the next one 0.2 s, with a tool from the profile for developing on a busy machine.

## How it knows the letters
`fonts/letters.rs`: `Shown::of(&program)`, for the program after `mono` and `opt`, gives `letters`, `others` (why there can be any others) and `families` that are asked for (`None` if a name is computed). It doesn't follow where a text goes: every constant in the program counts. So a letter can be too many and none too few. **What it doesn't know counts as any letter**: a new function of the library makes fonts larger and never wrong.

- **Known:** constants, numbers, what the library writes in the languages of the program, both cases if the program asks for them.
- **Not known:** a `TextInput` or a view of the system, `http`, files, storage, the clipboard, JSON, functions in other languages, routes with a part that is text, and every program that uses `router`. **So most real programs have fonts with all letters**, among them the site. Of 37 programs in `examples`, all letters are known of `hello`, `counter` and `pomodoro`.

## How it was tested
- **No letter is missing in the examples** (`letters/truth.rs`): each of the 37 programs that have something to show runs, up to 12 things in it are pressed, and every letter in its tree is in `Shown`, also where others are possible. The test does it for a person who reads German, and I did it once for English too. None of them has translations, so there is one more with six languages (Arabic of Egypt, German, English, Hindi, Japanese, Russian) that writes numbers, money, dates, units, times and lists.
  It found one: the dot of a password. That was no mistake for anybody, because all letters stay where people can type.
- **No letter is missing in any language:** 15 functions of the library with all lengths and styles, for each language with a table and each of its regions.
- **Both tests fail if something is missing:** I took out the digits of Arabic and the text of a number once, and 408 texts of the library, `counter` and the program with translations were found.
- **Same pictures:** `plain` (Inter, JetBrains Mono) and `show.mos` (five fonts, ligatures, mathematics, slanted) are the same to the last byte with whole fonts and with cut ones, in headless Chromium and as a native program for macOS, linked with a library without windows. Chromium says that it draws each text that asks for a font of the program with that font, except for two letters in the line of mathematics. With the whole `site/fonts/math.woff2` it is the same two.
- The native program is the same as `mosaic render`, but for the same two letters, which come from the system there.
- `cargo test`: `mosaic_tools` 247 of 247 (`--lib`), `mosaic_font` 28 of 28, `mosaic_rt` 4 of 4 (`--no-default-features --lib notices`, the rest didn't run). After that two lines changed for clippy, and only `mosaic_font` and the 25 tests of fonts in `mosaic_tools` ran again. `cargo clippy --all-targets --no-deps -- -D warnings` is clean for `mosaic_tools` and `mosaic_font`. `mosaic_play` compiles for the browser.
- The comparison with the examples takes 70 to 100 s on a very busy machine, and is the slowest test of `mosaic_tools`.
- **Not tried:** a program in a window; packages for iOS, Android, Windows and Linux with fonts; browsers other than Chromium; whether text on Windows looks better with the hints that pages keep; canvases in the comparison with trees, because trees don't have their text.

## What is left
For pages, best first:
1. **If the letters aren't known, two files for a font:** one with `usual(languages)`, which is there, and one with the rest, each with `unicode-range` from `Letters::ranges`. A browser loads the second only when it needs it. This is what helps most real programs. Measure whether it is worth it below 100 kB. `usual` is no answer for Chinese, Japanese and Korean.
2. **`<link rel=preload>`** for at most two fonts of the first screen, simplest for what `font.body` names.
3. **`size-adjust` and the others** in a second `@font-face` with `src:local(…)`, so nothing jumps when the font comes. The numbers are in `hhea`, `OS/2` and `hmtx`.
4. The checks: Chromium with a slow network, a second visit that loads nothing, and the widths of 200 texts in the interpreter and in Chromium.
5. The time from a saved file to the new page in `mosaic run --target web`, with a font and without. `build --develop` takes 0.2 s with both.

For letters:
- **`router`:** a program with it is known only if nothing of its address is read but for `router.view(router.path)`. I left it as it is: no example has this as its only reason, so none would gain.
- `storage.get` counts as any text, although many programs only store what they know. It has to, if anything typed can be stored.
- `settings` asks for a family that is computed, by what `Shown` says. Nobody looked why.

Part **a** of `fonts.md` (the warning `asset.font`, problems in `run`, `test` and `render`, the playground) isn't in here.

## For others
- **An app with the title "Fonts" that has fonts can't be packaged:** `files` of the app has `fonts`, a name that packages need themselves. `check_files` in `mosaic_bundle/src/app.rs` compares the name of the command with the folder. The message doesn't lead to the title.
- **`FontFace` in `mosaic_text/src/font/info.rs` isn't used by anybody any more** and can go.
- A family can be several names with commas (`"Lato, Inter"`) in native programs. On pages, `family_list` in `mosaic_js/src/css/value.rs` makes one name of it, so none is found there. The documents only speak of one name.
- `every_kind_of_file_becomes_one_that_a_program_reads` writes a file with `:` in its name, which Windows doesn't allow, so there the test needs another name.
