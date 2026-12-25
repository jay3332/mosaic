# Sizes in bytes, step 1 of `cores.md`
Status: ready
Updated: 2026-12-25 06:45 UTC
Paths: `mosaic_syntax`, `mosaic_check`, `mosaic_fuzz`, `std/core/locale.mos`, `editors/`, chapter 2, `skills/mosaic/references/language.md`

Only step 1 of section 19 is here. Step 2, `in_background`, is on the branch `local/background-2` with a report of its own, and so are the questions and deviations that stood here before.

## Done
- The units `b` and `gb`, and `0b` alone as zero bytes. The grammars in `editors/` take any word as a unit, so they stay as they are and only get cases.
- `1.001kb` was refused as "not a whole number of bytes", because a `float` holds a little less. Now the digits decide. Whole numbers are exact also above 2^53, and a size that `int64` can't hold is `number.range`; until now it became a wrong number.
- `ByteSize.text()` divides by `1b`, not by `1kb` and times 1000.

## How it was tested
On the Mac, with other work running beside it. The branch has the shared branch at `abdc710d` in it. That commit was tested alone in the same way, and the failures were compared by their content, not only by name.

| | |
| --- | --- |
| `python3 spec/check_grammar.py` | No problems |
| `spec/diagnostics.py`, `spec/properties.py` | The generated tables stay the same |
| `cargo test -p mosaic_syntax` | One fails, as on `abdc710d`: `standard_library`, because `std/core/services.mos` isn't formatted. It was seen only here, but neither that file nor the formatter is changed here |
| `cargo test -p mosaic_check` | The same six fail as on `abdc710d`: `every_name_is_there_once`, `certain_fixes_are_what_was_meant`, `examples`, `golden` (the same 20 cases), `components_become_what_the_ir_says`, `a_list_of_all_tokens`. None of the 20 cases was changed here |
| `cargo test -p mosaic_fuzz -p mosaic_interp -p mosaic_tools` | The same eleven fail as on `abdc710d`: `codes_are_covered`, `old_mistakes_stay_away`, `interfaces_do_what_is_known_about_them`, `every_mistake_of_the_tables_is_found`, `both_forms_of_a_program_do_the_same`, `a_root_that_is_replaced`, `a_range_can_have_ends_of_every_integer_type`, `each_service_ends_in_a_turn_of_its_own`, and three of `docs::tests` |
| `cargo clippy` on these five | Nothing in the lines of this branch. `items.rs:36` of `mosaic_syntax` has two equal blocks, which is an error with `-D warnings` |
| `editors/`: tree-sitter, TextMate, Sublime, highlight.js, Prism | `std/core/vectors.mos` doesn't parse, and one case of `recovery.txt` fails. Neither they nor the grammar are changed here. That wasn't compared with a run of `abdc710d` |
| `cargo check -p mosaic_prove -p mosaic_js -p mosaic_c` | Compiles |

After the comparison only `is_whole` in `lexer/numbers.rs` was written in a shorter way, for clippy, and `suffix.rs` formatted; then `mosaic_syntax` and the cases of `numbers.txt` ran again.

Not run: the tests of `mosaic_prove`, `mosaic_js` and `mosaic_c`, those of Visual Studio Code, Neovim, Helix and Zed, and anything on top of `28728d8d`, with which this merges without a conflict.

## To go on
Nothing is left of step 1. Step 2 goes on in `local/background-2`.
