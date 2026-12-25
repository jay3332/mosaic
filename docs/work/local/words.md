# `Words`: texts that people read, in their language
Status: ready
Updated: 2026-12-25 06:24 UTC
Paths: this report; in `crates/mosaic_check` a module of its own (`src/language`) and the lines that call it; `crates/mosaic_ir`, `crates/mosaic_locale`, `docs/design/languages.md`, and `Words` where the library shows something. Then `mosaic languages` in `crates/mosaic_cli/src/commands` and `crates/mosaic_tools/src/languages.rs`, and languages in `crates/mosaic_prove`

On [the fourth machine](machine-4.md). Step 3 of [`languages.md`](../../design/languages.md), with proofs for all languages from step 6.

## Done

- **`Words`** is a second name of `string`. The checker follows each literal to the place where it is shown, and knows by that which texts are for people. The library says `Words` wherever it shows or reads out something.
- **`raw "GitHub"`** is an expression: a text that is the same in every language. Before anything but a string, `raw` in the arguments of a component means what it meant.
- **All messages of chapter 8**: `language.missing`, `unused`, `hole`, `form`, `by`, `plain`, `pieces`, `number`, `mark` and `unknown`. Nobody sees any of them in a program without translations and without `language`, and nothing takes time there.
- **Translations are part of the program**: each text becomes a `match` over the language, with its holes before it. So the interpreter, scripts, native programs and the prover all speak all languages from the first day. Titles of the app and its windows are there for each language, for the system and for stores.
- **Forms go by what is shown**: `${views.compact()}` needs `many` in French, for "1,2 million", and "1.0 stars" isn't "1.0 star".
- **`mosaic languages`** lists the languages and what is missing in each, with everything that a translator needs, also as JSON; `--add de` and `--tidy`.
- **Proofs in all languages**: a statement is proved for each language of the program with any region, and an example says "the language is `de`". Many languages are looked at four at a time: a page with 12 texts and two `spec`s takes 0.14 s in one language, 0.18 s in 11 and 0.42 s in 31 (Linux container with 4 cores, release build, nothing else running: `cargo test --release -p mosaic_prove --features check --test languages -- --ignored --nocapture`). All at once, the prover gave up from eleven on.
- The skill has a guide for translating, and the designs of the tools and of proving have what belongs there.

## How it was tested

- `mosaic_locale`: 68 tests, and all 118 languages compared with ICU 78.3 in Node, among other things the form for whole numbers and for "1.0".
- `mosaic_check`: `tests/cases/languages.txt` for the messages, `tests/words.rs` for what the program says in each language. `mosaic_interp`, `mosaic_js` and `mosaic_c` run one program with forms, genders, marks and exact numbers in several languages, and compare what is shown.
- `mosaic_prove`: `tests/languages.rs`, eight programs, among them a button that is too narrow only in German, and a statement that `given locale.language == "en"` makes right.
- `mosaic_tools` and `mosaic_cli`: the lists, the changes in files, and that everything else in a file stays as somebody wrote it.
- With `a517ea97` taken in, every test that fails with `words` (examples, golden files, lowered programs, themes, the editor server, the prover's trees, style sheets, HTTP of `mosaic mcp`) was run on the shared branch on the same machine as well, and fails there in the same way. With the newest state, `8d7abc7e`, only `mosaic_check`, `mosaic_cli`, `mosaic_locale` and the web part were run again: what is new there is about `Link(to:)` in the gallery for terminals, `Vec3` twice in `suggest`, and `zone_offset` in JavaScript, which `44e2d664` corrects.

## Questions

1. **The specification**: [`words-spec.md`](words-spec.md) has two sections, for chapters 4 and 7, with a rule for each of the ten codes, and `language` in the table of `mosaic.toml`. May they go in as they are?

## For others

- **`mosaic_syntax`** has a new `ExprKind::Raw`, and chapter 3 of the specification a production `RawText`. Whoever matches on `ExprKind` treats it like the string in it.
- **`mosaic_ir`**: `App::titles` and `Window::titles`, `locale::LANGUAGE_INDEX`, `Evaluator::in_language`. Whoever makes an `App` or a `Window` by hand gives `titles: Vec::new()`. `mosaic_bundle` can write the titles for each language from there.
- **`std/ui`**: a new property that shows a text is a `Words`, not a `string`. The checker says so (`language.plain`) only in programs with translations, so please look at it when you add one. The label above a field was called `Words` and is now `FieldWords`.
- **`language.plain` and `language.number`** have a fix that somebody has to look at (`likely`), because `raw` can be meant as well. Only the new name of a hole is certain.
- **`mosaic_prove`**: `exec/locale.rs` knows which languages there are. `mosaic_locale/data/forms.txt` now also has how numbers are shortened (11.5 kB instead of 5.4), because the form of "1.2M" depends on it.
- **The test `library` of `mosaic_prove` takes more than 9 GB** and is stopped on a machine with 15 GB. It is the component whose name contains `App`. The same happens on the shared branch, at `c4bad279`.
- `docs/design/tools.md` and `docs/design/proving.md`: a row for `mosaic languages`, what is assumed about `Locale`, and its value. In a commit of its own.
