# Operators for types of one's own

Status: working
Updated: 2026-12-28 08:30 UTC
Paths: crates/mosaic_syntax/src/parser/sign.rs, crates/mosaic_check/src/signs.rs, crates/mosaic_check/src/body/{signs,ops,operands}.rs, crates/mosaic_check/src/declarations.rs, editors, spec chapters 3 to 5 and 7

Steps 3 and 4 of [operators.md 11](../../design/operators.md#11-order-of-building), on top of `local/bits`.

## Done

- `func +(other: Money) -> Money` in the parser, the formatter, the grammars of the editors and chapter 3. The forms of Python (`__add__`), Kotlin (`operator fun plus`) and Swift (`static func +(a, b)`) get a certain fix.
- The rules for such a function: `operator.shape`, `operator.sign`, `operator.twice` and `operator.foreign`, each with a text for `mosaic explain` and a rule in chapter 7.
- `a + b` looks at what the language has first, then at the functions of the left type, and for `n * v` and `n + v` at those of the right one. It becomes an ordinary call in the intermediate representation, or a call through a trait, so the interpreter and the backends didn't change.
- Literals and `.append` take the type that the other side asks for. `a += b` finds the place once.
- A trait can ask for a sign. An `extend` leaves out one that the type has, also `*` of `float` and `px`: the checker makes a function that applies it.
- `type.operator` says which signs a type has, writes `-z + 1` for `1 - z`, names `Set` for `|` on an enum, and offers the bound for a type parameter.

