# `hash()` for everything `Hashable`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/keys.mos, crates/mosaic_ir/src/mono/hash.rs, crates/mosaic_check (`traits.rs`, `members.rs`, `lang.rs`)

By the ninth machine, on top of `local/fixed-lists`. **Taken from the list:** `hash()` of [low-level.md 10](../../design/low-level.md#10-order-of-building), step 13.

## Done

Written, not compiled yet:

- `key.hash()` gives an `int` for each value of a `Hashable` type, and for a type parameter with that bound. The library says how for numbers, texts and collections, and `mono` makes it for structs, tuples and enums, so no target has code of its own for it.
- The numbers are fixed by the specification: they are the same on every target, and can be saved.
- A member `hash` that a type declares itself goes first.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- The numbers that `library/keys.mos` expects were calculated apart from it.
- With the command of Tool 52280535901, built from `local/lent`, which has this branch in it: the 6 tests of `keys.mos` pass in the interpreter.
- **Not confirmed yet:** native code and JavaScript, format and clippy.

## Questions

None.

## For others

Pictures (`Image`) are `Hashable`, but only `==` knows what is in them. All give 0 here, which is right and slow in a table.
