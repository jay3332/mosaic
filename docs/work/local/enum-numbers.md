# Numbers for the cases of an enum, and `std.binary`

Status: ready
Updated: 2026-12-29 05:31 UTC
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

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- With the command of Tool 52280535901, built from `local/lent`, which has this branch in it: the tests of `binary.mos` (6) and `case_numbers.mos` (5) pass in the interpreter.
- Try 52271698087 failed. Its causes are corrected, except `effects_follow` in `mosaic_js/tests/pixels.rs`, which isn't from this branch: it passed in 12 other runs, and its script compared the pictures before the page had scrolled. That is corrected on `local/lent`.
- **Not confirmed yet:** a whole run with the corrections.

## Questions

None.

## For others

Programs for the command line, which `modules.md` calls not begun, are on `local/command-line` of the eighth machine.
