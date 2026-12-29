# What the checker says to a new reader of the guide

Status: ready
Updated: 2026-12-29 04:21 UTC
Paths: crates/mosaic_check, crates/mosaic_syntax (lexer, local functions), crates/mosaic_fuzz (rules), spec chapters 2, 3 and 7, docs/design/languages.md

## Done

1. `"$price.text()"`: a warning (`syntax.interpolation`) that `.text()` is plain text there, with the likely fix `${price.text()}`. It comes only if the type has the member. After a `string`, a member without a call counts only in a text with white space, and not in front of what goes on like a file name or an address.
2. `"$who.name"`, `"$names.count"`, `"$names[0]"`: `type.not_describable` says that `$who` ends with the name, and writes `${who.name}`. That fix is certain for fields and computed values, and likely for calls and `[ ]`. If the member can be `none`, a note names `${… ?? …}` instead.
3. A `func` inside a function that changes what is around it: one `syntax.local_function` that names the variables and has no fix. It names `mutating rows: …` with `&rows` in the call, and a `mutating func`. `mosaic explain` says the same. A local function with `mutating` parameters has no certain fix any more: it dropped the `mutating`.
4. `sorted(by: …, descending: true)`, `sorted(by: (a, b) => …)` and `sorted(by: x => -x.day)` have likely fixes with `reversed()` or `sorted_with`, where the meaning is plain. `bool` or a number in `sorted_with` gets a note about `compare`.
5. `[none].concat(ids)` takes the type of its place. A `List<string>` in it still isn't a `List<string?>`, so the likely fix is `ids.map(x => x)`, now wherever a list of one type stands for a list of another that its items convert to.
6. `language.plain` and `language.pieces` come only if there is a file for a language other than the program's own. `language.number` also comes if the program's own language isn't English.
7. `\.count`: the likely fix `x => x.count`.

## How it was tested

With the command of run 52436324339 (`local/newcomer` at 652164fab), which has this branch up to c91d28c5c:

- The programs in which the faults were found, and the new cases. Each fix that the new cases without a package offer, applied by itself, removes its error and brings no new one; lines that are cut in the output were left out.
- 36 packages and 17 files of `examples`, `site`, `packages` and others: the same output as with a command from before.
- 475 other `.mos` files of the repository and the 56 of `std`, each by itself: none of the messages of 1, 2, 3 and 6. So 1 and 2 hit nothing wrongly there.
- The guide: 102 programs, 4 with problems, and the same 4 with the command from before (see below).

Run 52445323191 (`local/newcomer` at 3f9a4f95d) passed: all tests of `mosaic_solver`, `mosaic_syntax`, `mosaic_check`, `mosaic_fuzz`, `mosaic_ir`, `mosaic_text` and `mosaic_scene`, the format and clippy. It wrote the expected texts of the new cases, which were read and committed after it.

The run before it, 52440325890 (`local/newcomer` at 129109f10) failed. Most of it was a warning about a font in the library. What belonged here, or was given to this part, is repaired, and passed in 52445323191:

- `mosaic_syntax --test nesting`: the note about `\` looked through the rest of the line for each `\`, so a long line with many took time that grew with the square. It now looks only as far as the next sign.
- `parts`, `every_mistake_of_the_tables_is_found`: the translation of a piece is unused, so the mistake for `language.pieces` and the case "texts in pieces" don't have it any more. With the command, only `language.pieces` is left.
- `parts`, `a_mistake_of_a_backend_is_found_and_made_small`: not the font. While a program is made small, the types of its traits were renamed to `Ridge_v7`, and `naming.case` warns about that, so each smaller program was refused. They are `RidgeV7` now. With the command, the printed program gets two of these warnings with the old names and none with the new ones.
- `compare/corpus.rs`: a message about a file of the library is named with its path, instead of a panic.
- `tests/golden/mistakes.txt` has the two new expected texts. The second program got a `;` that was missing.

## Questions

None.

## For others

- `docs/guide/check.py` finds 08-look.md:137, 16-drawing.md:94 and 20-finished-app.md:125 not formatted, and gets no answer for 21-command-line.md:121. The commands before and after this branch agree on it.
- The note of `language.pieces` always shows `"Delete $name"` as the example, also for another text.
