# Smaller tables of themes in native programs

Status: working
Updated: 2026-12-30 23:22 UTC

Paths: `crates/mosaic_c/src/views/{style,app,mod}.rs`, `crates/mosaic_c/runtime/include/mosaic.h`, `crates/mosaic_rt/src/{abi,styles}.rs`, `crates/mosaic_abi/src/text_size.rs`.

## Done

- A native program had a full table of its tokens for each combination of theme, light or dark, size of text and contrast. Now a row that is the same is there once, and tokens that the size of text changes have rows of their own, because colors don't depend on them. The generator finds these tokens by comparing the values.
- Where that would be more values than before, there is one kind of row, as for devices. Their tables and their code stay as they were.
- What a program sees is the same. `mos_theme` and `mos_app` keep their sizes: the two new numbers are in gaps that were there.
- `MOS_INTERFACE` is 71.

Bytes of the tokens on Linux, counted in the C that was written before:

| Program | Before | After |
|---|---|---|
| `counter` | 3456 | 608 |
| `todo` | 9216 | 1760 |
| `mail` | 13248 | 2704 |
| `settings` | 14208 | 2752 |

## How it was tested

- `every_token_of_every_theme_is_found` compares each token of each theme with the full table, with the function that the runtime looks with (`mosaic_abi::token_at`): two themes with their own fonts and colors, in all sizes and both contrasts, without sizes, and as they are on devices.
- `what_cant_be_divided_is_not_larger_than_before`.
- Neither has run yet, and nothing was compiled.

## Not confirmed

- The size of a finished program, before and after.
- `crates/mosaic_c/tests/golden/views.c` has to be written anew.

## Questions

- The list of themes also has those that a program never shows, in all sizes: 48 of 72 in each of these programs, 1152 bytes. Should they go? Their numbers would change.
