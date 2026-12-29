# Corrections after reading the lent places

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_syntax/src/parser, crates/mosaic_check/src (binary, finite, types, case_numbers, body), crates/mosaic_ir/src/mono/binary.rs, crates/mosaic_c/src/code/externs/c.rs, spec chapters 4, 6 and 18

On top of `local/lent` (ff2bf4f14). Twelve mistakes were found by reading that branch and running programs with its command. All are corrected here, and so are two places in the C text.

## Done

Written, not compiled yet, except for `mosaic_syntax`:

1. `List.filled(n, x).count` is `max(n, 0)` for refinement types. A type such as `int where self < 0` could hold 0.
2. Only the `swap` of the library changes an `int[3]` in place. One that a program adds could leave another count.
3. `xs[a..<b][i] += f(&xs)` keeps what `f` has changed: the part is taken anew after it.
4. `struct Node { kids: Node[2] }` is `type.infinite`. `encode` of such a type overflowed the stack of the checker.
5. `binary.type` for types with more than 2147483647 bytes. If only the type arguments make it so large, `mono` says it.
6. Messages write `int[2][3]` as the program does, and not `int[3][2]`.
7. `t?.take(&m)` works. The place after `&` still can't be behind a `?.`.
8. `type Byte = uint8` can be the type of the numbers of cases. A trait after the colon has the message that it had, if no case has a number.
9. `enum E: uint8 {}` is `enum.number`.
10. `int[n]` with a name is `type.fixed`. It got the certain fix `int<n>`.
11. For a list of a fixed length, the note recommends an `if`, and no longer `int[2].from(…)`, which doesn't compile.
12. `xs[0..n]` with the largest `int` stops with the message of the part, not with `int.overflow`.

In C: the cases of an enum of a header are asked with `_Static_assert` whether they are constants that fit in its type. Before, a variable was accepted, and a number that was too large was cut. A case can be an expression such as `A | B`, which got the cast only for `A`. The size of a type was written as a number that no `int` holds; that can't happen any more after 5.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- `cargo check -p mosaic_syntax --tests` passes.
- With the command of `local/lent`, programs for each of the twelve show the mistake. The new tests need a new command.
- The new assertions were compiled with gcc 12 alone: constants of all kinds pass; a variable, a number that is too large and a fraction don't.
- **Not confirmed yet:** everything else. To run: `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js`, `mosaic_c`.

## Questions

None.

## For others

- `local/both` has another text for the note of `refine.unproved` (`body/proof.rs`), so 11 meets it there. For lists of a fixed length, the `if` of this branch is right, and the expected texts in `fixed_lists.txt` stay.
- Older programs in `fixed_lists.txt`, `binary.txt` and `lent.txt` that have mistakes have no expected messages yet, so `golden` fails for them until somebody writes them.
