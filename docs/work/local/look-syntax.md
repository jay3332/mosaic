# A second look at the syntax

Status: ready
Updated: 2026-12-25 14:39 UTC
Paths: `crates/mosaic_syntax`, and this report

Three people read the lexer, the parser and the formatter without having written them: (A) as somebody who gives Mosaic a source to do harm with, in the playground or in a package, (B) as somebody whose code is formatted, (C) as somebody who types, makes mistakes and comes from another language. They had 47 findings. Each was seen again with a program that goes wrong, and then corrected in a commit of its own with its test. More came up on the way; they are here too.

After that a fourth person checked all of it as somebody who doesn't believe it, and found more: see *The check of these corrections*.

All commits are on `local/look-syntax`. A1, B2 and so on are the places in the three lists. The syntax of the language wasn't changed, and there are no new codes for messages.

## Done

### A source could stop the program, or need all memory or time

- **593 bytes used up all memory** (A1, `7d04c9f0`). `x ??= 1`, which Mosaic doesn't have, was read as `x = x ?? 1`, with the target twice in the tree. In a lambda in the target it doubled with each level: 20 levels, 403 bytes, needed 1.8 GB. The target is there once now. `||=`, `&&=`, `|=`, `&=`, `^=` and `<<=` were the same.
- **Three sources made the parser panic** (three more came up in the check below) (A2, A14, `67736f47`; `52e3090e`; `30d7e8a5`). `Text(café` without its `)` and with `{ size: 1 }` in the next line cut a letter in half. A closure that isn't closed gave an edit that ends before it starts, and `mosaic fix` applied it. The third wasn't in the lists: a tag such as `<a>` in parameters took messages away that weren't its own. With ASCII letters only, the certain fix wrote into the middle of the name. And as long as the `(` isn't closed, a `{` isn't moved up behind it without asking.
- **`provide a = 1, b = 2, …`** made a tree with one level for each comma, past the limit of 256 (A3, `675be7a0`): 3,000 names, 32 kB, ended the module of the playground. Each counts as a level now, so there is the message about nesting.
- **Fixes and messages could be hundreds of times larger than the source** (A4, `82796ccc`; A6, A7, `0365c676`): a tag on a line with much white space gave a fix of 256 MB for 64 kB. 4 MB of `,` gave 4,000,000 messages and needed 1.2 GB. A file has 10,000 messages at most now, and the last says that there are more; fixes together write no more than four times the text of the file, and after that messages have none.
- **At least fifteen forms, and three more in the check below, took time that grew with the square of the length** (A5, `d39bdf51`): `#[] ` many times on one line took 40 s for 512 kB, and for 8 MB it would have been hours. Each place looks only a little ahead now, or remembers what it found. About 100 forms take twice the time for twice the length, up to 8 MB. `long_lines_and_lists` in `tests/nesting.rs` has the forms that were slow.

### A program could look like another one

All in `6584bf9f`, with `src/lexer/hidden.rs`. These are warnings with the code `syntax.character`, because the specification allows the characters there. Whether they should be errors is question 1.

- **Characters that turn the direction of text** in comments and strings (A8, "Trojan Source"): the usual example said nothing. Each of these characters gives a warning, also if the text is turned back before the comment or string ends, and also in a character literal. The characters that only join or separate letters give none in Arabic and Hebrew text. In an ordinary string the fix writes the character as an escape; in a raw string, where that would be text, it takes the character away and asks.
- **A carriage return alone, U+2028 or U+0085 in a `//` comment** (A9): some editors show a new line there, but for Mosaic it is still the comment. A file with only carriage returns was one comment: "no problems", and nothing in it was read.
- **Names with parts that nobody sees** (A10): `a` and `a` with U+200D were two names. The joiners that Persian and the languages of India need are allowed.
- Messages name such a character by its number (`U+2066`), and don't hold it themselves (A11).

### The formatter

- **It panicked** for `import ui.{ // Text }`, an import whose names are all commented out (B2, `f63fb839`), and got lost in `if var x = a`, which the shared branch had corrected already (C5).
- **It changed what a program means**, or made one that can't be read:
  - `100 .0`, the first part of a number, became `100.0` (A13, `ae443365`).
  - `item.parent?` with `.id ?? 0: …` in the next line was joined, and then read as `a ? b : c` (B5, the same commit). `? .` is read as the formatter writes it now.
  - A carriage return at the end of a piece of a `"""` string was lost (B11, `6f31a9f8`).
  - `/// …` that belonged to nothing became the documentation of the next declaration (B7, `6369c0bb`).
- **Formatting a selection** moved a broken import and left the rest of its line, and glued the next item to it or into a comment (A12, B9, `a60c4b84`).
- **Comments went to something else**: one before a `,` or `;` to the next parameter (B4, `ae443365`), the license below the imports (B6, `6369c0bb`), one at the end of the braces of an import between the names (B8, `f63fb839`), one before `else` too far right, and `=>` was lost before a comment (B12, `f85c9745`).
- **A second run changed more**, and moved the text of `"""` strings far to the right, when a value in it has a line break (B10, `6f31a9f8`).

### `mosaic fix` made programs worse

A fix that is certain is made without asking. These were certain and wrong:

- `(() -> void) | null` lost its `)` (C1, `676b3dbf`).
- `g(b as int, a)` became `g(b, as, int, a)` (C2, C11, `8810b235`). A comma is certain only if the next word can't be anything but another element. `as`, `instanceof`, `typeof`, `inout`, `some`, `List[int]` and `8 px` have messages of their own.
- **One missing `}` made all functions after it local values** (C3, `541bb320`). The function ends now where the indentation says so, and a fix between a bracket that isn't closed and the place where that was noticed asks first.
- `when :hover { … }` became `set when = hover(…)`, which the checker accepts (C4, `2e778280`). It becomes `when hovered { … }`.
- `a &&= b || c` became `a = a && b || c`, and `a |= b == c` became `a = a | b == c` (new, `fbe130f6`). There are parentheses now.
- `E::a` in a pattern (C12, `58e09adc`), `f"{x:.2f}"` (`b9354640`), `if (a := b())` (`a9f02f8d`) and `int f(int a) { … }` (`3a180c32`), all C13.
- `1e308em` became `infpx`, and `"\uD83D\uDE00"`, as JSON writes 😀, became two halves (A15, `362505f3`). It is `\u{1F600}` now, and a number that isn't a character has a message that says why.
- **`let a = 1,` with `b = 2` in the next line**, as JavaScript writes it, became `let a = 1; let` and a line break, which can't be read (new, `a32f9bad`). It becomes two declarations if the next line is indented further, or loses its comma. One `)` too many made `let end: h(2)` of the arguments below; now it asks.
- `try return 1` became `?return 1` (new, `e2952956`). `try` is only taken away there, and that asks.
- `xs.map { it * 2 }` became `xs.Map { … }` (C10, `3a55df67`). It becomes `xs.map(it => it * 2)`. Without `it` the fix asks.

### While somebody types

- `a =` at the end of a line took the declaration below as its value (C9, `2e778280`).
- A name alone in a struct took the field after it (C7, `c67202e5`), and `a: (` all that followed (C8, `3f2d8ef1`). `event choose(` ends before the next member (C18, `62f4daf5`).
- **One missing bracket gives few messages** (C14, `2a776b70`, `4a188f56`). If only the `{` is missing, what follows is read by its indentation, or up to the `}` in the same line, and the fix is `{`. A method that isn't closed ends before the next one. In a list without its `[`, one comma speaks for all. The mean number of errors when one sign is taken out of a file of `examples/` or `std/`, for 118 to 150 such files each:

  | Sign | before | now |
  |---|---|---|
  | `(` | 1.9 | 1.9 |
  | `[` | 2.2 | 1.4 |
  | `{` | 3.7 | 1.4 |
  | `)` | 1.2 | 1.2 |
  | `]` | 2.0 | 1.4 |
  | `}` | 2.5 | 1.6 |
  | `"` | 4.6 | 4.4 |

  Five errors or more came in 33 of 150 programs without a `{` before, and in 4 now. `one_sign_less` in `tests/mutations.rs` keeps it so.
- If the first line of a declaration is broken, one message speaks for all members below it (C18, `62f4daf5`). They are still missing from the tree.

### What the grammar says, and the parser didn't

- `kernel k -> int`, and `async`, `static` or `use` in a group of a theme, were accepted, and the formatter got lost there (C6, `1d93b8e5`).
- `needs` before the result or twice (`8e5b190d`), and `at (1px)`, were accepted (C15, `c50ca451`). In the merge of the shared branch, two `with` and two `at` are refused as well.
- `for x in exists key x.id` was refused (C16, `3ea05dfc`).

### Habits from other languages (C17)

`a ?: b` and `a if c else b` (`7579e8a6`); `where T: Show` and `async` after the parameters (`8e5b190d`); `when (a) { 1 -> … }`, `case 1, 2`, `do { } while c` (`705ae0ee`); `a >>= 1` (`fbe130f6`). `case 1, 2` wasn't in the lists; it became `case 1 case 2`.

### The check of these corrections

Somebody who had written none of this tried each correction again, read the parser and the lexer, and went where the tests don't. The reasons were corrected, with these exceptions, all of which are corrected now, with tests:

**The program could still be stopped:**

- **13 kB of ordinary operators needed more than 2 MB of stack** (`24319173`): `f(a ?? b || c && d == e .. f | g ^ h & i << j + k * f(…`, 255 times. The right side of an operator counted as a level only on the way back, when the stack was used already. It ended every thread with the usual 2 MB, and with `if c {` in place of `f(` also `check` in the module of the playground. It is counted before it is read now, and 512 kB are enough for that program. In 108 ways to nest, the deepest program that is accepted is the same as before.
- **Three panics**: messages that were dropped because of a tag moved the places of others that the parser remembered (`61c9865a`); a bound without a type at a letter of several bytes, and an argument in the value of another between braces (`a4c266bd`, `8d6bcfa1`).
- **Three forms took time that grew with the square of the length**: keywords as names, f-strings, and raw strings that aren't closed (`61c9865a`).

**Certain fixes that were wrong.** They were found by putting two or three known mistakes into one program (`mistakes_together` in `tests/mutations.rs`), by comments at every place of every known mistake (`comments_stay`), by taking the spaces out of all of them, and with about 240 lines from other languages:

- A fix could **take a comment away**, in 85 kinds of mistakes. Those ask now (`acc9646d`).
- **Two words became one** if only a sign and no space stood between them, in 13 kinds of mistakes: `return!a?b:c` became `returnif …`, `let a=1,b=2` became `letb=2`, `when:hover` became `whenhovered`. All fixes go through one place now, which puts a space there (`5fb2efac`).
- `|x: &int| x` became `(x, int) => x`, and `|a: int, b: int| g(a, b)` became `(a: int, b: int) => (a, b)`, or stopped a debug build (`e51e5af8`, `8d6bcfa1`). `Some(a, b)` lost its brackets (`a4c266bd`). `try e().f` became `e().f?`, and `try if a { … } else { … }` got a `?` behind all of it (`24d1928d`).
- `a + 1 if c else d` became `a + if c { 1 } else { d }` (`5fb2efac`), `if a: b else: c` became `if a { b else }: c`, `switch f(x) { … }` became a function with the result `switch` (`786a2711`), `'''a'''` became `""'a'""`, and `++x` became `+x` (`4a41a835`).
- `class Box(val width: int) { … }` got braces of its own for the fields in front of those of the body (`518afcfe`).
- `needs` before the result was looked for in the whole text, and the edits of a fix could overlap (`a4c266bd`).

**What held.** Each of the 33 new or changed cases in `tests/golden/` (not the last one, about `class Box`, whose wrong result was seen before) was run by itself with the sources of the shared branch, where it fails, and with these, where it passes. The same goes for `turned_text`, `long_lines_and_lists`, `mistakes_together` and two of the three new pieces in `tests/nesting.rs`. `comments_stay` was seen to fail before its correction. The commit numbers in this report exist, and are what it says they are. The last correction of the stack is in a commit called "Save unfinished work", because the script that saves the work of all was faster.

### What it costs

In millions of instructions, counted by `valgrind --tool=callgrind` for all files of `std/` and `examples/` (399 files, 3.07 MB) in a release build, without reading them. *Before* is `5c9b7e56`, the commit before the first correction:

| | Before | With the corrections, `54b75e2d` | | With the new syntax of other branches, `30d7e8a5` |
|---|---|---|---|---|
| Lexer | 77.1 | 81.4 | +5.7 % | 82.3 |
| Lexer and parser | 357.3 | 365.8 | +2.4 % | 372.0 |
| Lexer, parser and formatter | 610.8 | 616.7 | +1.0 % | 625.4 |

About half of what the lexer needs more is the look for characters that nobody sees, which has to go over the whole text. `cargo run --release -p mosaic_syntax --example bench -- 20000`, which measures all steps together over the same copy of `std/`: 6,138 million before, 6,387 million at `30d7e8a5` (+4.1 %). Times say nothing here, because the machine did much else (load 18 to 24 on 4 cores).

After the check, `bench` with 20,000 lines of the library of today: 4,001 million with the sources of the shared branch, and 3,993 million with these, so nothing that counts.

## Not corrected, and why

- **The formatter changes its own result once more**, in one program of about 190,000 (`FORMAT_ROUNDS=60`, seed 4295157521, a program with comments of two lines in odd places). The meaning and the comments stay, and a third run changes nothing. It was so before the look. Why isn't known.
- **`mosaic fix` needs as many rounds as such mistakes are nested**: 120 loops from C inside each other, 5 kB, took 2.5 s in the module of the playground with a load of 25 on 4 cores. The parser takes 0.6 ms for such a text as a native program, so nearly all of it is the repetition in `mosaic_tools` and the checks.
- **A certain fix can make other messages appear** in a program with several mistakes, for example when a tag that isn't closed stands next to it. In the cases that were found, the text was as wrong before.
- **C14, a missing quote.** Without one quote of a `"""` string, its text is read as code: 215 messages for the longest text of `examples/ports/conduit`. Proposal: if the file has an odd number of `"""`, `""` at the end of a line is taken for one.
- **C15, what is accepted though the grammar refuses it:** `import a.b.{}`; a line break after a modifier, and after `provide`; `test "a" with { x: a⏎ - b }`; a block comment with a line break within `${…}` of a string on one line; a lone carriage return in `"""`, which becomes a line break. None of them does harm, and the formatter writes them right. Proposal: allow them in chapter 3 rather than refuse them. `out` outside of `extern` and `bind a + b` are read on purpose: the checker says what is wrong (`no_out` in `mosaic_check/src/functions.rs`).
- **C16, what is refused though the grammar accepts it:** `self.Card { }`, a `<` at the start of a line that looks like a tag, and `99999999999999999999px`, which the text of chapter 2 allows and `spec/check_grammar.py` doesn't. These are questions 3 and 4.
- **C17, the rest:** `{name}` as a child, `a, b = b, a`, `xs[1:3]`, `assert a == b`, `print "a"`, `println!(…)`, `#comment`, `font-size: 16px`, lifetimes, `#if DEBUG`. Each gets a message that is right but general, and no fix that is made without asking (for two lifetimes, `<'a, T>(x: &'a T)`, that is so only since `786a2711`: they were taken for a string).
- **C18:** the members below a broken first line are missing from the outline of an editor. They could be put into a declaration without a name, but then everything that uses the tree would have to know that one.
- **B13:** the later lines of a block comment stay where they were when the code moves. The golden test says so on purpose. Proposal: if each of them begins with `*`, put it one place right of the `/*`. This is question 5.
- **B14:** a wide letter counts as one column, so a line with Japanese text gets up to 200 columns wide. Proposal: count two for wide letters and none for joiners in `columns` of `format/doc.rs`. This needs a table of widths, about 1 kB. This is question 6.
- **When the formatter gets lost** in a tree that it doesn't expect, a release build gives back the text as it was, and nobody hears of it (C5). No program is known that does this now. Proposal: `format_parsed` returns an error, and `mosaic fmt` names the file.

## How it was tested

`cargo fmt -p mosaic_syntax --check`, `cargo clippy -p mosaic_syntax --all-targets --no-deps -- -D warnings` and `cargo test -p mosaic_syntax` pass, on the state with the shared branch of `8d041192` in it.

Nearly every source of the three lists was tried once more at the end, on the state with the shared branch in it: the large ones for time and memory, the others for what the parser, the certain fixes and the formatter make of them. About 100 forms at 2 and 8 MB: none takes more than six times the time for four times the length. That found the last part of A2.

The random tests of the crate ran for longer than usual: `MUTATIONS=1000000 cargo test -p mosaic_syntax --test mutations` (a million damaged programs and a million texts made of mistakes, each parsed, corrected and parsed again) and `FORMAT_ROUNDS=15 cargo test -p mosaic_syntax --test format`. The first found `try` without a value and the comma after a `let`, which are corrected, and then passed.

**The crates that use the syntax**, on this branch and on the shared branch alone (`abdc710d`), one after the other on the same machine:

| `cargo test -p` | This branch | The shared branch alone |
|---|---|---|
| `mosaic_syntax` | 61 pass | 59 pass, 1 fails |
| `mosaic_check` | 133 pass, 6 fail | 133 pass, the same 6 fail |
| `mosaic_tools` | 145 pass, 3 fail | 145 pass, the same 3 fail |
| `mosaic_lsp` | 96 pass, 2 fail | 96 pass, the same 2 fail |
| `mosaic_fuzz` | 38 pass, 6 fail | 38 pass, the same 6 fail |

What fails in `mosaic_check` was compared word for word: it is the same, except that one case more fails without our branch (`tests, missing and wrong arguments`, corrected in `07de7a35`). None of it is about syntax.

**After the last merge**, with `8d041192`: `mosaic_syntax` passes. In `mosaic_check` 49 tests fail and in `mosaic_tools` 5, because the library has a warning there, `pad_top: 100px` in `std/ui/overlays.mos`. That comes from the shared branch, and other branches have corrected it (`ff336b14`), so it wasn't done here again. In two copies with that line corrected, one of this branch and one of the shared branch, the same tests fail: 4 in `mosaic_check`, word for word the same, and 3 in `mosaic_tools`. In `mosaic_lsp` the same one fails on both (`lines_go_on_with_the_right_word`). `mosaic_fuzz` passes in both copies (46 tests); on this branch itself 4 fail because of that warning.

**The check at the end**, on the state with the shared branch of `6fc7bc77`, while other work ran on the machine (load 20 to 45 on 4 cores). Then `de9f80a0` and `ab4539ea` were taken in, and the three commands pass on that state too; the module of the playground wasn't built again. `de9f80a0` had another correction of the slow raw strings (`dcc33680`, `873cbc12`): the one of this branch stayed, as it knows the ends for each number of `#`, and passes both new forms of the other's test:

- The three commands pass.
- **What wasn't read:** of the formatter, `component`, `expr`, `imports`, `items`, `stmt`, `strings` and `types` and parts of `walk` and `doc`; `ast.rs`, `codes.rs`, `tree.rs`; the tests of the formatter and of the grammar; the chapters of the specification except the places that were looked for. The formatter was checked by what it does: with the random tests, `FORMAT_ROUNDS=60`, 120,000 programs that were made pass, and of about 190,000 disturbed ones one didn't, see *Not corrected*.
- `MUTATIONS=600000` for all tests of `tests/mutations.rs` passes with the last sources, and `MUTATIONS=1500000` for `mistakes_together` before the last correction. A run of 12 million before the last three was ended after 50 minutes, without a failure until then.
- All 1,018 `.mos` files of the repository, formatted with the sources of the shared branch and with these: the same text and the same messages. Compared with `5c9b7e56`, 20 differ: lists of short strings that share lines now, and syntax that is newer.
- **The playground**: the module, built from this branch, passes `module.test.mjs`, `compiler.test.mjs`, `fixes.test.mjs` and `text.test.mjs` in Node (29 tests), among them the deepest programs on half of the usual stack. Then each line of the golden programs up to a bracket, 1,343 of them, was nested 120 and 255 times, closed and not, alone and in a function, and given to `check` and `format` on the same half: 21,000 calls. One way stops there: `Button(on click => {` 255 times, in `format`. It needs 520 kB, and there are 984; it was the same before this check. `check` for forms with `Button` is left out of that, because of the mistake in `mosaic_check` under *For others*.
- **The dependents**, `cargo test --no-fail-fast -p mosaic_check -p mosaic_tools -p mosaic_lsp -p mosaic_fuzz -p mosaic_play` with the shared branch of `6fc7bc77` in it: all of `mosaic_lsp` and `mosaic_play` passes, and four tests of the others fail: `golden` of `mosaic_check`, `old_mistakes_stay_away` and `every_mistake_of_the_tables_is_found` of `mosaic_fuzz`, and `an_example_is_of_the_thing_itself` of `mosaic_tools`. The same four fail on the shared branch alone, the first three with the same words. With `de9f80a0` in it, `golden`, `an_example_is_of_the_thing_itself`, `programs_do_what_is_known_about_them` (`null` in JSON) and `what_is_offered_is_proved` fail. The same four fail in GitHub's run `Whole` of the shared branch at `de9f80a0` (51792355986). Besides, every program and every piece of text in the tests, documents and examples of the repository, 14,767, was parsed with the sources of the shared branch and with these: 29 have another tree, message or fix, all of them CSS, SVG, scripts and other languages, or examples of mistakes in `docs/work/findings/`, and none is in the tests of `mosaic_check`, `mosaic_fuzz` or `mosaic_lsp`. Outside of `crates/mosaic_syntax` the two branches are the same.
- **`mosaic_c`**, on the state with the shared branch of the morning: `golden` (`bool ligatures` in `views.c`), `blocks_of_the_library` (reads a broken picture) and `apps` (`chat`, `sheet`) fail. None of them says anything about syntax, but they weren't compared with the shared branch alone, and the run was ended in its last test, `std`.
- The grammars for editors weren't run: this branch changes none of their files, and no program without mistakes is read in another way.

**What was tried and held** by the three readers, before the corrections:

- Nesting: 90 ways, 672 mixes and 800,000 random forms. The parser needed at most 1.17 MB of stack, a copy of the tree 1.28 MB. **This wasn't the worst**: nobody had tried several operators for each level, which needed more than 2 MB. See the check below.
- 1.8 million random texts with odd Unicode, 370,000 broken programs and 300,000 random byte sequences through lexer, parser, formatter and fixes: only the panics above.
- Pasted Python, Rust, C, Go, Swift, TypeScript, SQL, CSS, Markdown and diffs of 512 kB: under 0.2 s. 4 MB of ordinary code: 0.38 s and 282 MB at the peak.
- The parser against `spec/check_grammar.py` with about 350,000 programs: only what is in C15 and C16. The indentation of `"""` with 20,000 texts against another implementation.
- The formatter with 280,000 random programs: the same tree, and all comments there. Lines of 110 columns stay, and those of 111 break. `format_range` on 20,000 programs. Windows line breaks, a mark at the start of the file, tabs and emoji.
- 327 mistakes from other languages: most have one true message with a fix that means the same. Making the certain fixes again and again always ends.

**What nobody tried:**

- The module of the playground in a browser after the corrections. In Node it was tried, see the check below.
- Files just below 4 GB. Collisions of names in the hash tables of the module in WebAssembly, where the keys are fixed.
- `mosaic_lsp` in a real editor, and with these sources; the checker with the deepest trees; the playground in a real browser.
- `mosaic fix` and `mosaic fmt` as programs for all of this: the functions behind them were used.
- How editors and web pages for reviews show the characters that turn text.
- What `1e308min` gives when a program runs.

## Questions

1. **Should characters that turn text or that nobody sees be errors?** rustc refuses the first in comments and strings, and warns about names. They are warnings here, because an error would change what chapter 2 allows. Proposal: an error for text that isn't turned back and for a lone carriage return in a comment, a warning for names. The sentence for chapter 2: "Text in a comment or string that turns the direction of what is shown must turn it back before it ends." Meanwhile they are warnings.
2. **Should names be compared after normalizing (NFC)?** `é` and `e` with an accent are two names now, and look the same. rustc and Python compare them as one, and gcc warns (all three tried). The same goes for Cyrillic `а`, which rustc warns about. Meanwhile nothing is said.
3. **May `self.Card { }` take children?** The grammar says yes, the parser no. Proposal: the grammar says no, as a component is named by its path.
4. **Is `99999999999999999999px` a number?** Proposal: no, as with whole numbers without a unit, and chapter 2 says so.
5. **Should the stars of a block comment move with it?** See B13. Meanwhile they stay.
6. **Should wide letters count as two columns?** See B14. Meanwhile they count as one.

## For others

**`mosaic_lsp`:**

- `src/formatting.rs:55`, `on_type`: **typing `}` can delete or repeat code** (B1). Of the changes for the whole item only those between the opening line and this one are sent, but a change can only be right together with the others. To see: `func total(⏎  items: List<Item>) -> float {⏎  items.map(item => item.price * item.count).sum() * tax_of(country) }` with `}` typed last: the parameter, the result and the `{` are gone. What should happen: apply the changes that are kept to the old text, and send them only if its tokens and comments are the same as before, otherwise nothing. A test with random programs finds it at once.
- `src/formatting.rs:17`, `whole`, `range` and `on_type`: **files with Windows line breaks get `\n`** (B3): a tidy file gets an edit for each line, and a selection leaves both kinds in one file. `with_breaks(new, line_break(old))` of `mosaic_tools/src/files.rs` in `edits` does it.

**`mosaic_check`: 350 bytes let the checker run for a quarter of an hour**, seen in the module of the playground and in `examples/check.rs`; ten more levels, and it is days. Each `Button` in another one in a function doubles the time: 20 take 1 second, 22 take 3.7, and 120 don't end. To see: `func f() {`, a line break, `Button { ` 30 times, `1`, ` }` 30 times, a line break, `}`. The place is `Name::add` in `src/comps/rules/labels.rs`: `Button` shows its children in two places, so the property is in `props` twice, and `given` follows both on each level. What should happen: each property is there once, so `add` takes only those that `self.props` doesn't have (`contains`). In a copy with that, 100 levels take 0.2 seconds, for `Button { … }` and for `Button(…)`. The tests of `mosaic_check` weren't run with it. A list of the forms in `tests/nesting.rs` of `mosaic_syntax` for the checker would find such things.

**`mosaic_check`:** `set when = hover(…)` in a template has no problems (C4). No property is called `when`, so there should be one.

**`playground`:** the ways in `test/deep.mjs` have one operator for each level at most. This one was too much for the module before `24319173`, and would have shown it: `n => `func f(a: bool) -> bool = ${'(a || a && 1 == 2 + 3 * '.repeat(n)}4${')'.repeat(n)}\n``.

**`mosaic_base`:** `src/render.rs:75` writes the line of a source to the terminal as it is. With a character that turns text, the message that warns about it is shown wrong as well. It should write such characters as `<U+202E>`.

**`mosaic_play`:** `units()` in `src/places.rs` counts from the start of the text for both ends of each change, which could be slow for a large file with many changes. This was only read, not measured.

**Whoever merges:** `examples/` and `std/` had files that the formatter changes, so `standard_library` in `tests/format/corpus.rs` failed on the shared branch. They were formatted in `627fd3a9` and `f94dfb09`, without another change.

## To go on

- **Finished**: everything under *Done*, each with a test, and the check of it. Nothing is half done.
- **Next**: when an integration branch takes this in, `standard_library` in `tests/format/corpus.rs` says which programs are to be formatted again. What is for `mosaic_lsp`, `mosaic_check` and `mosaic_base` under *For others* comes from us on `local/look-syntax-2`, B1 first, because it loses code.
- **Waits for an answer**: the questions above. What is built does what stands behind "Meanwhile" or "Proposal".
