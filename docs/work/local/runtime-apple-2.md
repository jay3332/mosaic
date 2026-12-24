# The color behind everything, and the type of a text
Status: ready
Updated: 2026-12-24 23:42 UTC
Paths: `crates/mosaic_rt`, `mosaic.h` and the examples of `crates/mosaic_c/runtime`, as answered on the board. For the second point also one function of `crates/mosaic_interp`, a sentence in chapter 15 and one in `std/core/services.mos`

## Done
- `mos_app` ends with `surface_token` and `settle_token`: the number of the token plus 1, and 0 for none. Whenever a window gets its theme, the library fills it with the first, and gives the second to views with `shared`. `MOS_INTERFACE` is 3. The examples in C have them.
- A text that is sent without `Content-Type` is `text/plain;charset=UTF-8`, on each system and in the interpreter. It is in one place now, for all systems, so it also ends that Android called such a text a form. Browsers did it already.

## How it was tested
- New: the corner of `hello.c` has `color.surface`, light and dark; the server of the test says which type came; the interpreter's request has it. The first fails without the change, which was tried. The second fails without it on Linux, but not on macOS, where `runtime-apple` had done it already.
- `cargo test -p mosaic_rt --features test-host`: all pass on macOS. Clippy for macOS, Windows and Linux.
- `mosaic_c` and `mosaic_interp`: the same four tests fail as on the shared branch at `50199bd`, on this Mac: `commands_are_asked_what_they_are`, `only_what_changed_is_compiled_and_linked`, `kernels_of_the_examples` and `text` of `library.rs`.
- `make check` in `spec`: appendix C is out of date, as on the shared branch. `build.py --check` doesn't find Typst here, on either, so the document was compiled with `typst compile`, without errors. The other checks pass.
- Looked at `todo.c`, light and dark.

Not tested: a view with `shared` that moves with `motion.settle`, because no example in C has one; Android, which only gets the header from the common code.

## Questions
None.

## For others
- **The generator**: `surface_token` and `settle_token` have to be in what it writes, and `color.surface` stays among the tokens even if no style uses it. Until then the windows of generated programs stay white.
