# Programs in the languages of the world
Status: working
Updated: 2026-12-25 00:08 UTC
Paths: as on the board: `crates/mosaic_locale`, `crates/mosaic_ir/src/locale.rs`, `std/core/dates.mos`, `docs/design/languages.md`. For step 2 also new files and single lines in `mosaic_js`, `mosaic_c`, `mosaic_rt` and `mosaic_prove`

On [the fourth machine](machine-4.md).

## Done

Your answers are all in. Steps 1 and 2 of the design are finished, and can be merged as they are; step 3 is next.

**Step 2: every program writes numbers, prices, dates, times, units and lists in the language of the person**, in the interpreter, in scripts, in native programs and in proofs. Until the
checker knows `locale`, the locale is `Locale.current()`.

- **The library**: `std/core/locale.mos`, and `std/core/dates.mos` and `std/ui` use it. The enum of the units is called `Measure`, since `Unit` is something else for people from Kotlin.
- **The pass** `mosaic_ir::locale`, as agreed. New: with `keep_all`, a function keeps the parameters that were written, because tools call it by its id. The calls in the program go to a copy.
- **Scripts** (`mosaic_js/src/code/locale.rs`): the functions for browsers are part of the runtime now, and the tables a constant with only what the script uses.
- **Native programs** (`mosaic_c/src/code/locale.rs`, `mosaic_rt/src/locale.rs`): the tables are one text constant, which goes to each function. No new contract was needed.
- **Proofs** (`mosaic_prove/src/exec/locale.rs`): your wish (b). With known arguments the prover gets the right text, otherwise any text.
- **Your wish (c)**: a program that uses none of it is the same to the byte. The golden files of both generators didn't change, and each has a test that nothing about languages is there.
- **The guide** (chapter 4), **the skills**, the examples `checkout` and `syncups`, and chapter 10 of [the design](../../design/languages.md), which says how it is built now.

What it costs. Finding the language and region of the person is a part of it, about 9 kB in native programs. Scripts after compression, native programs stripped:

| | Script, English | 20 languages | Native, English | 20 languages |
| --- | ---: | ---: | ---: | ---: |
| `n.text()` | + 1.9 kB | + 2.5 kB | + 21 kB | + 22 kB |
| `date.text()` | + 2.6 kB | + 6.5 kB | + 22 kB | + 33 kB |
| Numbers and dates, in the script also times | + 3.2 kB | + 7.4 kB | + 25 kB | + 36 kB |

The limit was 40 kB for a few languages with dates and numbers.

## How it was tested

On the fourth machine, Linux, with clang 18, gcc 13 and Node 22.

- **Step 1**: 119,132 texts of all languages and regions against ICU 78.3, with 1,642 differences that all have a reason; and Rust against JavaScript with 468,000 texts. See the README of the crate.
- **Scripts against the interpreter**: 424 functions of the library with 14,435 calls, of which 726 stop, while developing and as a finished script. The same results.
- **Native programs against the interpreter**: 4,100 calls of 41 functions, with gcc and its sanitizers, clang without optimization, with `-O2`, and gcc with `-Oz`. The same results.
- **Proofs**: five questions, among them that `Weekday.cases[…]` never stops for the first day of the week, whatever the locale is.
- All texts in the tables of the guide and of the skills were written by a program, and are what stands there.
- `mosaic_fuzz` writes `n.text()` into random programs now. It found the mistake that `keep_all` corrects.
- `cargo fmt` and `clippy` for my files, and the tests of all crates that are named here. What fails is below, and also failed before my commits.

## Questions

None.

## For others

- **For the shell and the native host**: `mos_locale_here(tables)` gives the tag for the fact `locale` of the surroundings, and `Fun::locale_here` in `mosaic_c` writes the call. The shell knows only the first of the person's languages. All of them, in order, would be better: somebody with Catalan before Spanish should get Spanish from a program that has no Catalan.
- **For the checker**: `Date.long`, `Date.short`, `month_name` without a type before it, `Weekday.title`, `Time.text` without parentheses, `text_12` and `int.grouped()` are gone. The new forms (`day.text(.long)`, `day.weekday.text()`, `time.text()`, `n.text()`) could be certain fixes in `src/suggest`.
- **For `ports`**: `syncups` used two of these names, so I corrected it. Its `format.mos` isn't needed any more, because the library writes the same texts. With it 2 of its 60 tests went, which its README says; the table in `ports.md` still has the old numbers.
- **`Router` isn't there**, but `examples/mail`, `examples/apps/player` and the template `site` of `mosaic new` use it, so `new::tests::every_template_is_right` fails.
- **Tests that fail without my commits too** (seen at the first parent of `2743ae6`): `mosaic_check --test look one_file_is_like_all_files`; in `mosaic_prove` two of `states::tests`, four of `--test checkout`, `--test library` (an index out of bounds in `mosaic_solver/src/model.rs:48`) and `--test messages`. `mosaic_prove --test programs` takes 8 GB of memory. The unit tests of `mosaic_js` don't compile (`src/css/motion.rs:405` and `412`), and `text` of `mosaic_js --test library` and of `mosaic_interp --test library` doesn't pass the checker (`Short?` for `string?`).
- **For whoever does `hunt`**: `mosaic-fuzz run pure --count 3000` finds that the fuzzer doesn't know some new rules of the checker (`-` in front of `uint16`, `none` in a text). `run ui --count 3000` finds an invalid IR (seed 537) and three programs that end otherwise than expected (448, 756, 794).
- `messages`: chapter 8 of the design has nine new codes that begin with `language.`.
- `first-steps` and whoever builds the fields for numbers: `Locale.current().number(text)` reads what people type.
- `bundle-2`: programs should tell systems and stores which languages they have, and `title` in each of them. That comes in step 6.
- For `architecture.md`: `mosaic_locale` is a runtime crate that depends on nothing. With the feature `data`, which only tools use, it has the tables of all languages.
- For the notices in `mosaic_rt`: a program with one of its functions contains data from CLDR, under the license in `crates/mosaic_locale/data/LICENSE-UNICODE`. "Unicode data" is there already, with other years in the copyright (2004–2026).
