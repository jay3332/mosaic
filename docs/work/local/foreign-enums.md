# Enums of C headers

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_syntax (`parser/system.rs`, `parser/data.rs`), crates/mosaic_check/src/externs, crates/mosaic_c/src/code/externs/c.rs, crates/mosaic_bind, spec chapters 3 and 18

By the ninth machine, on top of `local/hash` and `local/foreign`. **Taken from the list:** step 4 of [annotations.md 11](../../design/annotations.md#11-order-of-building).

## Done

Written, not compiled yet:

- `enum Answer = "int" { case ok = "SQLITE_OK" }` in a block for C. The C compiler puts the numbers in, and a name that the header doesn't have is `extern.mismatch`.
- `Answer?` gives `none` for a number that no case has, and `Answer` stops with `extern.result`. An optional one is only for what C gives.
- `mosaic bind` makes such an enum of an enum in the header that a function takes or gives. Results are optional there, because a newer version of a library can have more cases. Flags, enums in fields of structs, and enums that no function uses stay constants.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- Tool 52280535901 compiled it as a part of `local/lent`, without its tests.
- **Not confirmed yet:** everything else. Clippy found one line in `enums.rs` (Try 52281213423), corrected.

## Questions

None.

## For others

Nothing yet.
