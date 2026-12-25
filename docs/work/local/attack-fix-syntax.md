# Attack 1: corrections in the syntax

Status: working
Taken over by the Mac: 25 December, 19:22 UTC
Updated: 25 December, 19:22 UTC
Paths: crates/mosaic_syntax

The findings in `mosaic_syntax` from [chapters 2 and 3](../findings/chapter-2-3.md), [chapters 5 and 6](../findings/chapter-5-6.md)
and [chapter 4](../findings/chapter-4.md), the serious ones first. "2-3.4" is finding 4 of chapters 2 and 3.

## Done

| Finding | What changed |
|---|---|
| 2-3.2 | A call of something named `fn`, `fun`, `function`, `def` or `lambda` is a call in heads and guards |
| 4.20, 2-3.3 | A word of another language, `raise` or `range` for instance, is a name in every file that declares or imports it (`parser/foreign/own.rs`) |
| 2-3.4 | The fix removes `indirect` in front of `case`, and the first of two words in an enum doesn't become a case |
| 2-3.5 | What `?:` joins in Kotlin stays together beside comparisons, `&&` and `\|\|`: the fix writes parentheses and isn't certain there |
| 2-3.6 | The fix for backticks around several lines isn't certain |
| 2-3.7 | `$`, quotes and indentation of strings with a prefix stay as they were |
| 2-3.8 | No argument moves into the parentheses if something is left behind it on its line |
| 2-3.9 | A component that begins with `_` gets `naming.case`, and no fix chooses another component |
| 2-3.10 | `and`, `or` and units are names of tokens if `=` or `:` follows them |
| 2-3.11 | `let mut: int = 1` declares `mut` |
| 2-3.12 | `val`, `mut`, `auto` and `private` in front of `in` and `is` are variables |
| 2-3.13 | `line: List<int>= [1]` in a theme |
| 2-3.14 | `x ? .0` |
| 2-3.15 | The fix for a choice directly in `[ ]` isn't certain, because it can be an entry of a map |

## How it was tested

Not yet: the code above was formatted, but nothing has compiled it so far. A run of `Try` on GitHub comes next.

## Next

The other findings in `mosaic_syntax`: 2-3 nos. 16 to 45, 5-6 nos. 24, 25 and 51, chapter 4 nos. 22, 23, 85 and 92. Then the sentences
of the specification.
