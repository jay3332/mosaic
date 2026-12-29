# The target `device`

Status: working
Updated: 2026-12-29 16:49 UTC
Paths: `crates/mosaic_c/device/`, `crates/mosaic_c/src/target.rs`, `crates/mosaic_c/src/views/app.rs`

Step 2 of "Microcontrollers" in [reach.md](../../design/reach.md).

## Done

- `device/computer/board.c` plays a board on a computer. It takes the size of the display and steps: touches, time that passes, pictures, and a
  list of all views with their places. The rest is the same C as on a chip.
- Its pictures of `counter` and `settings` are the same, pixel for pixel, as the 11 that QEMU gives for a Cortex-M4F and as code for a Cortex-M0+.
- The compiler knows the system `device`. A program for it has `mcu_run(width, height)` instead of `main`.
- The heap, `memset`, `memcpy` and `abort` of the runtime are only there with `MCU_ALONE`, because the projects of most boards have their own.
