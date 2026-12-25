# Accent and text size of the system
Status: ready
Updated: 2026-12-25 08:53 UTC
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
Run 51756176547 (`Windows and input`, commit `d093ed64`, with the shared branch as of `8d041192`) passed: Windows, macOS, iPhone, iPad, Android 7 and 15, Linux, with one new test for each system. In an earlier run, the iPhone's probe ended at its first start without saving its picture, before anything new; it hasn't happened again.

Not known: whether Windows itself sends `WM_SETTINGCHANGE` when somebody moves the slider for the size of text. The test sends it in its place.
