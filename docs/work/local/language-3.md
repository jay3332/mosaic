# the language's part of additions 19 and 20
Status: working
Updated: 2026-12-25 06:57 UTC
Paths: this report, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_ir`, the grammars in `editors/`, `language.md` and the chapters. Also the interpreter and both generators for the defaults of cases, `std/ui/views.mos` for the two borders, and one line of `crates/mosaic_play/src/compile.rs`

Compiled and tested on `b5afeb9b`. It isn't `ready`, because the shared branch (`21dc7d1e`) collides with it in 7 files by now.

## Done
With rules, chapters and cases:

- **Whether somebody handles an optional event (point 1)**, `275be1ba`. `back != none`. `if back { … }` gets the likely fix ` != none`.
- **`raw` in front of the value of a branch (point 1)**, `90221d15`.
- **Defaults for what a case of an enum holds (point 1)**, `6b70c37d`. The IR has `Case.defaults` for that, which the interpreter and both generators read when they decode JSON.
- **`border_x` and `border_y`, and `for i in things.indices` without a `key` (point 1)**, `1ca04c7b`.
- **What only runs on other platforms isn't in a build (the first half of point 2)**, `40ace4bf`. `MonoOptions::target` makes `system.platform()` a constant before `mono` copies anything, and only the branches that it leads to stay. With a second implementation of `system` in the program, everything stays.

## How it was tested
Beside a copy of `b5afeb9b` without these changes, on a loaded computer:

| | here | what also fails without the changes |
|---|---|---|
| `mosaic_syntax`, `mosaic_ir` | `corpus::standard_library`, `repeated_pieces`, `deep_json` fail | the same |
| `mosaic_check` | `certain`, `examples`, `golden`, `lowered`, `a_list_of_all_tokens` fail | the same, and `every_name_is_there_once`, which is corrected here |
| `mosaic_interp` | `examples`, `seams`, `a_root_that_is_replaced`, `a_range_can_have_ends_of_every_integer_type`, `each_service_ends_in_a_turn_of_its_own` and 4 of `components` fail | the same |
| `mosaic_lsp`, `mosaic_tools`, `mosaic_play`, `mosaic_shader` | 5 fail | the same |
| `mosaic_prove` | 4 fail | the same |
| `mosaic_js`, `mosaic_fuzz` | 39 fail | 38 of them. The other is `types_that_follow`, which isn't there, and fails only because of `zone_offset`, as most tests of the library do |

- Of the golden cases of the checker, only mine have new lines. The other cases in the files that change say the same with and without the changes (219 compared).
- Defaults of cases were read from JSON in the interpreter and in C (40 calls). For C, the double `Named` in `tests/std.mos` had to be renamed for the moment. In JavaScript the test of the library fails because of `zone_offset`, and names nothing else.
- What `MonoOptions::target` leaves out: `tests/targets.rs`, for no target and four targets. A view calls `system.platform()` there without a message.
- Specification: grammar, appendix B and C, and the build have no problems. tree-sitter: 88 cases, 653 sources. Skills: no problems.
- Clippy says nothing about the files that changed, except for one type in `heard.rs`, which has a name now. Clippy didn't run again after that.
- Not run: the rest of `mosaic_c`, and `fronts.rs` of `mosaic_rt`.

## Questions
None.

## For others
- Whoever makes a program for one target sets `MonoOptions::target`. So far only the playground does, with `web`. `mosaic run` doesn't, and I found no other place in `mosaic_tools` that generates code for a target.
- `mosaic_ir::Case` has the new field `defaults`. An empty list means that there are none.

- `Vec3` and `Vec4` stood twice in the table of names from elsewhere, as `float3` and as a `Color`. `float3` and `float4` have stayed.

## To go on
1. Take in the shared branch. Collisions: `mosaic_c/tests/std.mos`, `mosaic_check/src/body/{infer,simple}.rs`, `mosaic_syntax/src/tree.rs`, chapters 03 and 04, and `parser.c`, which is made anew. Use the version of tree-sitter in `editors/node_modules`: another one also changes `array.h`. Then the tests once more, and `ready`.
2. `can_hover` (the second half of point 2). It goes through the checker, the interpreter, both generators, the scene and the ABI.
3. Points 3 to 8 of the board.
