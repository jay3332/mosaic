# Work in the background, steps 1 and 2 of `cores.md`
Status: working
Updated: 2026-12-25 05:30 UTC
Paths: `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_prove`, `mosaic_fuzz`, `std/core`, `editors/`, chapters 2, 6 and 15, `skills/mosaic/references`, `docs/guide`

## Done
- **Step 1**, written and not built yet: the units `b` and `gb`, and `0b` alone as zero bytes. The grammars in `editors/` take any word as a unit, so they stay as they are and only get cases.
  - `1.001kb` was refused as "not a whole number of bytes", because a `float` holds a little less. Now the digits decide. Whole numbers are exact also above 2^53, and a size that `int64` can't hold is `number.range`; until now it became a wrong number.
  - `ByteSize.text()` divides by `1b`, not by `1kb` and times 1000.

## How it was tested
Nothing was run yet.

## Questions
None yet.

## For others
Nothing yet.

## To go on
Build step 1 and run the tests of `mosaic_syntax`, `mosaic_check`, `mosaic_fuzz` and `editors/`, and `python3 spec/check_grammar.py`. Then step 2.
