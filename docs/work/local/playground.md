# Playground
Status: working
Updated: 2026-12-24 20:27 UTC
Paths: as on the board: new crate `crates/mosaic_play`, new folder `playground/`

## Done

Begun. All of `mosaic_base`, `mosaic_syntax`, `mosaic_ir`, `mosaic_solver` and `mosaic_check` compile for `wasm32-unknown-unknown` as they are. `mosaic_js` doesn't compile on the commit that this branch starts from (`9a7e840`), on Linux neither: `look` is missing in `src/css/finish.rs`, which is probably in the middle of something. The checker starts threads, which can't work there, and that is looked at first.

## How it was tested
## Questions
## For others
