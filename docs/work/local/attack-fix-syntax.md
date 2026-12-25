# Attack 1: corrections in the syntax

Status: working
Taken over by the Mac: 25 December, 19:22 UTC
Updated: 25 December, 20:05 UTC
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

In progress.

## For others

- **Red on the shared branch too** (`0b6718bac`), and not from here: `golden` of `mosaic_check`, `habits, percentages as text` (the last fix is certain now, the case expects likely); and `library`, `what_nobody_uses_may_be_impossible`, whose exported component has a property of the type `Stars` that isn't exported, so there is `export.private_type`. Commands built from the shared code without this branch say the same about both programs.
- `mosaic_syntax`, the formatter, also without this branch: `[x /* a */ ?` with `.a: 1]` on the next line is right, and becomes `[x /* a */ ? .a: 1]`, which is `syntax.ternary`. Only with a comment in front of the `?`.
- `mosaic-fuzz run grammar --count 30000` finds five kinds of differences between the parser and the chapters, in 9 texts. Two are on the shared branch as well (`syntax.expected` behind `async (`, `syntax.lambda` for a type with names). New are the one of the formatter above; `raw "a" = b`, which the productions allow and the parser refuses, as it does with `"a" = b`; and `s.reaches(spawn _)`, which the parser accepts and the productions, which have a pattern there now, don't. No right program is refused that was accepted before.

## For whoever merges

- `local/look-syntax-2` corrects nothing twice: it is about characters that turn text, names, and comments. `git merge-tree` shows conflicts in `tests/grammar/right.txt` and `wrong.txt` and in `check_grammar.py`, where both sides stay; in `spec/src/generated/codes.typ`, which `python3 spec/diagnostics.py` writes anew; and in one sentence of `language.md`: "two places: a name starting with an upper-case letter may be followed by a children block, except behind `self.`, because `self.Card` is a view that somebody gave and not a component, and may begin a second statement on a line."
- If `editors/tree-sitter-mosaic/src/parser.c` conflicts, take either side and run `tree-sitter generate`.
