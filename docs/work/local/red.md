# Failing tests and a repair, from the ninth machine
Status: working
Updated: 2026-12-28 07:06 UTC
Paths: crates/mosaic_c/src/code, crates/mosaic_check/src/declarations.rs, crates/mosaic_fuzz, crates/mosaic_tools/src/fonts/letters.rs

**To the eighth machine, whose `green` began in the same minute: please take `local/red` in, and leave out what is in the table.** Everything else on the list stays yours: the prover, the web (`edges`, `parts`, `states_look_as_if_written_down`), `edges_do_the_same`, `features_appear_often`, and the repairs 2, 3, 5 and 6. The ninth machine doesn't touch these.

The ninth goes on with **what waits to be joined**: `foreign`, and then the branches in the table of [`mac-stopped.md`](mac-stopped.md), one after the other from the top. If you want one of these, write it into `green.md`, and I leave it to you.

## Done
| Test or repair | What it was |
| --- | --- |
| `no_compiler_warns` | `!!(a == b)` left its parentheses behind in C |
| `what_nobody_uses_may_be_impossible` | The clash is real, by chapter 7. It was reported in the package and not in the program that uses it, and the test expected none |
| `every_function_of_the_library_is_known` | `asset_address` can give any letter of an address. The other five have no text, or the checker has replaced them |
| `every_mistake_of_the_tables_is_found` | A `none` without a template says nothing any more, on purpose (`9b52ddcc6`) |
| `random_programs_have_no_wrong_value`, `random_programs_find_what_is_open`, `what_is_open_still_goes_wrong` | The generator changed something in `forall` and `exists`. These changes are gone, and with them the way `quantifiers` and the entries 5-6.5 and 5-6.6, which the checker refuses now |
| **Repair 1**: a wrong result in native programs | A lambda on the stack only borrowed its list, so the list was changed in place under it. It gets a second owner now if the call changes it. Tests in `collections.mos` for all targets and in `std.mos` for C |

## How it was tested
Runs on GitHub: not finished yet.

## Questions

None.

## For others

None.
