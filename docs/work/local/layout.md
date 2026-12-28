# Native code: smaller structs, and parts that are lent
Status: working
Updated: 2026-12-28 09:00 UTC
Paths: crates/mosaic_c/src/types, crates/mosaic_c/src/code/{constant,parts,opened,looping}.rs, crates/mosaic_c/runtime

By the eighth machine, on top of `local/repairs`. **Taken from the list:** steps 4 and 5 of [low-level.md 10](../../design/low-level.md#10-order-of-building).

## Done

- **Small fields move into gaps** (step 4). Fields stay in the order of the declaration, and one that fits into a gap before it goes there: `{ bool, float, bool, float, bool }` takes 24 bytes and not 40. `ordered` in `types/layout.rs` is the one place that decides it.
- **Only structs of the program.** The runtime reads `Pointer`, `Key`, `Request` and others of the library with a layout of its own, so those keep their order, and tuples too. Whoever writes a struct without the names of its fields has to ask `Layouts::order`. Constants do.
- **Parts of lists that are only read are lent** (step 5, the most of it), in native code: `mosaic_c/src/code/parts.rs`. `map`, `filter`, `fold`, `any` and the like are put into their callers, so they gain too.
  - `for x in xs.drop(1)`, also with `take`, `slice` and parts of parts.
  - `string.from_chars(chars.slice(a, b))` and `string.from_bytes(…)`, as every parser writes it.
  - `let row = cells.slice(a, b)`, if the function only asks for its items, its count, a loop or a text of it, and the list doesn't change and isn't given away.
  - `text.slice(a, b) == other` and `!=`, so also `starts_with`, `ends_with` and `has`: `mos_str_part_is` compares without making a text.

| | copied | lent |
| --- | --- | --- |
| 20 times 20,000 words cut out of a text | 10.5 ms | 6.0 ms |
| 2,000 times `xs.drop(i).take(10)` of 100,000 numbers | 14.7 ms | 0.3 ms |
| 10,000 rows of 1,000 numbers, the largest of each | 4.1 ms | 4.0 ms |

## To do

- A part as an argument of a function that isn't put into its caller is still copied. That needs a second version of the function.
- `part.first`, `part.last` and `part.get(i)`, a part of a list in a field of a local, and parts in functions that wait.
- Files are read straight into their list: moved to step 8. Only the thread of the program may make blocks (`runtime/src/pools.h`), and a file is read on another one. It would save one copy of the file.

## How it was tested

On Linux, without the address sanitizer: the blocks of `programs` of `mosaic_c` with the new `gaps.mos` and `parts.mos` (12 cases: what changes, is given away or ends while a part of it is read), `golden`, and its unit tests, one of which compares 10,000 random structs with what C makes of them.

## Questions

None.
