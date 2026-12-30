# The editor server tells mistakes sooner

Status: working
Updated: 2026-12-30 01:00 UTC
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

Not tested yet: the crates in *Try*. `mosaic_lsp` had one failure (52645780994), in the new test `mistakes_are_told_before_everything_is_checked`: a mistake was shown twice until everything was checked, if several places had changed at once. That is repaired and waits for its run, and so do `mosaic_check` with the new test `kept` and the run with mistakes on purpose (`local/editor-fast-mistake`, never to be joined).

## Questions

None.

## For others

- Whoever adds a table to the checker with something that is made while declaring: loops there go through `added!(self.table)`, and `Known` counts it. The test `kept` names each field of what a look gives, so a new one has to be added there.
