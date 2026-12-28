# Native code: smaller structs, and parts that are lent
Status: working
Updated: 2026-12-28 08:41 UTC
Paths: crates/mosaic_c/src/types, crates/mosaic_c/src/code/constant.rs, later crates/mosaic_ir/src/uses

By the eighth machine, on top of `local/repairs`. **Taken from the list:** steps 4 and 5 of [low-level.md 10](../../design/low-level.md#10-order-of-building).

## Done

- **Small fields move into gaps** (step 4). Fields stay in the order of the declaration, and one that fits into a gap before it goes there: `{ bool, float, bool, float, bool }` takes 24 bytes and not 40. `ordered` in `types/layout.rs` is the one place that decides it.
- **Only structs of the program.** The runtime reads `Pointer`, `Key`, `Request` and others of the library with a layout of its own, so those keep their order, and tuples too. Whoever writes a struct without the names of its fields has to ask `Layouts::order`. Constants do.

## To do

- Files are read straight into their list.
- Step 5, parts that are only read are lent.

## How it was tested

On Linux, without the address sanitizer: the blocks of `programs` of `mosaic_c` with the new `gaps.mos`, `golden`, and its unit tests, one of which compares 10,000 random structs with what C makes of them.

## Questions

None.
