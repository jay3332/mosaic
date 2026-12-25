# GNOME and KDE
Status: working
Updated: 2026-12-25 05:57 UTC
Paths: as on the board: `crates/mosaic_shell/src/unix` and the tests for it

`mosaic_shell` now runs in the real GNOME and KDE, with tests that start both without a display. For a merge you need to know:

- **The shared branch already has most of the code.** Newer are the tests for GNOME 50, KWin 6.6 and sway 1.11, the packages in `.github/workflows/shell.yml`, and this report.
- **Two mistakes of `e670bbe8` (keys of layers) are corrected here**, which all systems had in `cbee0959`: `mosaic_shell` didn't compile for Android (a missing `Error` in `src/android/natives.rs`), and the tests of keys on Linux, macOS and Windows didn't know `Key::base`. One expectation in `src/key.rs` contradicted the function next to it: a Thai character on the 0 of the number pad counts as "0", as in every layout without Latin letters.
- **GitHub starts GNOME and KDE now.** `ubuntu-latest` is Ubuntu 26.04 meanwhile, with GNOME 50.1, KWin 6.6.4 and sway 1.11.
- **Outside of the paths** are two changes: the README of the crate, and the documentation of `WindowState::maximized` in `src/event.rs`.
- **`WindowState::maximized` is only true for a window that is maximized**, and no longer for one that is tiled, such as in a half of the screen.
- **Programs for Linux are about 75 kB larger**: 891,760 bytes with everything, 713,536 without accessibility, 620,936 with Wayland alone, 549,896 with X11 alone.
- There are no new dependencies.

## Done

**Tests.** `tests/gnome.rs`, `kde.rs`, `exchange.rs` (clipboard, dragging, links) and `writing.rs` (input methods, layouts) start `gnome-shell` or `kwin_wayland`, with message buses, settings and folders of their own. `tests/support/desk.py` plays the user and takes the pictures. `tests/rare.rs` has a Wayland server of our own, for what real ones do rarely: a seat goes away, a window gets no space, a key comes late, a copy is refused. With `MOSAIC_ALL_TESTS=1` a test that would be skipped fails.

**Windows and title bars**

- The first picture in KDE was slanted when its width wasn't a multiple of 64. KWin before Plasma 6.2 doesn't look at the length of rows.
- Our title bar in GNOME has the user's buttons in their order, and does what the user has set for a double, middle and right click. Halves of the screen keep one edge to drag.
- Sizes are whole pixels at fractional scales, so pictures are exact. A window begins no larger than its display. It is exact after its display was off, and while it lies on two.
- Two things ended the program: limits that contradict each other, and a tiled window lower than its title bar. Now the smallest size counts when it is larger than the largest.
- Pointers have the theme and the size of the desktop. A theme that inherits from itself ended the program, and is no longer used.

**Preferences and dialogs**

- Without a portal, or when it says nothing for two seconds, preferences come from `gsettings` in GNOME and `kdeglobals` in KDE, also while the program runs.
- Signals are only believed when the portal itself has sent them. Before, any program on the message bus, also one in a Flatpak, could end a dialog with files of its choice, or change light to dark. Answers to our calls can still be forged, but not out of a Flatpak: see *For the next engineer*.
- Dialogs end when the portal ends or is replaced, and when our program ends. A portal that hangs is given up after 25 s. KDE gets `kdialog` before `zenity`.
- A zero byte in a title or a text closed the connection to the message bus.

**Clipboard, dragging, typing, screen readers**

- What was copied in the last moment stays. The program waits half a second for that, and at most two while somebody reads.
- Pasting takes what is on the clipboard. Before, it was our own text even when the server had refused it.
- Links that are dropped arrive as text. A program in a Flatpak gets files through the portal.
- The caret in compositions is right in GNOME, and fcitx shows a composition at the caret in programs of X11.
- Keys no longer repeat because their release was late, or in the next window. When a device goes, what was pressed ends. When a seat goes, the next one is used.
- Places for screen readers count from the corner of the window with its title bar, in units of the desktop.
- Links that are opened with the keyboard raise the browser in GNOME.

**The end.** When the X server ends, `run` returns an error. Before, libX11 ended the process.

## How it was tested

On Ubuntu 24.04 in a container with 4 cores and no graphics card, with the shared branch of 2026-12-25, while others compiled (load 16 to 30).

| | |
| --- | --- |
| `cargo fmt -p mosaic_shell --check`, `cargo clippy -p mosaic_shell --all-targets --no-deps -- -D warnings` | Clean. Clippy also with six other sets of features, and for Linux on arm64, riscv64, 32-bit x86 and musl, FreeBSD, Windows, macOS and Android |
| `MOSAIC_ALL_TESTS=1 cargo test -p mosaic_shell`, three times, the last on `d4a8a027`, with GNOME 46.0 and KWin 5.27.11 from Ubuntu | All pass, and none is skipped: 81 in the library, access 3, android 2, desktop 14, exchange 6, gnome 13, kde 7, rare 14, wayland 15, writing 3, x11 10, documentation 2. It takes 8 minutes here |
| access, exchange, gnome, kde and writing with GNOME 50.6 and KWin 6.6.6 from NixOS | 30 pass, 1 is skipped (KWin 6.6 as a window in sway can't turn off a display), and **1 fails**: `text_is_copied_in_kde`. It needs a clipboard manager, and the only one here is the klipper of Plasma 5. In KWin 6.6 that doesn't keep the text of `wl-copy` either, which it does in 5.27. The part of the test without klipper passes. This ran on `6b31e90e`, and `mosaic_shell` is the same since |
| `cargo test -p mosaic_shell --test desktop -- --ignored`: the portal that hangs, which takes 25 s | Passes |
| wayland, desktop and x11 with the variables of a dark KDE around them | All pass. Before, three failed |
| `pictures_are_exact_at_every_scale` in GNOME, two at a time, 16 runs | All pass. Before, about 1 of 16 failed, so 16 runs alone prove little. The log of a failure showed the reason: the test looked for the window while it still moved |
| `cargo test -p mosaic_rt --features test-host` | 48 pass and **1 fails**: `todo`, on the shared branch, not because of this work: see *For others* |
| The first three tests of gnome and kde with GNOME 47.2, 48.2, 49.4, 51.1 and KWin 6.5.6 | They passed before the last corrections, and haven't run since |
| `cargo test -p mosaic_shell --features gpu --test gpu`, with Mesa's software | **8 pass and 2 fail**, as on the shared branch before this work: see *For others* |

Without a test:

- A real `xdg-desktop-portal` that is replaced, or whose signals somebody else sends. A portal of the tests plays that.
- Phoc and Wayfire. Our own server plays what Phoc announces.
- Fewer instructions for the shadow: 16.6 million instead of 23.2 for a program that shows one window and ends (`valgrind --tool=callgrind`, in weston). The pictures are the same.

Nobody has tried real displays, a graphics card, KWin 6.7 and later, Plasma's panel, fingers, pens and trackpads of real devices, locking, sleep, or a strict Snap. The README has the whole list.

## Questions

None. The two of before (accent color and text size; selection, sleep, types on the clipboard, notifications) are answered with yes, for programs that ask for them. They come on `local/desktops-2`, so that this branch can be merged before. A program that doesn't use them pays nothing: no code, no connection, no thread, and nobody is asked for a permission.

## For others

1. **`.github/workflows/shell.yml`**: `MOSAIC_ALL_TESTS: 1` in the environment of its `cargo test` would show a missing package. It isn't set, because KWin 6 takes no pictures without a graphics device, and those tests say `skipped`. When the run is green, the second sentence of "What was tested where" in the crate's README can go.
2. `crates/mosaic_shell/src/options.rs`: the documentation could say that the smallest size counts when it is larger than the largest. It is so in Wayland. X11 leaves it to the window manager.
3. `crates/mosaic_shell/tests/gpu.rs`: `windows_change_when_it_is_ready`, on X11 and in sway, fails on a machine without `/dev/dri`, because `Choice::Best` doesn't look for a driver then. It could say `skipped`.
4. `crates/mosaic_rt/tests/programs.rs`: `todo` fails each time since `c4bad279` of the shared branch or a little before, in line 226 of what it prints: the field "Edit item" is `focused` now, and `tests/expected/todo.txt` doesn't say so. It passed on `6b31e90e`. Probably that comes from the newer rules for `autofocus`, and then the file has to be written again with `MOSAIC_ACCEPT=1`. Whoever made these rules should decide that.
5. `App::title`: an example that cuts long titles would help. The bar gives the program the free width, and cuts what is longer without dots.

## For the next engineer

Decisions:

- Answers to our own calls aren't compared with the sender. The bus delivers forged ones, and the numbers of calls are easy to guess. But `xdg-dbus-proxy` 0.1.5, through which programs in a Flatpak talk, lets only their signals through, not answers that nobody has asked for (tried with both). Programs outside of a sandbox can change the user's files anyway. If that should count, too, the sender has to be compared for each service that we call, and not only for the portal.
- Each copy has one more type, `application/x-mosaic-copy-…`. By that the program knows its own text again.
- `gsettings` is started once for each of four groups. One call for everything prints 900 lines and takes as long, 50 to 70 ms on a thread.
- We check themes of pointers ourselves, because libwayland-cursor before 1.23, which Ubuntu 24.04 has, follows a circle until the stack is full.

Limits of ours:

- In Hyprland, `set_size` does nothing for a floating window, because Hyprland calls it tiled at all four edges. A window that is really tiled in sway looks the same.
- Pointers that move show only their first picture where the server doesn't draw them (GNOME before 48, KWin before 6).
- Our own title bar in KDE (`MOSAIC_TITLE_BAR=own`) doesn't read the order of KDE's buttons.
- Without a `.desktop` file, windows have no picture of their own in KDE under Wayland. `xdg_toplevel_icon_v1` would give them one from KWin 6.3 on.
- In GNOME without a portal, a dark desktop can show a light title bar for some milliseconds, until `gsettings` has answered.
- A strict Snap isn't taken for a sandbox, so files that are dropped may have paths that it can't open. `SNAP` is also set in Snaps without a sandbox, and there is no snapd here to try it.
- In X11, places for screen readers are in pixels, so GNOME's magnifier would look at a wrong place with a scale of 2. That comes from its code, not from a try.
- Nothing connects again when the display server ends.

Not ours, compared with other programs or read in their source:

- Programs of X11 are blurred at fractional scales in GNOME 46, and don't hear that the pointer leaves for a window of Wayland.
- A half of the screen in GNOME 50 that becomes a normal window stays in the corner. GTK 4 does the same.
- KWin 5.27 is up to one pixel off when the display has no whole number of logical pixels, such as 1920 at 1.75.
- KWin gives the clipboard only to the X11 window that is active. Klipper 5.27 ended by itself several times when it read 1.7 MB while the next copy came.
- In GNOME, files and text from a Qt program of X11 arrive empty, in GTK windows, too.
- kdialog 5.27 doesn't take the folder that it shows, and KDE's portal 5.27 doesn't look at the folder for opening files.
- Orca says nothing for single keys in GNOME 46, which doesn't tell it about keys of Wayland programs.

Seen, and not understood:

- Once, while an edge was dragged, a screenshot of Mutter had the new picture stretched to the old size.
- Twice, letters came uncomposed in KDE: once after the focus had changed quickly, once right after `fcitx5-remote -r`. More than 100 syllables afterwards were right.
- Once, GNOME 48 didn't start within 20 s. A start has a minute now.

The tests:

- KWin 6 takes no pictures without a graphics device. KWin 6.4 to 6.7 run as a window in sway instead, and others say `skipped`.
- Wheels can't be played in KWin, and the end of a movement on a trackpad can't in GNOME.

## To go on

The work is finished. What remains is the run on GitHub with GNOME 50 and KWin 6.6 (`gh api -X POST repos/jay3332/mosaic/actions/workflows/shell.yml/dispatches -f ref=local/desktops`): 51725551467 is the first one. `local/desktops-2` goes on from this branch.
