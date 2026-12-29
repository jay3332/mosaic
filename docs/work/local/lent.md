# Places that a call lends

Status: ready
Updated: 2026-12-29 05:31 UTC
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

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- Tool 52280535901 (`19d7ad42a`, passed) built the command from this branch. With it, in the interpreter: all tests of `lent.mos` (7), `lent_states.mos` (1) and `parts.mos` (6). All programs in `examples/` are checked without a problem.
- `lent_places.mos` (7, added after it, passes with the same command): lent parts of tuples, structs, lists in lists and optionals, calls in conditions and loops, two places in one call, and assignments that read the place they lend.
- Try 52281213423 (`37de0a6d5`) stopped before any test, because the tests of `mosaic_prove` didn't compile. Corrected.
- **Not confirmed yet:** native code and JavaScript, the messages in `lent.txt`, format and clippy of the newest commit.

## Questions

None.

## For others

Nothing yet.
