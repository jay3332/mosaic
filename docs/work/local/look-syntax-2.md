# Corrections of the second look at the syntax
Status: ready
Updated: 2026-12-25 19:09 UTC
Paths: `crates/mosaic_lsp/src/formatting.rs` and `closed.rs`, `crates/mosaic_check/src/traits.rs`, `crates/mosaic_base/src/render.rs`, and for the board's answers `crates/mosaic_syntax`, `crates/mosaic_fuzz/src/grammar`, `crates/mosaic_check/src/codes/syntax.rs`, chapters 2 and 3 of `spec`, `spec/check_grammar.py`, `spec/diagnostics.py`, `crates/mosaic_bind/src/write.rs`, `docs/design/language.md` and `docs/guide/02-views.md`, their tests, and this report.

What [`look-syntax.md`](look-syntax.md) names under *For others*, corrected, and what the board has answered. B1, B3 and C4 are the places in the lists there. Then somebody else tried to break it, and found three more mistakes: they are marked with **second look**.

**Everything that is here is finished and tested. Two things are for a branch of its own, `look-syntax-3`**: that fixes and completion keep the line breaks of a file, which the board has decided (*To go on* has the functions), and the size of `mosaic.wasm`, which nobody measured again after the last corrections. It was 9.3 kB larger, and the board's limit is 10.

**The last commit with code, `88e943453`, was tested at 19:08 UTC**, with the shared branch of 17:58 in it. Where something below says "not run", this is newer:
- `cargo test -p mosaic_check --test golden`, all files: six cases fail, and they are **the same six, word for word**, as on the shared branch that this is based on (`Whole` 51823602025). So none is from here.
- `nesting`, `precedence`, `spec`, `lowered`, `targets`, `themes`, `words`, `random` and `random_packages` of `mosaic_check` pass.
- `cargo clippy --all-targets --no-deps -- -D warnings` is clean for `mosaic_check`, `mosaic_lsp` and `mosaic_syntax`.

## Done

- **Typing `}` deleted or repeated code** (B1). Of the changes for the whole item only those between the opening line and this one were sent. Now nothing is chosen from changes by lines: `closed.rs` cuts the old and the formatted text into tokens, comments and strings, and the thing that was closed takes over what stands *between* them. So nothing can get lost or come twice, however the lines around it are broken. What is around it stays. If the formatter would begin the first line somewhere else, all lines move with the one that is there. The result is read again before it is sent, and only sent if it has the same tokens, comments and tree. In two cases nothing happens although something could: an item with `static async`, which the formatter turns around, and an import whose names change places.
- **Second look: the cursor could jump to the next line** after a `}`. If the formatter put this one where another `}` had been, the lines behind that one were deleted, with the cursor in them. Now the `}` that was typed and all behind it are no part of any change.
- `range` never had the mistake of B1: it sends all changes of the items that it formats.
- **Line breaks of Windows stay** (B3) in `whole`, `range` and `on_type`. A tidy file has no edits.
- **Buttons in buttons took twice as long with each level** in the checker. The shared branch has corrected `Name::add` at the same time, in the same way, so its version stands. New is `crates/mosaic_check/tests/nesting.rs`: the forms of `mosaic_syntax/tests/nesting.rs`, which stand in `tests/common/forms.rs` there now, and 31 forms with views in one another. The limit is 10 seconds.
- **Second look: `==` with types that hold each other twice doubled too**, and so did map keys and everything else that needs `Equatable`, `Hashable` or `Codable`. With `struct S1 { a: S0  b: S0 }` and so on, 27 levels took 14 seconds of the processor, and 40 didn't end. The search in `traits.rs` now looks at each type once.
- **Second look: two lines let the checker run forever.** `struct S<T> { a: List<S<List<T>>>  b: List<S<Set<T>>>  c: T }` and `func f(x: S<int>) -> bool = x == x`. That is `generic.infinite`, but the same search came first and had 2^60 types to look at. Now it stops after 10,000, and the message comes at once.
- **Messages show what characters do** instead of doing it: `<U+202E>` for those that turn text, control the terminal or end a line, in the line of source, the message, notes, fixes and the path. The marks below stand at the right columns, if every character is one column wide: letters of Chinese or emoji move them, as before. `mosaic check` was safe before and knows wide letters: it has its own way in `mosaic_tools/src/report`. This one is for tests and examples.
- **`set when = hover(…)` had messages already** (C4). The report was wrong there. There is a case in `templates.txt` now, and nothing else has changed.

## How it was tested

With the shared branch of 17:58 (`297bb270`) in it, on Linux, beside the work of others (load 25 to 45 on 4 cores):

- `cargo test -p mosaic_lsp -p mosaic_base`: all pass, 31 tests in the modules, 89 sessions, and 16 of `mosaic_base`.
- `cargo test -p mosaic_check`, not complete, because the machine was switched off. These pass: the 91 tests in the modules, `certain`, `described`, `documents`, `examples`, `index`, `index_components`, `index_look`, `large`, `library`, `look`, `nesting` and `stacks`.
- **Not run to the end on this state**: `golden`, `precedence`, `random_packages` and `spec`, which were stopped by a limit of time, so nothing is known about them, and `lowered`, `random`, `targets`, `themes` and `words`, which weren't begun. `golden` is the most important: on the shared branch of 15:51, before the change in `traits.rs`, it passed with `CASES=templates,components,views,habits`. On the shared branch it fails in six cases (`Whole`, 51823602025, at `60309659`): `gestures, keys`, four in `habits` (`borders`, `fonts`, `percentages as text`, `tokens as texts`) and `services, an implementation that does more than its service says`. Compare with those.
- `cargo fmt --check` for `mosaic_lsp`, `mosaic_base`, `mosaic_check` and `mosaic_syntax`: clean. **Clippy didn't get as far as `mosaic_check` and `mosaic_lsp`** after the second look; it was clean before that. Run `cargo clippy -p mosaic_base -p mosaic_check -p mosaic_lsp --all-targets --no-deps -- -D warnings`, and look at `traits.rs`, `formatting.rs`, `tests/session/typing.rs`, `tests/nesting.rs` and the tests in `render.rs`.
- The last commit in `tests/nesting.rs` takes away two lines that did nothing, and wasn't compiled.

- `src/closed/tests.rs` types `}` in 1,500 random programs and in items from all files of `std` and `examples`, with the lines around it broken in odd ways: about 10,500 places. The check asks neither the lexer nor `closed.rs`.
- **Second look**, `tests/session/typing.rs`: an editor types letter by letter over the real protocol, makes the changes that come back, and goes on. Once as a plain one and once as one that closes brackets by itself, with five kinds of indentation, both kinds of line breaks, from nothing and in the middle of a file that is there, which is broken somewhere in a quarter of the cases. After each `}` the cursor is behind it, nothing behind it has changed, and it is the same program; at the end it is the program that was typed. The programs are three of its own, with braces in strings, comments, templates and matches beside letters of six scripts, random ones, and parts of `std` and `examples`. `MOSAIC_ROUNDS=15000 cargo test -p mosaic_lsp --test session typing`: nothing was wrong. That is up to 15,000 programs and 15,000 selections; those longer than 4,000 bytes are left out. Each run of the tests does 60 of both.
- **Second look**, 137 kinds of correct and wrong programs that grow (constants, structs, enums, aliases, type parameters, traits, functions, closures, components, templates, themes, patterns, loops, mistakes in each other), with 4, 16 and 40 levels, some with 250, through `examples/check.rs` with [`grow.py`](look-syntax-2/grow.py), with the time and memory of each: all take below 0.7 seconds and 120 MB with 40 levels, but for the two above and what is under *For others*. The largest patterns with 250 rows take 2.3 seconds.
- **Second look**, `render.rs`: 5,000 random lines with tabs, wide letters, accents, line breaks of all kinds and characters that control a terminal, with places that begin and end anywhere.

**What nobody tried**: a real editor, with the extension; `mosaic_play` with these sources; fixes and completion in files with Windows line breaks, which still write `\n`, see *To go on*.

## Questions

1. Should stars in different columns stay as they are? A block comment with a triangle of stars, or with a list like `* a` and `  * b` below it, begins every line with a star, so all of them come below each other and the drawing or the list is lost. Proposal: move all lines by as much as the first one if the stars after it aren't in one column. Until then it is as decided, which is also what Prettier does.

## For others

- **`mosaic_ir`, `src/opt/value.rs`, `is_data`**: follows a list on every way to it. `const a0 = [1]`, `const a1 = [a0, a0]` and so on: the checker takes 0.2 seconds, and `opt` doubles with each line, 17 seconds with 30 and no end with 40.
- **`mosaic_ir`, `src/opt/eval.rs`: a constant of structs in structs takes 3 GB in the checker**, without a message. The program:

  ```mosaic
  struct S0 { a: int = 1 }
  struct S1 { a: S0 = S0()  b: S0 = S0() }
  struct S2 { a: S1 = S1()  b: S1 = S1() }
  // … and so on up to S22
  const x = S22()
  ```

  Time and memory double with each struct: 17 take 0.4 seconds and 156 MB, 18 0.7 and 253, 19 1.1 and 445, 20 1.8 and 829, 21 3.4 and 1,582, and 22 6.7 and 3,116 (processor time of `examples/check.rs`). With 24 it asked for more than the 3 GB that it was allowed, and ended. Where it comes from: the default of each field is a function without parameters, and `call_generic` calls it again for each place, so the value is made anew each time instead of being shared. `rounds` allows two million calls, but counts calls and not values, and one call builds up to seven structs, because the lowest three levels are written out in place already. There was no `const.too_much` up to 22; whether it comes later was not seen. The same tree made by functions, `f21()`, has that warning. Proposal: keep the value of a pure function without parameters for the time of one constant, and give values a limit of their own. Then correct `is_data` above as well, because it goes through shared values again and again.
  `x == x` with the same structs in a component took 15 seconds with 27 of them. That was `traits.rs`, and is corrected.
- 20,000 variables in one function take `mosaic check` 14 seconds, also with ordinary names. `mosaic fmt --check` reads the same file in 0.02.

## For whoever merges

- The shared branch of 17:58 (`297bb270`) is in. It has 74 newer commits at 18:34, which aren't.
- `local/editor-preview` conflicts in one line of the table in `crates/mosaic_lsp/README.md`: keep `closed` in the first row, and the row of `preview`. Both add a module to `tests/session/main.rs`.
- `local/attack-fix-syntax` changes the same places. It conflicts in `tests/grammar/right.txt` and `wrong.txt`, `language.md` and `check_grammar.py`; both sides are cases or sentences to keep.
- `mosaic.wasm` gets 9.3 kB larger with brotli, see 2 below. The limit of the board is 10.
- `traits.rs` has another `Vec` than before: what is in it was seen, and isn't taken out again. That is right only because every part has to have the trait.

## To go on

- **Finished**: the corrections above, each with its test.
- **First**: the tests and clippy that didn't run to the end, see *How it was tested*.
- **Next: fixes and completion keep the line breaks of the file.** The board has decided it, and nothing of it is there yet. In `crates/mosaic_lsp/src`:
  - `with_breaks(text, line_break(&file.text))` from `mosaic_tools::files` does it. Nearly all goes through `protocol.rs`, `text_edit`, which knows the file: the fixes in `actions.rs` (`edit_of`, `fix_all`, `views`, `contain`) and the lines for imports in `completion/entry.rs`, `json`.
  - The one other place is `completion/entry.rs`, `json`: with `client.insert_replace` it writes `newText` itself. The texts with `\n` come from `completion/words.rs`, `values.rs`, `mod.rs` and `imports.rs`.
  - `formatting.rs`, `edits_of`, uses `text_edit` too, and must not get this twice: its texts have the right breaks, and one can begin with the `\n` of a `\r\n`, which would become `\r\r\n`. So give it a function of its own.
  - A fix can change another file, which may have other breaks. `edit_of` takes the file of each edit, so that comes right by itself.
  - Tests: `formatting_with_line_breaks_of_windows` in `tests/session/reading.rs` shows how, and `actions.rs` and `completion.rs` beside it have sessions for both.
- Then the two mistakes in `mosaic_ir` under *For others*.

## What the board decided

The answers to the six questions of [`look-syntax.md`](look-syntax.md), each in a commit with its test, and then checked by somebody who believed none of it. All of it works; nothing is half done.

1. **Text that isn't turned back is an error**, and so is a carriage return, U+0085, U+2028 or U+2029 in a `//` comment. Chapter 2, *The direction of text*: each character that turns the text needs its own U+202C or U+2069 behind it, nested like brackets, before the text ends. A block comment is one text, over all its lines. In a string with values each piece between them is one, because the code of the value would be turned as well: `"\u{2068}$name\u{2069}"` with the characters themselves is an error, and the certain fix writes them as escapes. Text that is turned back stays a warning. Unicode lets U+2069 also end what began behind its U+2066; the brackets don't, because some editors begin a new line between the two.
2. **Names stay as they are written.** One warning for each name that isn't in the composed form, with one fix for all of its places in the file. The fix is certain only if no other file can know the name: variables of `let`, `var` and `for`, and constants, functions, types and components without `export`. Otherwise it asks, and also if the file has another name that would become the same, or any error.
   **And one warning for a name that has Latin letters and Cyrillic or Greek ones, if every one of these looks like a Latin one**: `сafe` with a Cyrillic `с`, but not `Δx`, `λ_max` or `цена_usd`. The letters are `LIKE_LATIN` in `parser/letters.rs`, and accents don't count. It is Unicode's list of confusable characters for the letters of ASCII without `α`, `γ`, `σ`, `г` and five rare ones, whose shapes differ in the fonts of code, and with `ә` and `ӕ`. So `ρ_max` and `ν_max` have a warning, and `σ_max` has none.
3. **`self.Card { }`**: `WithChildren` in chapter 3 doesn't begin with `self`. The parser did that already.
4. **`99999999999999999999px`** is `syntax.number` in chapter 2, too. The parser did that already.
5. **Stars move with a comment** if every line after the first begins with one: they stand one column right of the `/*`. An empty line has no star, so such a comment stays.
6. **Wide letters are one column.** The guide had no sentence about the 110 columns, so chapter 2 of it has one now.

**What the check found**, all corrected; the first five have a test:

- `"\` with U+202E behind it: the certain fix wrote a second `\`, so the text became `\\u{202e}`.
- In `extend A`, `let é = a⏎.b(é)`, the second `é` can be a member from another file, and the fix was certain all the same.
- The formatter changed its own result once more for a block comment with two carriage returns in front of a line feed.
- `цена＿` had the warning about Latin letters because of the wide `_`.
- `mosaic bind` wrote characters that turn the text into strings as they are, which is an error now. It writes escapes.
- Two notes weren't true for all names, and the explanation of `syntax.character` said nothing about names.
- `spec/diagnostics.py` took names of files in the designs, such as `runtime.rs`, for codes of messages. Nine of them stood in appendix C.

**Tested**, on the shared branch of `603096592`, with the rule for names in it:

- `cargo test -p mosaic_syntax`: all 70 pass. Clippy with `-D warnings` for `mosaic_syntax` and `mosaic_bind`: clean.
- `spec/check_grammar.py` (635 of 635 files, no problems), `spec/build.py --check`, `spec/diagnostics.py --check`: clean.
- `cargo test -p mosaic_check --lib --test spec`: all pass, 91 and 1.
- `cargo test -p mosaic_tools --lib`: all 223 pass, among them those that show messages. `cargo test -p mosaic_bind --lib write`: all 4 pass.
- `CASES=names,strings,numbers,habits,views cargo test -p mosaic_check --test golden`: **four cases of `habits` fail**, `borders`, `fonts`, `percentages as text` and `tokens as texts`, word for word as on the shared branch without this branch.

Before the rule for names was in, and not again: `MUTATIONS=200000` for `--test mutations`; `FORMAT_ROUNDS=15` for `--test format disturbed`, 60,000 programs; the 5 `grammar` tests of `mosaic_fuzz`; 35,000 programs of `turned.py`, where the parser and `check_grammar.py` differ only in what C15 of `look-syntax.md` names; `composed()` against `unicodedata2` 18.0.0 with 1,811,933 texts; 180 texts read by hand, each formatted twice. All of that was right.

**Not run**: `--test certain` of `mosaic_check` and the other files of `golden`. In GitHub's run of the shared branch at `ac64bed16`, without this branch, `certain` passes and `golden` fails in ten cases: `components, arguments of the wrong type`, `effects, what a service gives from another file`, `extern, calls are checked like others`, `files, a mistake in another file is reported there, once`, `follow, Other arguments are for the type that follows`, `style, looks that are written as in CSS`, and `borders`, `fonts`, `percentages as text` and `tokens as texts` of `habits`. No case of `golden` has a message about such characters. Nobody measured `mosaic.wasm` again: it was 9.3 kB larger with brotli (1,495,143 bytes, and 1,485,888 without the composed form) before the check and `LIKE_LATIN`, and the board's limit is 10. If it is above that now, the warning for the composed form goes: `compose.rs`, `compose.bin`, and what uses them in `letters.rs`. Nobody tried the messages in an editor or on the playground's page.

**What stands nowhere else**

- `compose.bin` is made by `crates/mosaic_syntax/tools/compose.py`. `mosaic_base` has a table for taking letters apart, too, but by the rules of Apple's file systems and without the order of signs, so it can't be used here.
- `letters.rs` follows the tokens and not the tree, because the tree doesn't have every place of a name. Where it isn't sure, the fix asks.
- **If `spec/src/generated/codes.typ` conflicts** with the shared branch, take either side and run `python3 spec/diagnostics.py`, which writes it anew.
- [`look-syntax-2/`](look-syntax-2) has the programs of the check: `try.rs` with the 180 texts, `turned.py`, `names.py` (puts accents into the names of a package and takes the certain fixes) and `like_latin.py`. Each says at its top how it is used.

**Next**: the size of `mosaic.wasm` (`node playground/build.mjs`); `cargo test -p mosaic_check --test certain`; the answer to the question about stars, in `comment` of `format/print.rs`.
