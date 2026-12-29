# The editor server tells mistakes sooner

Status: working
Updated: 2026-12-29 22:25 UTC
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

## Questions

None.

## For others
