# `build-6`: native programs from an installed `mosaic`

Status: ready
Updated: 2026-12-25 16:36 UTC
Paths: `tools/{libraries.py,install.sh,install.ps1,test-install.sh,test-install.ps1}`, `.github/workflows/tool.yml`, `crates/mosaic_tools/src/build/native.rs`, a test in `crates/mosaic_c/src/whole/library.rs`, `docs/guide/19-shipping.md`, and this

It goes on from `build-5` and has all of it.

## Done
- **Whoever installed `mosaic` could build pages and no native programs**: what these are linked with was only made from the source, and the message said to install it again, which didn't help. The archives have it now, once for windows and once for terminals, because with both in one a terminal program is twice as large and opens a window. Neither Rust nor Python is needed any more, only a C compiler.
- An archive for macOS is 18 MB with both. `mosaic build` in a new project makes the page, the app with its DMG, and the program for terminals in 0.6 s.
- For other systems, phones and `--lib` the message and `mosaic doctor` say now how to get them: with the source, by `cargo install`. `doctor` called Windows "ready" on a Mac where no program for it could be linked.

## How it was tested
- `tools/test-install.sh` with an archive made here, in a home of its own, with `cargo`, `rustc` and `python3` that refuse. The programs were built, and not started.
- [`Tool` with `systems=all`](https://github.com/jay3332/mosaic/actions/runs/51813514569): both installers on Linux (both processors), macOS (both) and Windows, each with a new project that becomes a program for windows and one for terminals, where Rust can't be found.

## Questions
None.

## To go on
- `effects-6` gives programs with `pixel` or `backdrop_blur` the renderer for the card. Whoever joins both: an installed `mosaic` then needs a third library with it in `tools/libraries.py`, which I add as soon as both are in the shared branch.

## For others
- Whoever changes `features` in `crates/mosaic_c/src/whole/library.rs` changes `tools/libraries.py` too. A test says so.
- Tests that followed a rule that has changed since: the three cases with functions of a service that have effects (`needs { }` now), the prover's row, and the gallery for terminals, whose tiles weren't `selectable`. The better messages of the joined state are in `tests/cases`.
- A message about components inside of each other names all of them: with forty, `view.key` is forty lines long.
