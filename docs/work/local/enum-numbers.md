# Numbers for the cases of an enum, and `std.binary`

Status: working
Updated: 2026-12-28 10:03 UTC
Paths: crates/mosaic_syntax (enums), crates/mosaic_check (enums, `binary.rs`), crates/mosaic_ir/src/mono/binary.rs, std/core/binary.mos, spec chapters 3, 4 and 7

By the ninth machine, on top of `local/expect-items`. **Taken from the list:** what [annotations.md 11](../../design/annotations.md#11-order-of-building) says about enums, and `std.binary` of [low-level.md 10](../../design/low-level.md#10-order-of-building), step 13.

## Done

- `enum Kind: uint8 { case hello = 1, case bye = 2 }` has `number` and `Kind.from(byte)`. The parser writes both members as code, so no generator knows about them. `enum.number` reports cases without a number, numbers twice, and types that aren't whole.
- `mosaic docs` shows the numbers, and `mosaic diff` says that another number breaks what was saved.
- `Weekday`, `DateStyle` and `TextLength` of the library use it.
- `to_bits()` and `from_bits` for `float` and `float32`. NaN has one pattern on every target.
- `std.binary`: `encode`, `decode`, `size`, `Reader`. The library says how numbers and `bool` are written; `mono` makes the functions for structs, tuples and enums with numbers, field by field, and only looks for mistakes in parts that can have some. `binary.type` names the path to the field that has no fixed size.
- Decided here: a struct with a private field, and a refinement type, can't be read from bytes, because nobody would have checked them. Nobody can give `Binary` to a type of their own.

Not done: enums in `extern c` and `mosaic bind` (annotations.md 11, step 4), and `T[n]`, which is on `local/fixed-lists`.

## How it was tested

Tool 52270616961 compiled everything up to the last corrections. With its command, 4 of the 6 tests in `library/binary.mos` passed in the interpreter; the two others called a function of the library that the checker had left out, which is corrected and not confirmed yet. The 5 tests of `case_numbers.mos` passed. Try 52271698087 is running.

## Questions

None.

## For others

Programs for the command line, which `modules.md` calls not begun, are on `local/command-line` of the eighth machine.
