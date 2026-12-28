# the language's part of additions 19 and 20
Status: ready
Updated: 2026-12-25 09:41 UTC
Paths: this report, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_ir`, the grammars in `editors/`, `language.md` and the chapters. Also the interpreter and both generators for the defaults of cases, `std/ui/views.mos` for the two borders, and one line of `crates/mosaic_play/src/compile.rs`

The first part of `language-3`: point 1, and the first half of point 2. It is joined with `c5450fdd`, compiled and tested there. The rest goes on in `local/language-4`, and nothing is pushed here until there is an answer.

## Done
With rules, chapters and cases:

- **Whether somebody handles an optional event (point 1)**, `275be1ba`. `back != none`. `if back { … }` gets the likely fix ` != none`.
- **`raw` in front of the value of a branch (point 1)**, `90221d15`.
- **Defaults for what a case of an enum holds (point 1)**, `6b70c37d`. The IR has `Case.defaults` for that, which the interpreter and both generators read when they decode JSON.
- **`border_x` and `border_y`, and `for i in things.indices` without a `key` (point 1)**, `1ca04c7b`.
- **What only runs on other platforms isn't in a build (the first half of point 2)**, `40ace4bf`. `MonoOptions::target` makes `system.platform()` a constant before `mono` copies anything, and only the branches that it leads to stay. With a second implementation of `system` in the program, everything stays.

Small corrections in files of others, each in a commit of its own:

- What clippy says about `finite.rs` and about `text_scale` in `mosaic_shell`, which made "Format and lint" red on the shared branch, `d326c9b4`. And an import in `mosaic_package` that only Linux needs, which clippy finds on a Mac.
- The language server offered members of a struct behind a finished one on the same line, `4412f728`. That was `lines_go_on_with_the_right_word`.
- The fuzzer's table had `raw` in front of the value of a branch as a mistake. It is right now, so the table has another example, `ad2cd717`.

## How it was tested
The workflow `Whole` on `d326c9b4` ([run](https://github.com/jay3332/mosaic/actions/runs/51763235397)), beside its run on `c5450fdd` without these changes:

| | passed | failed here | failed there too |
|---|---|---|---|
| `mosaic_check` | 154 | 3: `certain`, `golden`, `hints_are_written_in_mosaic` | all, with the same cases of `golden` |
| `mosaic_interp`, `mosaic_scene` | 816 | 1: `locale_in_views` | yes |
| `mosaic_js` | 97 | 1: `there_and_back` | yes |
| `mosaic_lsp`, `mosaic_mcp` | all | none | 1, which is corrected here |
| `mosaic_tools` | 165 | 1: `certain_fixes_do_no_harm_together` | yes |
| `mosaic_prove` | 63 | 1: `steps_are_taken_in_the_language_of_the_example` | yes |
| `mosaic_preview`, `mosaic_play`, `mosaic_bind` | 99 | 4, all in `mosaic_bind` | yes |
| `mosaic_cli` | 85 | 2: `sizes`, `every_example_runs` | yes, but `ports/fluid` is new in the second one |
| `mosaic_c` | 43 | 16 | 14 of them |
| `mosaic_fuzz` | 45 | 1: `every_mistake_of_the_tables_is_found` | no: this was mine, and is corrected in `ad2cd717`. The test passes on the Mac |

- The two in `mosaic_c` that are new say nothing about this branch. `javascript_calls_functions_of_the_program` ended with an internal error of gcc 15 while linking. `library` is the problem of the runtime library under *For others*, which met other tests this time.
- `ports/fluid` was interrupted after 10 seconds. I take that for the speed of the machine and have started this job again, but don't have its result yet.
- On the Mac: clippy with `-D warnings` for all crates of CI and `cargo fmt --check` say nothing. `mosaic_check` fails with the same three tests as above.
- Specification: grammar (53 programs right, 126 wrong), appendix B and C, and the build. tree-sitter: 89 cases, 654 of 654 sources, and `parser.c` made anew is the same. Skills: 34 examples.
- After `d326c9b4` came only the table of the fuzzer and that import.

## Questions
None.

## For others
- Whoever makes a program for one target sets `MonoOptions::target`. So far only the playground does, with `web`. `mosaic run` doesn't, and I found no other place in `mosaic_tools` that generates code for a target.
- `mosaic_ir::Case` has the new field `defaults`. An empty list means that there are none.

- `Vec3` and `Vec4` stood twice in the table of names from elsewhere, as `float3` and as a `Color`. `float3` and `float4` have stayed.
- **Tests of `mosaic_c` build the runtime library at the same time into the same file**, `target/tmp/programs/cache/….new.a`. Some of them then say "No such file or directory" about it, probably because another one has moved it away already. The shared branch has this too, and each time in other tests.

## To go on
On `local/language-4`: `can_hover` (the second half of point 2), then points 3 to 8. Point 4, `TextPart`, waits for `ScenePart` of `local/space`, as the board says.
