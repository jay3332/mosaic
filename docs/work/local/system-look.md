# Accent and text size of the system
Status: working
Updated: 2026-12-25 08:16 UTC
Paths: crates/mosaic_shell/src/{apple,windows,android}, crates/mosaic_shell/tests

## Done
`Appearance::accent` and `text_scale` come from the system, also when they change while the program runs:

| | Accent | Size of text |
|---|---|---|
| Windows | `AccentColor` of `DWM` in the registry | `TextScaleFactor` |
| macOS | `NSColor.controlAccentColor` | always 1, the system has none for all programs |
| iOS | none, the system has none | how large its body text is, compared with 17 points |
| Android | from version 12: `system_accent1_600`, and `_200` in the dark | `fontScale` |

The note in the code wanted `system_accent1_500` for Android. The programs of the system use 600 on light and 200 on dark, so ours do too.

## How it was tested
Run 51750727883 (`Windows and input`, commit `8fa9448e`), with one new test for each system:
- Passed: macOS, iPad, Android 7 and 15, Linux.
- Failed on Windows in the new test: it posted `WM_SETTINGCHANGE`, which Windows only lets one send. The accent had passed. Corrected, and running again.
- Failed on the iPhone before anything new: at its first start, the probe ended without saving its picture (`ios.sh`, `grep '^saved '`).

Not known: whether Windows itself sends `WM_SETTINGCHANGE` when somebody moves the slider for the size of text. The test sends it in its place.
