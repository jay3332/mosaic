# Places that a call lends

Status: working
Updated: 2026-12-28 10:34 UTC
Paths: crates/mosaic_syntax, crates/mosaic_check/src/lent.rs, crates/mosaic_check/src/body/lend.rs, spec chapters 3 and 6, skills, editors

By the ninth machine, on top of `local/foreign-enums` and `local/slices`. **Taken from the list:** step 7 of [low-level.md 10](../../design/low-level.md#10-order-of-building).

## Done

Written, not compiled yet:

- `func add_all(from: List<int>, mutating into: List<int>)`, called as `add_all(xs, into: &all)`, for functions of modules and types, also together with a mutating `self`.
- **No generator, interpreter or prover needed anything.** One changed parameter goes to the front, where `self` of a `mutating func` stands. Several become one tuple there (`lent.rs`).
- Parts of lists after `&` use the copies of `xs[a..<b]`.
- Messages: `lend.missing`, `lend.needless`, `lend.place`, `lend.twice`, `lend.parameter`, `lend.value`, `lend.waits`. `inout x: T` gets the certain fix `mutating`.

**Not done:** lambdas with `mutating` parameters, `change_chunks`, `mutating` in `extern c`. With two places in one call, native code copies both lists, because the tuple is a second owner. A part is copied too.

## How it was tested

Not yet.

## Questions

None.

## For others

Nothing yet.
