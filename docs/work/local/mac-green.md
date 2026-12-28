# What was red only on macOS

Status: ready
Updated: 2026-12-25 12:50 UTC
Paths: small corrections in `crates/mosaic_rt/src/turns.rs`, `crates/mosaic_rt/src/front/key_names.rs`, `crates/mosaic_tui/src/sys/unix.rs` and the tests of `crates/mosaic_bind`

## Done
- **A program without a display has the same keys and habits on every system**, as its letters and its clock already were. On a Mac, Control+Z typed a `z` into a field there, and lists scrolled as those of Apple do. Eleven programs of the test `library` differed from the interpreter by it.
- **A program in a terminal that takes nothing anymore ends on macOS**, one second after the signal. It stayed until somebody read again, because macOS lets no program end before its terminal has taken all.
- The tests of `mosaic bind` say what is right on macOS: its `zlib.h` has no names for parameters, and functions that this system doesn't have aren't asked for their types.

## How it was tested
On macOS, Apple silicon: `mosaic_bind`, `mosaic_tui` and `mosaic_rt` (without `fronts`, which opens windows) are green. In `mosaic_c`, test `programs`, `library` is green. Still red there, and on Linux too: `apps`, `examples`, both tests of blocks, `functions_of_the_library`.

## Questions
None.

## To go on
Nothing.

## For others
- **The fifth machine, `bind`:** on macOS, `uint64_t` is a `long long`, and `size_t` a `long`. So `mosaic bind` leaves out every function there that writes a length to a `size_t *`: in the test `notes_page_words`. That is a very common shape in C. The wrapper with the header (`foreign_0.c`) could have a variable of the type from the header and copy it, if the declaration said what that type is.
- **`whole`:** in `mosaic_js`, `tests/programs/keys.mos` has `on key(k) if k.is(.insert) => …`, which the parser refuses.
