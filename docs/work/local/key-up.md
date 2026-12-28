# Keys that are let go, and whether anybody is looking

Status: working
Updated: 2026-12-28 11:48 UTC
Paths: `crates/mosaic_scene/src/input`, `crates/mosaic_js`, `crates/mosaic_check/src/problems/keys.rs`, `std/ui/views.mos`, `std/core/test.mos`

[Section 14 of the additions](../../design/additions.md#14-is-anybody-looking-and-keys-that-are-let-go).

## Done

`on key_up` in the scene, the interpreter, the native runtime, C, the terminal and the checker, with `view.hold` and `view.release`. Nothing of it has been compiled yet.
