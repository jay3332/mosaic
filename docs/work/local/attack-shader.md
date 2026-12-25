# Mistakes in shaders and in lists on the graphics card
Status: working
Updated: 2026-12-25 15:40 UTC
Paths: crates/mosaic_shader, crates/mosaic_compute, and one helper in crates/mosaic_ir/src/intrinsics.rs

Somebody has read all of `mosaic_shader` and `mosaic_compute` and reported 28 findings. This branch tries to refute each of them, shows those that are true with a test, and corrects them, serious ones first.

## Done

Nothing is corrected yet. All 28 places have been read. The tests are being written.

Corrected already on other branches, so not here:

| What | Where |
| --- | --- |
| WebGL never asked for errors after writing a list, and kept a buffer for stops that it hadn't got | `local/nvidia`, `local/vulkan` |
| Rounds of known inner loops weren't counted, and counting them could overflow | `local/nvidia-rounds` |
| A list written for another card was only right for 100 ms | the shared branch |

## How it was tested

Nothing has been run yet.

## Questions

None.

## For others

Nothing yet.
