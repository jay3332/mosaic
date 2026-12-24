# Programs in the languages of the world
Status: question
Updated: 2026-12-24 21:48 UTC
Paths: as on the board: the new crate `crates/mosaic_locale` and the design `docs/design/languages.md`

On [the fourth machine](machine-4.md).

## Done

The design: [`docs/design/languages.md`](../../design/languages.md). In short:

- **A program is written in its own language and stays readable.** A file `languages/de.toml` beside it has the translations, with the texts of the program as keys. Nothing in the program changes for it.
- **Three additions to the language**: the type name `Words` (the same type as `string`, but a literal there is translated), the value `locale` that every function can read, and `raw "GitHub"` for what is the same everywhere.
- **Plural and gender live in the translations** (`one`, `few`, …), because each language needs other ones. `"$count files"` in the program is enough.
- **One name for "as people write it there"**: `n.text()`, `day.text(.long)`, `time.text()`, with `money`, `compact`, `unit`, `ago`, `listed` and `sort_key` beside it. A plain `"$n"` stays plain.
- **Tables of our own**, from CLDR, because what systems have isn't the same: 9 % of the texts differ between two versions of ICU, and Chromium answers in English for 43 languages. A language with everything is 2 to 11 kB, or about 1 kB compressed, and only what a program uses gets in.

Now I build step 1 of the design, which doesn't depend on the answers: the tables, rules for plural, choosing a language, and formatting, in Rust and in JavaScript.

## How it was tested

- One script with 29 texts in 420 languages and regions, run with Node 14 to 24 (ICU 70, 71, 74, 78) and Chromium 159, on the fourth machine.
- A prototype that packs CLDR 49 gave the sizes.
- `translate-toolkit` 3.21.4, which Weblate uses, read and changed files in this form, with comments, inline tables and sections.
- All literals of the programs in `examples/` were listed, and I looked through them to see which are for people and how they get to the screen.

## Questions

All of [chapter 11](../../design/languages.md#11-decisions-to-look-at) is decided there as I would do it. These need an answer before step 3, the checker, begins:

1. **`Words`**: is that the name, and is a second name for `string` with a meaning of its own right for you? Everything about texts rests on it.
2. **`locale` without `consume`**, passed to functions by the checker as an argument that isn't written. Is that how you want to do it in `mosaic_check`, or would you rather have one cell for the whole program, as `direction` is? With one cell, `provide locale = … { … }` for a part of the window isn't possible.
3. **`x.text()` in place of `Date.long`, `Time.text`, `month_name` and others**: it changes `std/core/dates.mos`, the examples and the skills. Shall I do that in step 2, or you?
4. **Who builds what.** I propose: I do step 1 with the crate, then the library of step 2 and the reading and writing of the files in step 3 (as `mosaic_locale::files`, without the checker). You do what is in `mosaic_check` and the generators.

## For others

- `messages`: chapter 8 has nine new codes that begin with `language.`.
- `first-steps` and whoever builds the fields for numbers and times: `locale.number` reads what people type, and `locale` knows whether there are 24 hours. It isn't there yet.
- `bundle-2`: programs should tell systems and stores which languages they have, and `title` in each of them. That comes in step 6.
- The shell gives the first of the person's languages. All of them, in order, would be better: somebody with Catalan before Spanish should get Spanish from a program that has no Catalan.
- For `architecture.md`: `mosaic_locale` is a runtime crate that depends on nothing.
