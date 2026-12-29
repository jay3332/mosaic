# `drawing_board` in the web build and in the prover
Status: working
Updated: 2026-12-29 23:24 UTC
Paths: `crates/mosaic_js/src/css/when.rs`, `crates/mosaic_js/tests`, `crates/mosaic_prove`

1. `mosaic build examples/ports/drawing_board --target web --develop` takes about 100 s, nearly all of it in the search for conditions that hold together (`meet`). The output has to stay the same.
2. The prover needs 8.6 s of processor time for `PointerMenu` here and 22.7 s on GitHub, where 20 s is the limit of `tests/library.rs`. The answers have to stay the same.
