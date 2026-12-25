# Corrections of the second look at the syntax
Status: working
Updated: 2026-12-25 17:38 UTC
Paths: `crates/mosaic_lsp/src/formatting.rs` and `closed.rs`, `crates/mosaic_check/src/comps/rules/labels.rs`, `crates/mosaic_base/src/render.rs`, and for the board's answers `crates/mosaic_syntax`, `crates/mosaic_fuzz/src/grammar`, `crates/mosaic_check/src/codes/syntax.rs`, chapters 2 and 3 of `spec`, `spec/check_grammar.py`, `spec/diagnostics.py`, `crates/mosaic_bind/src/write.rs`, `docs/design/language.md` and `docs/guide/02-views.md`, their tests, and this report.

What [`look-syntax.md`](look-syntax.md) names under *For others*, corrected. B1, B3 and C4 are the places in the lists there.

## Done

- **Typing `}` deleted or repeated code** (B1). Of the changes for the whole item only those between the opening line and this one were sent. Now nothing is chosen from changes by lines: `closed.rs` cuts the old and the formatted text into tokens, comments and strings, and the thing that was closed takes over what stands *between* them. So nothing can get lost or come twice, however the lines around it are broken. What is around it stays. If the formatter would begin the first line somewhere else, all lines move with the one that is there. The result is read again before it is sent, and only sent if it has the same tokens, comments and tree. In one case nothing happens although something could: an item with `static async`, which the formatter turns around, or an import whose names change places.
- `range` doesn't have this mistake: it sends all changes of the items that it formats.
- **Line breaks of Windows stay** (B3) in `whole`, `range` and `on_type`. A tidy file has no edits.
- **Buttons in buttons took twice as long with each level** in the checker. The shared branch has corrected `Name::add` at the same time, in the same way, so its version stands. New is `crates/mosaic_check/tests/nesting.rs`: the forms of `mosaic_syntax/tests/nesting.rs`, which stand in `tests/common/forms.rs` there now, and 31 forms with views in one another, up to 60 and 120 levels, all of a kind in one project. The limit is 10 seconds, and each step takes about one. With the old `Name::add` it stops at 24 levels. Nothing else was found that doubles.
- **Messages show what characters do** instead of doing it: `<U+202E>` for those that turn text, control the terminal or end a line, in the line of source, the message, notes, fixes and the path. The marks below stand at the right columns. `mosaic check` was safe before: it has its own way in `mosaic_tools/src/report`, which writes U+FFFD for each.
- **`set when = hover(…)` had messages already** (C4). The report was wrong there: `template.property` says that `Button` has no property `when`, and `name.unknown` that there is no `hover`. The same for `View` and `Row`, and inside of a `when`. There is a case in `templates.txt` now, and nothing else has changed.

## How it was tested

All on the shared branch of 15:51, on Linux, beside the work of others.

- `cargo test -p mosaic_lsp -p mosaic_base`: all pass, 31 tests in the modules, 85 sessions, and 13 of `mosaic_base`.
- `cargo test -p mosaic_check --lib --test nesting`: all pass, 90 and 3. `--test golden` for `CASES=templates,components,views,habits`: passes. The other files of cases weren't run on this state.
- `cargo test -p mosaic_syntax --test nesting`, whose forms have moved: all 7 pass. The other tests of that crate belong to the other part of this branch.
- `cargo clippy -p mosaic_lsp -p mosaic_check -p mosaic_base -p mosaic_syntax --all-targets --no-deps -- -D warnings` and `cargo fmt --check`: clean.
- `src/closed/tests.rs` types `}` in 1,500 random programs and in items from all files of `std` and `examples`, with line breaks, comments, `,` and `;` put in or taken out in random places: about 10,500 places. The check asks neither the lexer nor `closed.rs`: without white space and what the formatter may take away, both texts are the same, and so are their trees. Once with other seeds: 69,000 places in the library, and random programs for a minute; nothing was wrong. In 62 of 5,300 places in random programs nothing happens although the formatter has something to say, all of them because of `static async`.
- With the lines of a closed block in random columns and tidy code around it, the result is the tidy code each time, with both kinds of line breaks.
- With the old `Name::add`, `things_around_others` ends at 24 levels after 11 seconds.

**What nobody tried**: a real editor, with the extension; `mosaic_play` with these sources; fixes and completion in files with Windows line breaks, which still write `\n`.

## Questions

1. Should names like `Δx`, `λ_max` and `цена_usd` be warned about? They are clear to read, and usual in formulas. Proposal: warn only if every letter of the other script looks like a Latin one, as in `сafe` with a Cyrillic `с`. Until then it is as decided: each name with letters of both. The answer says "a word". Taken as the part between two `_`, `λ_max` and `цена_usd` have no warning, but `Δx` has one.
2. Should stars in different columns stay as they are? A block comment with a triangle of stars, or with a list like `* a` and `  * b` below it, begins every line with a star, so all of them come below each other and the drawing or the list is lost. Proposal: move all lines by as much as the first one if the stars after it aren't in one column. Until then it is as decided, which is also what Prettier does.

## For others

- **`mosaic_js`**: `src/code/view/plan.rs:17` and `:19` have three imports that nothing uses, on the shared branch too.

## To go on

- **Finished**: the five corrections, each with its test. Nothing is half done.
- **Next**, for anybody: whether the editor should turn the line breaks of fixes and completions, see above. Nobody looked which editors do that by themselves.

## What the board decided

The answers to the six questions of [`look-syntax.md`](look-syntax.md), each in a commit with its test, and then checked by somebody who believed none of it.

1. **Text that isn't turned back is an error**, and so is a carriage return, U+0085, U+2028 or U+2029 in a `//` comment. The rule in chapter 2, *The direction of text*: each character that turns the text needs its own U+202C or U+2069 behind it, nested like brackets, before the text ends. A block comment is one text, also over several lines and with comments in it. In a string with values each piece between them is one, because the code of the value would be turned as well: `"\u{2068}$name\u{2069}"` with the characters themselves is an error, and the certain fix writes them as escapes, which mean the same. Text that is turned back stays a warning, and so do characters in names that nobody sees. Brackets are stricter than Unicode, where U+2069 also ends what began behind its U+2066: with a line break between the two that some editors know and others don't, that wouldn't be true.
2. **Names stay as they are written.** One warning for each name that isn't in the composed form, with one fix that changes all of its places in the file. The fix is certain only if no other file can know the name: variables of `let`, `var` and `for`, and constants, functions, types and components without `export`. In all other cases (behind a dot, in front of `:`, in an import, a field, a parameter, a state) it asks, and says that other files have to be changed as well. It also asks if the file has another name that would become the same, or any error. In some letters of Hindi and Bengali the composed form is the one with two characters. And one warning for a name with Latin letters and Cyrillic or Greek ones; see the first question for what that means for `Δx`.
   The tables of Unicode 18 and the code around them make `mosaic.wasm` 9.3 kB larger with brotli (1,495,143 bytes, and 1,485,888 with only the second warning; `node playground/build.mjs`, brotli 11 with a window of 24, before the shared branch of 17:05). That is below the limit of 10 kB, but not by much. The check added about 30 lines to this part, and nobody has measured it again. `mosaic_base` has a table for taking letters apart, too, but it follows the rules of Apple's file systems and has no order of signs.
3. **`self.Card { }`**: `WithChildren` in chapter 3 doesn't begin with `self`, as in the parser.
4. **`99999999999999999999px`** is `syntax.number` in chapter 2, too.
5. **Stars move with a comment** if every line after the first begins with one: they stand one column right of the `/*`. An empty line between them is a line without a star, so such a comment stays. See the second question for drawings.
6. **Wide letters are one column.** The guide had no sentence about the 110 columns, so chapter 2 of it has one now.

`spec/check_grammar.py` and the recognizer in `mosaic_fuzz` follow 1, 3 and 4. The parser did 3 and 4 already.

**What the check found**, all corrected, the first four and `mosaic bind` with a test:

- `"\` and U+202E behind it: the certain fix wrote a second `\`, so the text became `\\u{202e}`. Now it takes the first one for the escape, and asks.
- In `extend A`, `let é = a⏎.b(é)` means a member `é` in the value, which can stand in another file. The fix was certain all the same, because the line break was taken for the end of the statement.
- The formatter changed its own result once more for a block comment with two carriage returns in front of a line feed. The random programs of its tests have such comments and those with stars now.
- `цена＿` got the warning about Latin letters because of the wide `_`. Two notes weren't true for all names: that most keyboards write a letter as one character, and that the file has "the other" name.
- The explanation of `syntax.character` said nothing about names.
- `mosaic bind` wrote characters that turn the text into strings as they are, which are errors now. It writes escapes.
- `spec/diagnostics.py` took the names of files in the designs, such as `runtime.rs`, for codes of messages. Eight of them stood in appendix C.

**Tested**, with other builds running on the machine (load 18 to 30 on 4 cores). At the end, on the shared branch of 17:15:

- `cargo test -p mosaic_syntax`: all pass. `cargo clippy -p mosaic_syntax --all-targets --no-deps -- -D warnings` and `cargo fmt --check` are clean. `MUTATIONS=200000` for `--test mutations` and `FORMAT_ROUNDS=15` for `--test format disturbed`, 60,000 programs: pass.
- `spec/check_grammar.py`: 635 of 635 files, no problems. `spec/build.py --check` and `spec/diagnostics.py --check`: clean.
- 35,000 random programs of comments and strings with characters that turn the text or end lines, in the parser and in `spec/check_grammar.py`: both take and refuse the same ones, but for 31 that have a block comment with a line break within `${…}` of a string on one line. That is C15 in `look-syntax.md`.
- `cargo test -p mosaic_fuzz --no-default-features --features syntax grammar`: all 5 pass.
- About 180 texts read by hand: text turned in one piece of a string and back in the next, in comments in comments, in raw strings, at the end of a file; names in Persian, Hindi, Bengali, Japanese and Vietnamese, with joiners and emoji; comments with stars in lists, arguments, imports, arms and before `}`, each formatted twice.
- The tests of `mosaic_check`, `mosaic_tools` and `mosaic_bind` are still running.

Before the check, by the one who built it:

- `composed()` against the Python package `unicodedata2` 18.0.0: 1,811,933 texts, none differs.
- 380 names in `mail`, `notes`, `orca` and `puzzles` got an accent of their own, one at a time in one file. For 29 the fix was certain. After `mosaic fix` the package had no error in any of these cases.
- Files with 80,000 odd names, uses of one, signs on one letter, or characters that turn text take `mosaic fmt --check` at most 0.12 seconds. A string with 80,000 pieces that aren't turned back takes 1.5, and one with 20,000 takes 0.36.
- The bench of `mosaic_syntax` with 5,000 lines takes 4,118 million instructions instead of 4,108 (callgrind).

**Not tested**: the message in the editors, and the playground's page with the new module.

**For others**

- 20,000 variables in one function take `mosaic check` 14 seconds, also with ordinary names. `mosaic fmt --check` reads the same file in 0.02.
- `local/attack-fix-syntax` changes the same places. Taking it in conflicts in `tests/grammar/right.txt` and `wrong.txt`, `language.md` and `check_grammar.py`; both sides are cases or sentences to keep.
