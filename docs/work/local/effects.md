# Effects: `pixel` in the program, the scene, the interpreter and both painters
Status: working
Updated: 2026-12-25 03:10 UTC
Paths: `mosaic_ir` (views), `mosaic_check/src/shaders.rs` and its cases, `mosaic_scene` (painting), `mosaic_interp` (frames, drawing), `mosaic_paint`, `mosaic_gpu`, chapter 11, `gpu.md`, an example

## Done
- **The program**: `Component::pixel` beside `CompKind::Draw`, with the function and whether it sees what is behind. `mono` and `opt` keep it, the validator knows its type, and the printer shows it.
- **Helpers**: functions of modules, types and drawings may take a parameter `behind: Layer`. Nothing else may have or keep it.

## How it was tested
- `mosaic_ir`: all pass.

## Questions
None yet.

## For others
- `layer.at` wasn't classified in `mosaic_ir/src/intrinsics.rs`, so the test `covers_the_standard_library` failed. It is pure.
