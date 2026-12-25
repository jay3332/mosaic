# `build-6`: native programs from an installed `mosaic`

Status: working
Updated: 2026-12-25 15:36 UTC
Paths: `tools/{libraries.py,install.sh,install.ps1,test-install.sh,test-install.ps1}`, `.github/workflows/tool.yml`, `crates/mosaic_tools/src/build/native.rs`, a test in `crates/mosaic_c/src/whole/library.rs`, `docs/guide/19-shipping.md`, and this

It goes on from `build-5` and has all of it.

## Done
- **Whoever installed `mosaic` could build pages and no native programs**: what these are linked with was only made from the source, and the message said to install it again, which didn't help. The archives have it now, once for windows and once for terminals, because with both in one a terminal program is twice as large and opens a window. Neither Rust nor Python is needed any more, only a C compiler.
- An archive for macOS is 18 MB with both. `mosaic build` in a new project makes the page, the app with its DMG, and the program for terminals in 0.6 s.
- For other systems, phones and `--lib` the message and `mosaic doctor` say now how to get them: with the source, by `cargo install`. `doctor` called Windows "ready" on a Mac where no program for it could be linked.

## How it was tested
- `tools/test-install.sh` with an archive made here, in a home of its own, with `cargo`, `rustc` and `python3` that refuse. The programs were built, and not started.
- The other systems: `Tool` with `systems=all` runs for this branch.

## Questions
None.

## To go on
- What `Tool` says about Linux, Windows and Intel.

## For others
- Whoever changes `features` in `crates/mosaic_c/src/whole/library.rs` changes `tools/libraries.py` too. A test says so.
