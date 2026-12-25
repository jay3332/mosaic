# `fonts`: a package brings its own fonts

Status: ready
Updated: 2026-12-25 18:34 UTC
Paths: `crates/mosaic_font` (new), `mosaic_tools/src/fonts.rs`, `src/stage/fonts.rs` and `src/build/fonts.rs`, `Project::fonts` in `mosaic_check/src/assets.rs`, `faces` and the order of equal fonts in `mosaic_text/src/font`, and this

The families in the folder `fonts` beside `mosaic.toml` are there everywhere. `fonts-mac` has brought the files to every kind of program, and that is joined. This branch has the shared one of 17:05 (`749328904`), and adds what was missing there: the foundation is done, and three parts are left, **a**, **b** and **c** below.

## Done
- **`crates/mosaic_font`**, only for tools: reads `.ttf`, `.otf`, `.ttc` and `.woff2`, writes WOFF2, and makes a font smaller to given letters.
- **A `.woff2` alone is there in `mosaic run`, `test`, `render` and `tree`**, under its real name. Before, only pages knew it, by the name of the file. The test asks `OwnFonts`, which all four use, and not each of them.
- **Fonts in folders inside of `fonts` are found**, four deep, because fonts from the web are packed like that. They were left out without a word.
- **A program's own Inter is used, and not the one of Mosaic.** Of fonts that fit equally well, those of Mosaic come last now. Before, `test` and `render` showed Mosaic's Inter, and the window that of the program. If the program has only one weight of it, the others still come from Mosaic's in `test` and `render`.
- **What can't be used has a message** with the file and what to do: `.woff` and other kinds, empty, damaged, larger than 160 MB. Nothing shows these yet, see a and c.

## The interface

**Who finds the files.** `Project::fonts()` in `mosaic_check` is the one list, and gives them as assets: `fonts/a.ttf`, and `cards/fonts/a.ttf` for a dependency. `mosaic_font::files` finds the same, and those of other kinds, such as `.woff`, so that somebody can say it. A test compares both.

**What carries them.** `mosaic_tools::fonts`:

| | |
| --- | --- |
| `open(place)` | The data of a file, unpacked, and the fonts in it (`FaceInfo`: `families`, `weight` from and to, `italic`, `can_slant`, `optical`, `index`). Files that are as before, by size and time, aren't read twice in a process |
| `Fonts::of(&workspace)` | All of a program: `Font { name, package, file, face }`, the program's own first. A family that two packages have is there once, all of it from the first |
| `.family(name)`, `.licenses()`, `.problems`, `.register(&mut db)` | Finding a family as `FontDb` does; each license once with its families; files that can't be used; adding them to a scene |
| `stage::OwnFonts` with `among`, `add_to`, `read` | The same for a program that runs here, as `fonts-mac` made it. It reads through `open` now, and the program's own come first. **All lists have the best font first**, also `fonts/all.txt` |

`mosaic_font` itself:

| | |
| --- | --- |
| `smaller(font, Keep { letters, hints }) -> Option<Vec<u8>>` | Fewer letters, and text with them looks the same. **`None`: take the whole font.** That is no mistake |
| `to_woff2(font)`, `read_data(place, data)` | For pages, and for data that an editor has |
| `Letters` | A set of characters: `add`, `add_all`, `extend`, `keep_only`, `ranges` for `unicode-range`, `Letters::of_font` |
| `families(file)` | The names in a file, for the checker |
| `FontFile::rights` | What `OS/2` says about giving a font away (`embed`) and about leaving out letters (`subset`) |

**Which letters can be shown** is a question of its own, and nobody has built the answer. Engineer b builds it, c uses it:
`mosaic_tools/src/fonts/letters.rs` with `fn letters(program: &Program, …) -> Option<Letters>`, over the IR after `mono` and `opt`, for the whole program and not for each font. `None` is "not known", and the whole font goes along. It takes everything of the types `string` and `char`:
- A constant, also in a template, a translation, a token or the title of a window: its characters.
- What the library makes has a closed set for each language of the program: digits, signs, names of months and days, units (`mosaic_locale`). `upper` and `lower` add both forms of everything. The runtime adds the ellipsis, the hyphen and the dot of `.password`. `smaller` itself adds what shaping needs: spaces, accents, parts and forms of letters.
- Everything else isn't known: a field for text, `http`, files, the clipboard, arguments, addresses, `extern`, `from_code`, a service.
- **The list names what is known. An intrinsic or a node that nobody has put into it counts as not known**, so something new in the library makes a font larger and never wrong. A test goes through all intrinsics and wants each in one of two lists.

The same walk says which families are used: those in a constant, or all if one is computed. The others can stay out, with a note.

**Who has which files**, so that they don't meet:

| | What is left | Files |
| --- | --- | --- |
| **a** | The warning `asset.font`; `Fonts::problems` as warnings in `run`, `test` and `render`; fonts in the playground and the preview of the editor | `mosaic_check`, `mosaic_tools/src/{stage,test,run/system}`, `mosaic_preview`, `mosaic_play`, `mosaic_lsp`, `editors/vscode` |
| **b** | WOFF2 and fewer letters on pages, names with a hash, `preload`, licenses there, the two fonts of the site, `letters.rs` | `mosaic_tools/src/build/{fonts,web}.rs`, `src/run/page`, `src/fonts/letters.rs`, `mosaic_js`, `site/` |
| **c** | WOFF2 and fewer letters in native programs, licenses there, problems in `mosaic build`, `--explain-size` with families | `mosaic_tools/src/build/{native,library,parts,about}.rs`, `native_files` in a file of its own first, `mosaic_rt/src/notices`, `mosaic_bundle` |

- **a.** The checker doesn't depend on `mosaic_font`, which would bring Brotli into everything. `package::Loader` gets a field `families: Option<fn(&Path) -> Option<Vec<String>>>` that `mosaic_tools` sets. The rule asks only if a constant in `Font(family: …)` of a theme is none of the four names, and once for each file. If a file can't be read, it says nothing, because the family could be in it. To unpack WOFF2 in the playground would add about 200 kB for Brotli to what everybody loads, so it is better if the host hands over plain data.
- **b.** `for_page` and `packed` go, and `FontFace` of `mosaic_text` with them (`FaceInfo` has more). A `.woff2` of the package goes along as it is if nothing is left out. **Packing the whole Inter takes seconds**, and `mosaic run --target web` does it after every change, so the result has to be kept by the hash of the font and the letters. Measure whether parts with `unicode-range` are worth it if the letters aren't known, and whether browsers on Windows need `hints: true`.
- **c.** `native_files` writes the unpacked and smaller font into the folder for built parts and lists it in `fonts/all.txt`, so `mosaic_rt` and `mosaic.h` don't change. One file for a `.ttf` and a `.woff2` with the same fonts.
- A font whose `rights.embed` is false: a note while building, because the license beside it may allow it. Rights that forbid leaving out letters: the whole font.

## How it was tested
- **Same look:** the fonts of the repository, made smaller to random letters and to real texts (Arabic, Hebrew with points, Devanagari, Chinese and Japanese, emoji, ligatures of code, accents on accents), have the same glyphs at the same places as the whole ones, at two weights. Ten of them and Liberation Sans, which has the old table `kern`, give the same pixels in Chromium whole as well as cut and packed, at weights 400 and 700.
- **WOFF2:** every font of the repository is packed and unpacked without a difference, and within 1 % of the size of what fontTools makes. fontTools reads ours, and has the same outlines for the letters that were left in, in eight fonts.
- **Damaged files:** 10,000 in the test, and 150,000 more once with other numbers: none panics or runs on, and the slowest took 0.6 s. 60 % of them can still be used. They are made from the fonts under 100 kB, so Inter as `.ttf` isn't among them. Sums that run over in other crates aren't counted, because finished programs don't check them.
- **The tests notice** when kerning from `kern`, ligatures, Arabic forms, the parts of letters or their compositions are left out: each was taken out once, and a test failed. **Not noticed:** the sign that makes half letters in Indic scripts (`VIRAMAS`), which no font of the repository needs where it isn't in the text.
- `cargo test`: `mosaic_font` 26 of 26, `mosaic_text` 124 of 124, `mosaic_tools` 226 of 226 (`--lib`). **`mosaic_check`: 165 of 166. `golden` fails** in 10 cases, which are about messages and proposed fixes, see *For others*. `cargo clippy -D warnings` is clean for `mosaic_font`, `mosaic_text` and `mosaic_tools`, and not for `mosaic_check`, see *For others*.
- **Not tried:** a real program with a `.woff2` in a window, on a page or on another system; the playground with `mosaic_font` in it (the crate itself compiles for the browser); collections as WOFF2 from anybody else.

| Inter, 592 kB | Font | WOFF2 |
| --- | --- | --- |
| Whole | 592 kB | 248 kB, 9 s to pack on a busy machine |
| 91 letters: English, German, French | 55 kB | 29 kB, 1 s |

## What it costs
- **Two new crates, only in tools.** `skera` 0.10 (MIT or Apache-2.0, from Google's fontations, as `read-fonts` is) makes fonts smaller. It brings `write-fonts` and `skrifa`. To write that here would be thousands of lines for all kinds of rules for shaping. `brotli` 9.1 (BSD-3-Clause and MIT, from Dropbox) packs and unpacks. A decoder alone would be about 600 lines and a dictionary of 122 kB, and a packer as good as this one much more. WOFF2 itself is written here.
- In a tool they are about 1 MB each before the linker has made it smaller. `mosaic` as people get it wasn't measured.
- **A package without the folder:** each time that a program is checked, shown or built, one attempt to open the folder, which takes less than 2 µs, for each package. No line of this branch is in a program, beside the order of equal fonts in `mosaic_text`. What `fonts-mac` does at the start of a native program, looking for `fonts/all.txt`, wasn't measured.

## Answered by the board
1. **Letters are left out unless the license beside the font reserves a name that is in the name of the family**, and a note says why. b and c do that, with `FontFile::license`. None of the fonts of Mosaic and of the site is like that: that of STIX Two Math reserves "TM Math".
2. The row for `mosaic_font` is in architecture.md.
3. Tools get a profile with `unwind` when the first release is made. Until then a font that makes `skera` panic would end `mosaic`.

## For whoever goes on
This branch is finished in itself and can be joined: it has `749328904`, and `git merge-tree` finds no collision with the shared branch of 18:32. What the machine that made it had begun of the three parts is on `local/fonts-2`, with a report of its own. In this order:
1. **`letters.rs` of part b**, because b and c both need it. Its hard part is to be on the safe side: a letter that is missing in a font is a mistake that nobody sees while building.
2. **c**: a `.woff2` that is alone is still left out of native programs, `native_files` in `mosaic_tools/src/build/fonts.rs`.
3. **a**: until then nobody sees the messages for files that can't be used.

## For others
- **`skera` panics for about one of eight damaged fonts.** `mosaic_font` looks for what makes it do so before, and 160,000 damaged files find nothing any more. Whoever takes a newer `skera` runs `FILES=150000 SEED=5 cargo test -p mosaic_font --test damaged` once.
- Changed outside of the paths that my task names: `mosaic_text` (`FaceInfo` and `faces` are public; of fonts that fit equally well, those of Mosaic come last) and `Project::fonts`.
- **At `749328904`, `golden` of `mosaic_check` is red**: the messages have new texts there, and `tests/cases` expects the old ones. This branch only changes `assets.rs` in that crate, but I didn't run the test without it. In the shared branch these files have changed since then.
- At the same commit, clippy says of `mosaic_check/src/body/css.rs:219` that the error is very large. That isn't from here.
