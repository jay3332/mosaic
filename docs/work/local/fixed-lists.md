# Lists of a fixed length: `T[4]`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_syntax (types), crates/mosaic_check (`types.rs`, `body/place.rs`, `body/position.rs`, `refine/term.rs`), crates/mosaic_ir/src/mono/binary.rs, std/core/binary.mos

By the ninth machine, on top of `local/enum-numbers`. **Taken from the list:** `T[n]` of [low-level.md 10](../../design/low-level.md#10-order-of-building), step 13.

## Done

Written, not compiled yet:

- `T[4]` in the parser, the formatter, the editors' grammar and the specification. It is a refinement type of its own for each item type and count.
- `xs[i] = …`, `xs[i].part = …` and `xs.swap(i, j)` keep the type. Literals, `List.filled`, `map`, `reversed`, `sorted` and `enumerated` prove the count.
- `list.outside` for an index written as a number that isn't in the list, and `type.fixed`.
- **Found on the way:** `Self.size()` in a trait or an `extend` was an error, though the message said that `Self` is known there. It is the type now, also in `Self(1, 2)`.
- `std.binary` reads and writes `uint8[4]`, and `encode_items` the items of any list.

Not done: a constant as the count, items of a type parameter, and native code that puts the items into the struct (step 14).

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- `spec/check_grammar.py`: no problems.
- With the command of Tool 52280535901, built from `local/lent`, which has this branch in it: the tests of `fixed_lists.mos` (8) and `selfs.mos` (2) pass in the interpreter.
- **Not confirmed yet:** native code and JavaScript, the messages, format and clippy.

## Questions

None.

## For others

Nothing yet.
