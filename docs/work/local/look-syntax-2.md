# Corrections of the second look at the syntax
Status: working
Updated: @TIME@ UTC
Paths: `crates/mosaic_lsp/src/formatting.rs` and `closed.rs`, `crates/mosaic_check/src/traits.rs`, `crates/mosaic_base/src/render.rs`, and for the board's answers `crates/mosaic_syntax`, `crates/mosaic_fuzz/src/grammar`, `crates/mosaic_check/src/codes/syntax.rs`, chapters 2 and 3 of `spec`, `spec/check_grammar.py`, `docs/design/language.md` and `docs/guide/02-views.md`, their tests, and this report.

What [`look-syntax.md`](look-syntax.md) names under *For others*, corrected, and what the board has answered. B1, B3 and C4 are the places in the lists there. Then somebody else tried to break it, and found three more mistakes: they are marked with **second look**.

## Done

- **Typing `}` deleted or repeated code** (B1). Of the changes for the whole item only those between the opening line and this one were sent. Now nothing is chosen from changes by lines: `closed.rs` cuts the old and the formatted text into tokens, comments and strings, and the thing that was closed takes over what stands *between* them. So nothing can get lost or come twice, however the lines around it are broken. What is around it stays. If the formatter would begin the first line somewhere else, all lines move with the one that is there. The result is read again before it is sent, and only sent if it has the same tokens, comments and tree. In two cases nothing happens although something could: an item with `static async`, which the formatter turns around, and an import whose names change places.
- **Second look: the cursor could jump to the next line** after a `}`. If the formatter put this one where another `}` had been, the lines behind that one were deleted, with the cursor in them. Now the `}` that was typed and all behind it are no part of any change.
- `range` never had the mistake of B1: it sends all changes of the items that it formats.
- **Line breaks of Windows stay** (B3) in `whole`, `range` and `on_type`. A tidy file has no edits.
- **Buttons in buttons took twice as long with each level** in the checker. The shared branch has corrected `Name::add` at the same time, in the same way, so its version stands. New is `crates/mosaic_check/tests/nesting.rs`: the forms of `mosaic_syntax/tests/nesting.rs`, which stand in `tests/common/forms.rs` there now, and 31 forms with views in one another. The limit is 10 seconds.
- **Second look: `==` with types that hold each other twice doubled too**, and so did map keys and everything else that needs `Equatable`, `Hashable` or `Codable`. With `struct S1 { a: S0  b: S0 }` and so on, 27 levels took 31 seconds. The search in `traits.rs` now looks at each type once.
- **Second look: two lines let the checker run forever.** `struct S<T> { a: List<S<List<T>>>  b: List<S<Set<T>>>  c: T }` and `func f(x: S<int>) -> bool = x == x`. That is `generic.infinite`, but the same search came first and had 2^60 types to look at. Now it stops after 10,000, and the message comes at once.
- **Messages show what characters do** instead of doing it: `<U+202E>` for those that turn text, control the terminal or end a line, in the line of source, the message, notes, fixes and the path. The marks below stand at the right columns, if every character is one column wide: letters of Chinese or emoji move them, as before. `mosaic check` was safe before and knows wide letters: it has its own way in `mosaic_tools/src/report`. This one is for tests and examples.
- **`set when = hover(…)` had messages already** (C4). The report was wrong there. There is a case in `templates.txt` now, and nothing else has changed.

## How it was tested

@TESTS@

- `src/closed/tests.rs` types `}` in 1,500 random programs and in items from all files of `std` and `examples`, with the lines around it broken in odd ways: about 10,500 places. The check asks neither the lexer nor `closed.rs`.
- **Second look**, `tests/session/typing.rs`: an editor types letter by letter over the real protocol, makes the changes that come back, and goes on. Once as a plain one and once as one that closes brackets by itself, with five kinds of indentation, both kinds of line breaks, from nothing and in the middle of a file that is there, which is broken somewhere in a quarter of the cases. After each `}` the cursor is behind it, nothing behind it has changed, and it is the same program; at the end it is the program that was typed. The programs are three of its own, with braces in strings, comments, templates and matches beside letters of six scripts, random ones, and parts of `std` and `examples`. `MOSAIC_ROUNDS=15000 cargo test -p mosaic_lsp --test session typing`: nothing was wrong with 15,000 programs and 15,000 selections. Each run of the tests does 60 of both.
- **Second look**, 120 kinds of correct and wrong programs that grow (constants, structs, enums, aliases, type parameters, traits, functions, closures, components, templates, themes, patterns, loops, mistakes in each other), with 4, 16 and 40 levels, some with 250, through `examples/check.rs`, with the time and memory of each: all take below 0.4 seconds and 120 MB with 40 levels, but for the two above and what is under *For others*. The largest patterns with 250 rows take 2.3 seconds.
- **Second look**, `render.rs`: 5,000 random lines with tabs, wide letters, accents, line breaks of all kinds and characters that control a terminal, with places that begin and end anywhere.

**What nobody tried**: a real editor, with the extension; `mosaic_play` with these sources; fixes and completion in files with Windows line breaks, which still write `\n`. The protocol leaves it to the editor to turn them into its own, and nobody looked which do.

## Questions

1. Should names like `Δx`, `λ_max` and `цена_usd` be warned about? They are clear to read, and usual in formulas. Proposal: warn only if every letter of the other script looks like a Latin one, as in `сafe` with a Cyrillic `с`. Until then it is as decided: each word with letters of both.

## For others

- **`mosaic_ir`, `src/opt/value.rs`, `is_data`**: follows a list on every way to it. `const a0 = [1]`, `const a1 = [a0, a0]` and so on: the checker takes 0.2 seconds, and `opt` doubles with each line, 17 seconds with 30 and no end with 40.
- **`mosaic_ir`, `src/opt/eval.rs`**: with `struct S0 { a: int = 1 }`, `struct S1 { a: S0 = S0()  b: S0 = S0() }` and so on, `const x = S22()` takes 3.1 GB and 7 seconds in the checker, without a message. The limit of two million calls ends it, but each call leaves about 750 bytes. There should be a limit for how much a constant may hold.
- 20,000 variables in one function take `mosaic check` 14 seconds, also with ordinary names. `mosaic fmt --check` reads the same file in 0.02.

## For whoever merges

- The shared branch of 17:15 (`ac64bed1`) is in.
- `local/editor-preview` conflicts in one line of the table in `crates/mosaic_lsp/README.md`: keep `closed` in the first row, and the row of `preview`. Both add a module to `tests/session/main.rs`.
- `local/attack-fix-syntax` changes the same places. It conflicts in `tests/grammar/right.txt` and `wrong.txt`, `language.md` and `check_grammar.py`; both sides are cases or sentences to keep.
- `mosaic.wasm` gets 9.3 kB larger with brotli, see 2 below. The limit of the board is 10.
- `traits.rs` has another `Vec` than before: what is in it was seen, and isn't taken out again. That is right only because every part has to have the trait.

## To go on

- **Finished**: all corrections, each with its test. Nothing is half done.
- **Next**, for anybody: the two mistakes in `mosaic_ir` under *For others*.

## What the board decided

The answers to the six questions of [`look-syntax.md`](look-syntax.md), each in a commit with its test.

1. **Text that isn't turned back is an error**, and so is a carriage return, U+0085, U+2028 or U+2029 in a `//` comment. The rule in chapter 2, *The direction of text*: each character that turns the text needs its own U+202C or U+2069 behind it, nested like brackets, before the text ends. A block comment is one text, also over several lines. In a string with values each piece between them is one, because the code of the value would be turned as well. So `"\u{2068}$name\u{2069}"` with the characters themselves is an error, and the certain fix writes them as escapes, which mean the same. Text that is turned back stays a warning, and so do characters in names that nobody sees. Brackets are stricter than Unicode, where U+2069 also ends what began behind its U+2066: with a line break between the two that some editors know and others don't, that wouldn't be true.
2. **Names stay as they are written.** One warning for each name that isn't in the composed form, with one fix that changes all of its places in the file. The fix is certain only if no other file can know the name: variables of `let`, `var` and `for`, and constants, functions, types and components without `export`. In all other cases (behind a dot, in front of `:`, in an import, a field, a parameter, a state) it asks, and says that other files have to be changed as well. It also asks if the file has the other form as another name, or any error. And one warning for a name with Latin letters and Cyrillic or Greek ones.
   Taken literally the last one also means `Δx`, `λ_max` and `цена_usd`, see the question above. The tables of Unicode 18 and the code around them make `mosaic.wasm` 9.3 kB larger with brotli (1,495,143 bytes, and 1,485,888 with only the second warning; `node playground/build.mjs`, brotli 11 with a window of 24, before the last changes of the shared branch). That is below the limit of 10 kB, but not by much. `mosaic_base` has a table for taking letters apart, too, but it follows the rules of Apple's file systems and has no order of signs.
3. **`self.Card { }`**: `WithChildren` in chapter 3 doesn't begin with `self`, as in the parser.
4. **`99999999999999999999px`** is `syntax.number` in chapter 2, too.
5. **Stars move with a comment** if every line after the first begins with one: they stand one column right of the `/*`. An empty line between them is a line without a star, so such a comment stays.
6. **Wide letters are one column.** The guide had no sentence about the 110 columns, so chapter 2 of it has one now.

`spec/check_grammar.py` and the recognizer in `mosaic_fuzz` follow 1, 3 and 4. The parser did 3 and 4 already. Besides `mosaic_syntax` the changes are in chapters 2 and 3, `docs/design/language.md`, `docs/guide/02-views.md`, `crates/mosaic_fuzz/src/grammar` and the explanation of `syntax.character` in `crates/mosaic_check/src/codes/syntax.rs`.

**Tested**, with other builds running on the machine (load 18 to 30 on 4 cores):

- On the shared branch of 17:05: `cargo test -p mosaic_syntax` (all pass), clippy with `-D warnings` and fmt, `spec/check_grammar.py` (635 of 635 files, no problems), `spec/build.py --check` (clean).
- Before that: `MUTATIONS=200000 cargo test -p mosaic_syntax --test mutations`, now also with turned text, accents of their own and letters of two scripts (all pass), and the `grammar` tests of `mosaic_fuzz` (all pass).
- `mosaic check` and `mosaic fmt --check` with a program built from this branch before that: 628 files are formatted, the 40 examples and packages in `examples` have no message at all. The files of `std` can't be checked as a package. Checked one by one, they have no message of the lexer or parser but the one about `intrinsic`.
- `composed()` against the Python package `unicodedata2` 18.0.0: 1,811,933 texts, none differs.
- 380 names in `mail`, `notes`, `orca` and `puzzles` got an accent of their own, one at a time in one file. For 29 the fix was certain. After `mosaic fix` the package had no error in any of these cases.
- Files with 80,000 odd names, uses of one, signs on one letter, or characters that turn text take `mosaic fmt --check` at most 0.12 seconds. A string with 80,000 pieces that aren't turned back takes 1.5, and one with 20,000 takes 0.36.
- The bench of `mosaic_syntax` with 5,000 lines takes 4,118 million instructions instead of 4,108 (callgrind).
- `cargo test -p mosaic_check --no-fail-fast --lib --test spec --test certain --test golden --test examples --test library`, on the shared branch of 15:51: **`certain` and `golden` fail**, the others pass. `certain.txt` lacks `name.not_a_value: write …`, and in `golden` seven cases have other messages than expected: `angles, a number is wanted`, `calls, arguments in the order of another language`, `effects, errors that nobody looks at`, `gestures, keys`, `specs, statements do nothing`, `tests, services for a component` and `types, a value in a struct of its own`. None of them is a message about syntax, and in `mosaic_check/src` this branch changes nothing but the explanation of `syntax.character`. So they should fail on the shared branch in the same way; nobody ran them there. They aren't corrected here.

**Not tested**: the message in the editors, and the playground's page with the new module.
