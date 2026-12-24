# GNOME and KDE
Status: working
Updated: 2026-12-24 20:27 UTC
Paths: as on the board: `crates/mosaic_shell/src/unix` and the tests for it

## Done

Begun. Mutter 46.2 and KWin 5.27.11 from Ubuntu 24.04 come first, without a display (`mutter --headless --virtual-monitor`, `kwin_wayland --virtual`), then the shells around them and newer versions from NixOS, as far as they run here.

The plan: a harness that starts each compositor with displays of a given size and scale, takes pictures and plays the user; then the list of the README, one after the other: title bars, sizes and fractional scales, two displays with different scales, clipboard and dragging, input methods (ibus, fcitx5), light and dark, dialogs through the portal, notifications, the screen reader, sleep.

## How it was tested
## Questions
## For others
