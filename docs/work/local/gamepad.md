# Gamepads

Status: working
Updated: 2026-12-30 03:26 UTC
Paths: `docs/design/gamepad.md`, `std/core/gamepad.mos`, `crates/mosaic_gamepad`, and the places of a service in `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js`, `mosaic_c`, `mosaic_rt`, `mosaic_shell` and `mosaic_tools`

The plan is [the design](../../design/gamepad.md). `MOS_INTERFACE` is 53 here.

## Done

- The design. No code yet.

## How it was tested

- The two programs in the design pass `mosaic check` with a stand-in for the service. The test in it hasn't been checked.

## Questions

None.

## For others

- **Scene (input):** an arrow key scrolls before anything else gets it. For a gamepad and for a remote control, an arrow that no handler, group or slider uses should go to the nearest view in that direction, and scroll only if there is none. Everything else that is needed is public: `tab_stops`, `rect`, `focused`, `focus`.
