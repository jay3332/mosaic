# Taps that are felt

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 03:27 UTC
Paths: std/core/haptics.mos, crates/mosaic_shell/src/{android,apple}, crates/mosaic_rt/src/front/mod.rs, crates/mosaic_js/runtime/src/service.js, docs/design/haptics.md

The service `haptics` in `std.haptics`, with `tap(.selection)`, `.impact`, `.success`, `.warning` and `.error`. The design is in [haptics.md](../../design/haptics.md).

## Done

- iOS, Android without a permission, macOS, pages with `navigator.vibrate`, and components inside of other programs, which hear `"tap"`. Windows, Linux, terminals and chips do nothing.
- A program can't ask whether there is something to feel: browsers on computers have the function and no motor, and Android doesn't say that a person has switched it off. The documentation says that a tap is never the only sign of something.
- `TestHaptics` in `std.test`, whose `taps` lists what was wanted.
- Specification, guide, and what agents read. `MOS_INTERFACE` is 50.

## How it was tested

Nothing is compiled yet. The service was tried as a copy in a finished command, with a function in place of the one of the system: the three tests of `felt.mos` and the one of the guide.

## Not confirmed

- That a tap is felt on any device.

## Questions

**Should controls of the library tap by themselves on phones?** Decided and built on `local/taps`: see [taps.md](taps.md). This was the proposal:

- `PullToRefresh`: `.impact` when the finger has pulled far enough, so that letting go loads again. Here the finger covers what the screen says, so it helps most.
- `Switch`: `.selection` when a finger changes it. iPhones do it for their own.
- Something carried with a finger: `.impact` when it comes loose, `.selection` for each new place.
- `Slider` with steps: `.selection` for each step, and `.impact` at both ends.
- Not `Button`, `Checkbox`, `Tabs` or the fields of a `Picker`: the systems don't do it there either.

All only for a finger, and not for a mouse, a key or a screen reader. Each program with one of these would then have the code: on pages about a line. A setting of the `app` could switch it off, but the person has one already.

## For others

- `extern` stays the way to patterns of one's own.
