# `build-7`: programs with the renderer from an installed `mosaic`

Status: working
Updated: 2026-12-25 17:46 UTC
Paths: `crates/mosaic_c/src/whole/library.rs`, `crates/mosaic_tools/src/build/{native,library}.rs`, `tools/libraries.py`, both `tools/test-install` scripts, `shortened` in `crates/mosaic_check/src/comps/rules/keys.rs`, and this

What the board asked for when it joined `build-6` and `effects-6`.

## Done
- An installed `mosaic` has a third library, `libmosaic_rt_gpu.a`, for programs with a window that need the renderer for graphics cards. Everything else is linked with the smaller one, as before. A new project is 2.3 MB without it and 2.5 MB with it on macOS.
- Where that library is missing, the build ends with "this program needs the renderer for graphics cards, which this Mosaic doesn't have", and names `renderer = "software"` and the command that installs everything.
- The licenses that come with a program name what the renderer is made of, if it is there. They didn't before.
- `view.key` names the first three components on the way to what remembers something, how many are between, and the last one.

## How it was tested
- `tools/test-install.sh` with an archive made here, where Cargo, Rust and Python refuse to work: a program for windows, one with the renderer, one for terminals, and the message without the library.
- `Tool` with `systems=all` runs for this branch.

## Questions
None.

## To go on
Web components, on a branch of their own.

## For others
- Three files of cases expected what the checker said before the last joins. They are written anew. **Two mistakes with the same text are one now**: in "an implementation that does more than its service says", `is_demo` and `size` both change `asked`, and only the second is told, until it is corrected. The first one with its fix would be better.
