# Attack 1: corrections in the syntax

Status: ready
Taken over by the Mac: 25 December, 19:22 UTC
Updated: 25 December, 20:56 UTC
Paths: crates/mosaic_syntax, the grammars in editors/, chapters 2, 3, 5, 6, 7 and 19 of spec, `one_letter_apart` in crates/mosaic_base/src/diagnostic.rs, two explanations in crates/mosaic_check/src/codes/syntax.rs

The findings in `mosaic_syntax` from [chapters 2 and 3](../findings/chapter-2-3.md), [chapters 5 and 6](../findings/chapter-5-6.md)
and [chapter 4](../findings/chapter-4.md), and those of chapters 2 and 3 in `spec`, `docs` and `editors`. "2-3.4" is finding 4 of
chapters 2 and 3. `local/attack-fix-syntax-2` is in here.

## Done

| Finding | What changed |
|---|---|
| 2-3.2, 2-3.3, 4.20 | Words of other languages are names in every file that declares or imports them. On the shared branch already, with `attack-fix-certain` |
| 2-3.4 | The fix removes `indirect` in front of `case`, and the first of two words in an enum doesn't become a case |
| 2-3.5 | What `?:` joins in Kotlin stays together beside comparisons, `&&` and `\|\|`: the fix writes parentheses and isn't certain there |
| 2-3.6 | The fix for backticks around several lines isn't certain |
| 2-3.7 | `$`, quotes and indentation of strings with a prefix stay as they were |
| 2-3.8 | No argument moves into the parentheses if something is left behind it on its line |
| 2-3.9 | A component that begins with `_` gets a warning, and no fix chooses another component |
| 2-3.10 to 2-3.14 | Accepted: tokens called `and`, `or` and like units, `let mut: int = 1`, `val in xs` at the beginning of a block, `List<int>= [1]` in a theme, `x ? .0` |
| 2-3.15 | The fix for a choice directly in `[ ]` isn't certain, and chapter 3 says when a `?` is read as a choice |
| 2-3.16 to 2-3.19 | Fixes for functions in functions, handlers from Dart, Java and Vue, `aria-label`, `return () -> 3`, `final x: int`, `for …: {`, and a group of tokens with its `{` on the next line |
| 2-3.20 to 2-3.24 | `(a: int)->a`, `("a" \| "b")` as a type, types in patterns, classes from Kotlin with a body, `case else` |
| 2-3.25 to 2-3.29 | Bodies from Python with wrong lines, parentheses in `range(n ?? 3)`, `@State private var`, `constexpr`, `concept` and `catch`, `case 1: case 2:` |
| 2-3.33 to 2-3.42, 2-3.44, 2-3.45 | A message for each form, or the form is accepted |
| 4.22, 4.23, 4.85, 4.92 | Names of parts in a pattern, `if let b := a`, `{1, 2}`, `impl A` |
| 5-6.24, 5-6.25, 5-6.51 | Types in `for`, result types of lambdas, and the eleven forms of other languages |
| 2-3.47 to 2-3.56 | Sentences and productions in the chapters and in `language.md`. The nesting depth that is promised is 250 |
| 2-3.32, 2-3.59 to 2-3.62 | The grammars for tree-sitter, TextMate, Sublime, Prism and highlight.js |

Each has a case in `tests/golden/certain.txt`, `mistakes.txt` or `tests/grammar`, or in the tests of the grammars.

## Left

- **2-3.30**, `while --i > 0` never ends and nothing says so: it needs a new error in chapter 3, and the formatter has to write `- -x` with parentheses.
- In other crates, not begun here: **2-3.1** (serious: `layout 名` at the end of a file ends `mosaic check`; still so), **2-3.31** (`case True` matches everything), **2-3.43**, **2-3.57** and **2-3.58** in `mosaic_check`, **2-3.46** in `mosaic_ir`.
- 2-3.4: a word such as `val` in front of a case only gets "expected `case`", without a fix.
- `when { a > 1 -> … }` from Kotlin, without a value, isn't read as a `match` or an `if`. 5-6.51 doesn't ask for it.

## How it was tested

On a Mac with Apple silicon, beside much other work (load 60 to 150), with the shared branch of `9cfcf4c7b` in it, which has `look-syntax-2`:

- `cargo test -p mosaic_syntax`: all pass but `repeated_pieces` in `tests/nesting.rs`, which compares times and says that rows of `<` such as `f<f<`, `List<List<` and `A<` grow too fast. By processor time they don't: 10,000, 20,000 and 40,000 times `f<f<` take 0.11, 0.21 and 0.42 seconds. That is 40% more than without this branch, only for such rows of `<`; `std`, `examples` and `site` take the same as before (0.2 seconds).
- `cargo test -p mosaic_check`: all pass but one test of `library`, which is red on the shared branch too, see *For others*.
- `cargo test -p mosaic_base -p mosaic_tools -p mosaic_lsp`: all pass.
- `cargo fmt --check`, and clippy with `-D warnings --all-targets`, for `mosaic_syntax`, `mosaic_base` and `mosaic_check`: clean.
- **No program reads differently.** `mosaic fmt --check` over `std`, `examples` and `site` (762 files) and `mosaic check` of 42 programs and packages find nothing. With the shared branch of `0b6718bac`, both said the same, byte for byte, as a command without this branch.
- 107 small programs, those of the findings and other forms of them, before and after `mosaic fix`: those in the table do what the finding asks for, but for what stands under *Left*.
- All differences of the golden files against the shared branch were read.
- `spec/check_grammar.py`: 635 of 635 files, no problems. `spec/diagnostics.py --check`: clean. The specification wasn't set, because there is no Typst here.
- `cargo test -p mosaic_fuzz --test parts`: all pass, with Apple's `clang`. `--test codes`: one of two fails, see *For others*. `mosaic-fuzz`: 30,000 texts of `grammar`, see *For others*. 3,000 of `mistakes` and 1,500 of `pure`, before the last merge: nothing found.
- Grammars: `tree-sitter test` (102 of 102), its 661 sources and 33 tests of the queries, and 1,934 tests for TextMate, Sublime, highlight.js and Prism. One expected tree changed for the better: `1 +` has an operand that is missing in place of an error. Those of VS Code for the manifest and the sources pass after `node esbuild.mjs`. Not run: Neovim, and the server test of VS Code.

## For others

- **Red on the shared branch too** (`9cfcf4c7b`), and not from here:
  - `library` of `mosaic_check`, `what_nobody_uses_may_be_impossible`: `extend.clash` in `charts.mos`, in place of nothing. Built and run without this branch, it says the same. On `local/attack-fix-2`, which changes `declarations.rs`, it passes.
  - `codes` of `mosaic_fuzz`, `codes_are_covered`: `style.none`, which is new in the chapters, has no program and no reason. This wasn't run without this branch, but nothing here touches that code.
- `mosaic_syntax`, the formatter, also without this branch: `[x /* a */ ?` with `.a: 1]` on the next line is right, and becomes `[x /* a */ ? .a: 1]`, which is `syntax.ternary`. Only with a comment in front of the `?`.
- `mosaic-fuzz run grammar --count 30000` finds five kinds of differences between the parser and the chapters, in 10 texts. Two were on the shared branch of `0b6718bac` as well (`syntax.expected` behind `async (`, `syntax.lambda` for a type with names). New are the one of the formatter above; `raw "a" = b`, which the productions allow and the parser refuses, as it does with `"a" = b`; and `s.reaches(spawn _)`, which the parser accepts and the productions, which have a pattern there now, don't. No right program is refused that was accepted before.

## For whoever merges

- `local/look-syntax-2` is on the shared branch now and is taken in. It corrected nothing twice. In `tests/grammar/right.txt` and `wrong.txt` and in `check_grammar.py` both sides stay, and the sentence in `language.md` about upper-case names says both.
- If `editors/tree-sitter-mosaic/src/parser.c` conflicts, take either side and run `tree-sitter generate`.
- The shared branch has gone on since: with `a43b25713` only `docs/design/language.md` conflicts, in the paragraph about `render`. Take the shared version, without its sentence "`with` and `at` can come in either order", which isn't true (2-3.54). Nothing was tested together with these newer commits.
