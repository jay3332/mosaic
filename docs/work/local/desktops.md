# GNOME and KDE
Status: working
Updated: 2026-12-24 22:04 UTC
Paths: as on the board: `crates/mosaic_shell/src/unix` and the tests for it

## Done

- **Tests in the real GNOME and KDE**: `tests/gnome.rs` and `tests/kde.rs`, with what they share in `tests/support/desk.rs`. Each starts `gnome-shell` or `kwin_wayland` without a display and without systemd, with message buses, settings and folders of its own. `tests/support/desk.py` plays the user (pointer, buttons, wheel, trackpad, keys, fingers), sets the scales of displays and takes pictures with every pixel. The crate has no new dependencies. Where programs are missing, the tests say `skipped`.
- Three tests in each: a window opens, hears a pointer, a click, a key and a finger, and closes with the button in its title bar; pictures are exact at 1, 1.25, 1.5 and 2, for a window that is open while the scale changes and for new ones, and the pointer is where it should be; a window is dragged by its title bar to a display with another scale and is exact there.
- **Corrected: the first picture of a window in KDE was slanted** when its width wasn't a multiple of 64 pixels, until something in it was painted again. KWin before Plasma 6.2 doesn't look at the length of rows when it reads the first picture. Rows have no space at their end any more (`wayland/buffer.rs`).
- **Corrected: the test of input methods in sway**, which failed once in a run of everything. It spoke about the old text before the program had told the new one. The program was right.
- README: packages, variables, what was tested where, what still needs a person.

## How it was tested

On Ubuntu 24.04 in a container with 4 cores, without a graphics card, while other work ran.

| | |
| --- | --- |
| `cargo test -p mosaic_shell` | 66 in the library, access 1, android 2, desktop 6, gnome 3, kde 3, wayland 10, x11 8, documentation 2: all pass. gpu, macos and windows have none here |
| GNOME 46.0, 47.2, 48.2, 49.4, 50.6, 51.1 | All 3 pass. 46 is Ubuntu's, the others come from NixOS |
| KWin 5.27.11, 6.5.6, 6.6.6 | All 3 pass. 5.27 is Ubuntu's |
| KWin 6.2, 6.3, 6.8 | Skipped, see below |
| A fresh Ubuntu folder with only the packages for GNOME and KDE from the README's list | All 6 pass |

One start of GNOME 48 never said that it was ready within 20 seconds. It didn't happen again in 45 starts, and nobody has seen why. A start now has a minute, and a test shows the last lines of the log when that isn't enough.

## What we know about each area

Tried by hand means: seen once in GNOME 46 and KWin 5.27, not in a test yet.

**Windows, title bars, sizes, scales, displays, appearance**

- Title bars: GNOME shows ours, 36 high, KDE its own. The close button works in both. Nobody has tried yet: minimize, maximize, double click, the menu of the right button, tiling at the edges, full screen, resizing at the edges, smallest and largest sizes, dragging a maximized window away.
- KDE shows a general symbol in the title bar, because there is no `.desktop` file for the probe.
- When the last mouse is unplugged, the program never hears `Leave`: `release_devices` in `wayland/input.rs` forgets where the pointer was without saying so, and what is under it stays highlighted. Read in the code, and seen once in GNOME.
- In KWin 6.5 and 6.6 a window of 480x320 becomes 480x319 when the scale changes to 1.25, because KWin asks for it. There it paints our 399 rows into 398 when it has no graphics device. Whether it does that with one is unknown.
- With displays of 1 and 1.5, the first guess of the scale is 2. The right one arrives before the first picture, so nobody sees it.
- Mutter only offers scales that give whole sizes of at least 800x480.
- Light and dark, high contrast and less motion arrive in GNOME while a window is open, and light and dark in KDE (`plasma-apply-colorscheme BreezeDark`). By hand.
- X11 programs run in GNOME, by hand: a window opens and hears keys. They need `DISPLAY` and `XAUTHORITY` from Mutter: the number is in `gnome-shell.log`, the file is `.mutter-Xwaylandauth.*` in the test's folder. KWin needs `--xwayland`. Fractional scales there: not tried.

**Clipboard, dragging, input methods, portals, notifications, screen reader, sleep**

- ibus works in GNOME (`m17n:vi:telex`: two times "a" becomes "â"). **The caret disappears there when the composition isn't ASCII**: Mutter 46 sends `preedit_string("â", 2, 1)`, the end is in the middle of the letter, and `wayland/text.rs` then says that there is no caret. Using the place of the valid number would help.
- fcitx5 works in KWin with `--inputmethod /usr/bin/fcitx5`, with the same input method out of `fcitx5-m17n`.
- File dialogs through the real portals open in both, and Escape gives an empty answer. The portal needs `XDG_SESSION_TYPE=wayland`, which the harness sets, and for GNOME a file `config/xdg-desktop-portal/gnome-portals.conf` with `[preferred]` and `default=gnome;gtk;`. Start the backend first, then `xdg-desktop-portal`. Choosing a file, saving and folders: not tried.
- After a dialog was closed with Escape, the window hears that Escape is released, though it never heard that it was pressed.
- Clipboard, dragging and the screen reader: not tried in GNOME or KDE. In sway and on X11 they have tests.
- Notifications and sleep: the crate has nothing for either. See question 1.

**The harness**

- GNOME gives screenshots only to a few programs, so the script takes the name of the one that does it for the key.
- Wheels can't be played in KWin: it always says that a trackpad scrolls. The end of a movement on the trackpad can't be played in GNOME.
- KWin 6 takes no pictures without a graphics device, and 6.8.4 crashes when it is asked (`CaptureScreen` of its screenshot interface). So KWin 6.4 to 6.7 run as a window in sway, which takes them. Before 6.4 KWin has no fractional scales there, and 6.8 doesn't paint there without a graphics device. With one, those versions should run as 5.27 does, which nobody has tried.
- Plasma's panel and desktop never ran. `plasma-workspace` is installed here, but not tried.

## Questions

1. The board names notifications and sleep. Should the crate get notifications (through the portal, or `org.freedesktop.Notifications`), and tell programs when a computer sleeps and wakes (`PrepareForSleep` of logind)? Both would be new in its interface on all systems. Until there is an answer, nothing is built, and only what happens to windows is looked at.

## For others

- `.github/workflows/shell.yml`: the last line of the README's package list has to be added to the `apt-get install` there, or the new tests say `skipped`: `gnome-shell pipewire gir1.2-gdkpixbuf-2.0 kwin-wayland kwin-wayland-backend-virtual breeze`. It takes about a minute and a half. The file isn't in the paths of this task, so it is unchanged.
