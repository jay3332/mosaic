# The editor server tells mistakes sooner

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 06:29 UTC
Paths: crates/mosaic_check, crates/mosaic_lsp, crates/mosaic_base/src/index.rs

What was worth taking from `race-editor`, `race-editor-2` and their branches, which stopped on 25 December, written anew on `both-next` where that has changed too much.

## Done

- **The library is declared by itself, before the program, in every check.** Names, types and declarations come in two parts: first the files of the library, then those of the program (`Checker::declare`, `shared.rs`). Loops that make them go through what is new only (`added!`).
- **The editor server keeps the first part** (`Look::is_kept`): every check there begins with a copy, and the copies for the next key press are made after each check (`get_ready`). If somebody changes a file of the library, or asks about a place in one, nothing kept is used. `mosaic check` and builds do the same as before.
- **A document that has changed is looked at first** (`first_look`), on a thread of its own, and what is wrong with it is told without a version. The version comes with the complete answer, as before. What only the last complete check knew stays until then.
- The complete check starts at once after a key press, and checks only the code of the library that the program uses.
- Two errors that one change repairs are still one error in a file, but each file says its own.

Left out: less memory for syntax trees (boxes), tables that all checks share, and renaming without a check. They touch much code for a small gain here, and the branches have them.

## How it was tested

**Times**, with the finished command of `both-next` (`fb5534d37`) and of this branch (`a69bb5041`, *Tool* 52645035510), taken in turns: from a key press to the message, in a package of components that use each other. Parts of the time of `both-next`:

| Components | A mistake is told, or is gone | Everything is checked |
| --- | --- | --- |
| 100 | 1/40 | 1/9 |
| 1,000 | 1/35 | 3/5 |

A part of that is the pause that the server made before each check, which is gone. The server needs a tenth less memory than before.

**The same messages as before**: in 45 examples `mosaic check` says the same with both commands, and pages built from four of them have the same bytes. Both servers got the same 324 random changes to packages of `examples`: after each the complete diagnostics of all files were the same. In these and 1,283 more changes, everything that was told early was still there in the end.

**Tests**: *Try* 52653323027 of `mosaic_check`, `mosaic_lsp` and `mosaic_base` (`5fcad1c62`) failed in three places and changed no expected text. All of `mosaic_lsp` and `mosaic_base` passed, and so did `kept`, which compares 1,000 random changes with fresh checks. The failures, all in `mosaic_check`:

- `a_file_is_part_of_the_program_as_it_is` took a constant of the library for its own, by the end of the name. It looks for the whole name now, and passes in *Try* 52689726340 of `local/services`.
- `golden` (a list of targets in `apps`) and `examples_are_right` (an example in chapter 17) fail in the same way on `local/size-limits`, without this change. `local/four-together` corrects both (`2f8b75fb6`).

**What `kept` finds, and how fast.** On `local/editor-fast-mistake` (*Try* 52686076602 of `e862413f6`, never to be joined) seven mistakes were made on purpose, one after the other. Without one, 15 minutes of random changes found nothing.

| Mistake | Found |
| --- | --- |
| A changed library isn't noticed | after 3.5 s, at the fifth change of a package |
| The library is kept without its notes for languages | after 0.4 s, before any change |
| A text is kept by the id of a type | after 3.3 s, at the fourth change |
| The library is kept with the other prelude | after 0.5 s, before any change |
| A place in the library isn't noticed | not in two minutes: `a_place_in_the_library` |
| The first look leaves out files with a name that is written there | not in two minutes: `early_errors_about_names_of_other_files` |
| The first look tells an error whose reason is in another file | not in two minutes: `early_errors_with_a_reason_in_another_file` |

The last three have a small test of their own now, in `tests/look.rs`. No run has seen them yet. That each would fail with its mistake is known from reading. For the two about the first look, `mosaic check` also says what the tests expect of a check of everything, with and without the other file.

What the random changes found, they found in the first five changes of a package. So `kept` now makes 10 changes to each of 20 packages by chance instead of 50 to each of 10: 200 and not 500. 500 took 83 seconds in *Try* 52689726340, and passed. 200 should take less than half of that, which isn't measured. `STEPS=50 ROUNDS=10000` makes more by hand.

The expected texts of `mosaic_c`, `mosaic_js` and the other crates are tested on `local/services`.

## Questions

None.

## For others

- Whoever adds a table to the checker with something that is made while declaring: loops there go through `added!(self.table)`, and `Known` counts it. The test `kept` names each field of what a look gives, so a new one has to be added there.
