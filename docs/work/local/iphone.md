# What a test on iPhone and iPad found

Status: working
Updated: 2026-12-30 02:54 UTC
Paths: crates/mosaic_shell/src/apple/ios, crates/mosaic_scene/src/access, the setting `text_scale` of an `app` in all crates that know settings, examples/pomodoro.mos

The report of the test is [ios-simulator-2026-12-29.md](../findings/ios-simulator-2026-12-29.md). Each finding is looked up in the code before anything is changed.

## Plan

1. The size of text that the user has chosen: the setting `text_scale` of [asks-the-system.md](../../design/asks-the-system.md), `MOS_INTERFACE` 48.
2. What VoiceOver gets.
3. A text field that UIKit knows to be edited.
4. The blank first picture on an iPad.
5. `pomodoro` in landscape.
6. Touch targets, a drag that begins on a field, a highlight that stays: only as a design if `input` has to change.
7. `simctl launch` right after `install`.
