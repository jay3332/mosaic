# Operators for types of one's own

Status: ready
Updated: 2026-12-28 10:40 UTC
Paths: crates/mosaic_syntax/src/parser/sign.rs, crates/mosaic_check/src/signs.rs, crates/mosaic_check/src/body/{signs,ops,operands}.rs, crates/mosaic_check/src/declarations.rs, editors, spec chapters 3 to 5 and 7

Steps 3 and 4 of [operators.md 11](../../design/operators.md#11-order-of-building), on top of `local/bits`.

## Done

- `func +(other: Money) -> Money` in the parser, the formatter, the grammars of the editors and chapter 3. The forms of Python (`__add__`), Kotlin (`operator fun plus`) and Swift (`static func +(a, b)`) get a certain fix.
- The rules for such a function: `operator.shape`, `operator.sign`, `operator.twice` and `operator.foreign`, each with a text for `mosaic explain` and a rule in chapter 7.
- `a + b` looks at what the language has first, then at the functions of the left type, and for `n * v` and `n + v` at those of the right one. It becomes an ordinary call in the intermediate representation, or a call through a trait, so the interpreter and the backends didn't change.
- Literals and `.append` take the type that the other side asks for. `a += b` finds the place once.
- A trait can ask for a sign. An `extend` leaves out one that the type has, also `*` of `float` and `px`: the checker makes a function that applies it.
- `type.operator` says which signs a type has, writes `-z + 1` for `1 - z`, names `Set` for `|` on an enum, and offers the bound for a type parameter.
- `Add`, `Mul`, `AdditiveArithmetic` and the like are unknown names, whose note says how an operator is written.

## How it was tested

On GitHub, with Linux:

- `Try` 52273450132 on `99dc4d399`: `mosaic_syntax`, `mosaic_check`, `mosaic_ir` and `mosaic_interp`, with no test left out, `cargo fmt --check` and clippy. **Passes.** What came after it changes only `mosaic_fuzz` and this report.
- `Grammar` 52263622799 on `402f15e39`: tree-sitter, TextMate, Prism and highlight.js. **Passes.** Neither the grammars nor chapter 3 have changed since.
- `Try` 52267478488 on `26d84c371`: `mosaic_js`, `mosaic_c` and `mosaic_fuzz`. **Fails**, but `signs` passes in both backends. What is red is below.
- `Try` 52276840360: on `951a4d8bf`: `mosaic_fuzz` with the corrected tables. **Fails** in two tests about `@allow`, see below. The programs with signs pass, and so do clippy and `cargo fmt --check`.

- `operators.txt` has the cases of the checker, right ones and wrong ones. The parser's are in `mistakes.txt`, `certain.txt`, `format.txt`, `trees.txt` and `unfinished.txt`, and seven programs in `rules_types.txt` are for the search for mistakes.
- `signs.mos` runs `Money`, `Open` (flags), `Complex`, lengths with bounds, and a generic function that asks for `+`. The same file is compared in the interpreter, in JavaScript and in C.

## Questions

The smallest sensible reading was taken for each of these:

1. `private`, `const`, `async` and `static` in front of a sign are refused, all with `operator.shape`. The design names only `mutating` and `static`.
2. A refinement type (`type Count = int where …`) can't get signs, also `operator.shape`. Its values are numbers and have those of numbers.
3. `average` in section 8 asks for `Summable`. That gets its `+` in step 5, so the test has a trait of its own, `Sum`. Its `zero` is called `nothing`, because `static func zero` on `float` clashes with the one of the library.
4. `string` fulfils a trait that asks for `+`, because the language has `+` for it.
5. If an `extend` with a trait has a sign of its own with another operand than the trait asks for, the message is about the operand. The code that a trait has for a sign doesn't count when another trait asks for it.

## For others

- `lines.c`, `lines.develop.c` and `tasks.c` in the golden tests of `mosaic_c` differed in 52267478488. The first two have come corrected with `local/bits` since. `tasks.c:157` has `MOS_AT(3, 124)` instead of `MOS_AT(2, 124)`, and nobody has looked why.
- `presses.mos` fails on pages, in `test_blocks` and `test_blocks_in_node` of `mosaic_js`: "each press begins with down, also if the one before has disabled its view" and "a drag that disables its view is cancelled".
- `some_texts_are_no_programs` in `crates/mosaic_fuzz/src/grammar/tests.rs` expects `syntax.character` for `const a = @`. Since `@allow`, `@` is a sign, and it is `syntax`.
- `the_parser_agrees_with_the_grammar`: the formatter changes the tree of `@allow( watch. self. /* a */ A, )`. The spaces in the code of an annotation are in its tree.
- Corrected here, from step 1: `try a.g() + 1` became `a.g() + 1?`, because the level of `*` was written as a number. `|=`, `&=`, `^=` and `<<=` were missing in the grammar's reader of `mosaic_fuzz`. One line of `std/core/bits.mos` was too long.
- Corrected here, older: the fix for `onClick="` without an end had two edits that overlap.
- `random::nothing_makes_it_fail` failed once before this work began (constants made from themselves, 52251830170) and never since. Nobody has corrected it here.
