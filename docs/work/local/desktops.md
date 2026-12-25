# GNOME and KDE
Status: working
Updated: 2026-12-25 02:09 UTC
Paths: as on the board: `crates/mosaic_shell/src/unix` and the tests for it

## Done

- **Tests in the real GNOME and KDE**: `tests/gnome.rs` and `tests/kde.rs`, with what they share in `tests/support/desk.rs`. Each starts `gnome-shell` or `kwin_wayland` without a display and without systemd, with message buses, settings and folders of its own. `tests/support/desk.py` plays the user (pointer, buttons, wheel, trackpad, keys, fingers), sets the scales of displays and takes pictures with every pixel. The crate has no new dependencies. Where programs are missing, the tests say `skipped`.
- Three tests in each: a window opens, hears a pointer, a click, a key and a finger, and closes with the button in its title bar; pictures are exact at 1, 1.25, 1.5 and 2, for a window that is open while the scale changes and for new ones, and the pointer is where it should be; a window is dragged by its title bar to a display with another scale and is exact there.
- **Corrected: the first picture of a window in KDE was slanted** when its width wasn't a multiple of 64 pixels, until something in it was painted again. KWin before Plasma 6.2 doesn't look at the length of rows when it reads the first picture. Rows have no space at their end any more (`wayland/buffer.rs`).
- **Corrected: the test of input methods in sway**, which failed once in a run of everything. It spoke about the old text before the program had told the new one. The program was right.
- **Tests for data and services in GNOME and KDE**: `tests/exchange.rs` (clipboard, Klipper, files, links and text dragged from GTK windows) and `tests/writing.rs` (ibus, fcitx5, dead keys, layouts, repeated keys), and for GNOME and KDE in `tests/access.rs`.
- **Corrected in the clipboard**: what is copied in the moment in which the program ends was lost. It now waits up to half a second until a clipboard manager has it. Names of text in capitals are understood.
- **Corrected in dragging**: links that are dropped arrive as text, before nothing came. A program in a Flatpak gets files through the portal (`application/vnd.portal.filetransfer`). In GNOME a drag no longer fails when the window before answers late.
- **Corrected in typing**: the caret in compositions in GNOME, which counts it wrongly beyond ASCII. Keys no longer repeat because their release was only late. In programs of X11, fcitx shows the composition at the caret now, and not below the window.
- **Corrected in dialogs**: they end with an empty answer when the portal ends, close when our program ends (zenity, kdialog), and don't wait forever for a portal that hangs. KDE gets kdialog before zenity. Programs we start no longer inherit the token for the focus that was ours.
- **Corrected: X11 ended the whole process** with a message of libX11 when the server was stopped. `run` now returns the error.
- **Corrected for screen readers**: places are counted as the desktop does, from the corner of the window with our title bar and not in pixels of the display. Before, GNOME's magnifier looked at the wrong place at every scale but 1, and 36 too high at 1. The caret after the last letter has a place, too.
- README: packages, variables, what was tested where, what still needs a person.

Windows, title bars, sizes, scales, displays and preferences, each with a test unless it says otherwise:

- **The title bar in GNOME follows the user**: which buttons and in which order (`button-layout`), what a double click, a middle and a right click do, and how fast a double click is. Halves of the screen keep their free edge to drag, and maximized windows have neither edges nor shadow. The menu opens where the click was. It was one pixel short at its right end at some fractional scales.
- **Preferences without a portal**: `gsettings` in GNOME, `kdeglobals` in KDE, also while the program runs (`src/unix/settings.rs`).
- **Pointers** have the theme and the size of the desktop at each scale, and change while the program runs. KDE's variables win over its files, as in other programs.
- **Sizes at fractional scales are whole pixels**: a window of 481x321 at 1.5 would have half pixels, and the server then stretches or squeezes its picture by one. Now it becomes a size near that, unless it isn't resizable. With this the picture is exact at every place.
- **First size**: a window that is larger than the display begins as large as fits (`configure_bounds`).
- **Displays**: a window is exact after its display was turned off and on, after the only display was unplugged and another one came (sway), and in the half with its own scale while it lies on two.
- **Devices**: when the mouse is unplugged the window hears `Leave`, and before it `Cancel` if a button was held. Keys and fingers end, too. Without a keyboard, the window that the desktop shows as active has the focus. Releases of keys whose press went elsewhere are dropped.
- **Links that are opened with the keyboard raise the browser in GNOME.** Mutter forgets a key when the next one is released, and then only says that the browser is ready. We name the moment in which the window got the keyboard instead, which it accepts.

## How it was tested

On Ubuntu 24.04 in a container with 4 cores, without a graphics card, while other work ran.

| | |
| --- | --- |
| `cargo test -p mosaic_shell`, with the shared branch of 2026-12-25 | 76 in the library, access 3, android 2, desktop 8, exchange 6, gnome 13, kde 7, wayland 13, writing 3, x11 9, documentation 2: all pass, with GNOME 46.0 and KWin 5.27.11 from Ubuntu. macos and windows have none here, gpu only with its feature |
| `cargo test -p mosaic_shell --features gpu --test gpu`, with Mesa's software | 8 pass, 2 fail, on the shared branch, too: see *For others* |
| The same access, exchange, gnome, kde and writing with GNOME 50.6 and KWin 6.6.6 from NixOS | All pass but one: `text_is_copied_in_kde` needs a clipboard manager that fits to the desktop, and the klipper of Plasma 5 keeps nothing in KWin 6.6. Without that part it passes. In KWin 6.6 turning off a display is skipped |
| The first three tests of gnome and kde with GNOME 47.2, 48.2, 49.4, 51.1 and KWin 6.5.6 | All pass. The newer tests have not run there |
| KWin 6.2, 6.3, 6.8 | Skipped, see below |
| A fresh Ubuntu folder with only the packages for GNOME and KDE from the README's list | All 6 pass |

Two tests failed once each in the last runs, and both were wrong, not the program: `preferences_come_without_a_portal` changed settings before the service that keeps them was there, and `programs_of_x11_work_too` waited for a line that the probe only writes for its first frames. Both are corrected.

One start of GNOME 48 never said that it was ready within 20 seconds. It didn't happen again in 45 starts, and nobody has seen why. A start now has a minute, and a test shows the last lines of the log when that isn't enough.

## What we know about each area

Tried by hand means: seen once in GNOME 46 and KWin 5.27, not in a test yet.

**Windows, title bars, sizes, scales, displays, appearance**

Everything in the task's list was tried in GNOME 46 and KWin 5.27, most of it again by the tests in GNOME 50 and KWin 6.6. Not our faults, compared with other programs or read in their source:

- Programs of X11 at a fractional scale in GNOME 46 are stretched by the shell, title bar and all, so they are blurred. In KDE they are exact, when its settings give them the pixels of the display (`[Xwayland] Scale` and `Xft.dpi`).
- Xwayland doesn't tell programs of X11 that the pointer leaves for the desktop or a window of Wayland. `xev` doesn't hear it either. What is under the pointer stays highlighted until it moves over a window of X11 again.
- When a half of the screen in GNOME 50 becomes a normal window again, it stays in the corner. A window with GTK 4 does, too.
- KWin 5.27 is up to one pixel off when the display has no whole number of logical pixels, such as 1920 at 1.75. GNOME's 1.75 there is 1.7518, but it says 1.75.
- KWin refuses to turn off all displays. `set_size` does nothing while a window is maximized, as on Windows.
- GNOME says where the pointer is in a window that changed below it only when it moves.
- Headless Mutter and virtual KWin ask for 400 to 800 pictures in a second while a window animates. A program with GTK 4 gets the same.
- Seen once: while an edge was dragged, a screenshot of Mutter had the new picture stretched to the old size, our title bar, too.

What a person would notice, and nobody has done:

- Pointers that move, such as the one for waiting, show only their first picture where the server doesn't draw them itself (GNOME before 48, KWin before 6).
- Our own title bar in KDE (`MOSAIC_TITLE_BAR=own`) doesn't read the order of KDE's buttons. It has the usual one.
- Windows have no picture of their own in KDE's title bar and task list under Wayland. `xdg_toplevel_icon_v1` would give them one from KWin 6.3 on. Programs with a `.desktop` file have theirs.
- In GNOME without a portal, `gsettings` answers a moment after the first picture. A dark desktop can show a light title bar for some milliseconds.

**Clipboard, dragging, input methods, portals, notifications, screen reader, sleep**

What has a test is in `tests/exchange.rs`, `writing.rs`, `access.rs`, `desktop.rs`, `wayland.rs` and `x11.rs`. The rest was tried by hand in GNOME 46 and KWin 5.27.

*Clipboard.* Right in both directions with wl-clipboard, xclip, GTK 3 and 4, Qt 5, and with GTK and Qt programs of X11, also 4 MB.

- KWin gives the clipboard of X11 programs only to and from the X11 window that is active. xclip without a window gets nothing there. That is KWin's rule.
- Klipper 5.27 ended by itself several times when it read 1.7 MB while the next copy came. Our program had done nothing wrong.
- Somebody who doesn't answer costs 5 s, then the answer is empty. Everything else goes on meanwhile. Somebody who ends in the middle of a text can't be told from the end of the text.

*Dragging.* Files, links and text from GTK 3, GTK 4 and Qt, also leaving, Escape, and dropping elsewhere.

- In GNOME a file or a text from a Qt program that runs in X11 arrives empty. A GTK window of Wayland gets nothing from it either, so it isn't ours.
- In GNOME, Escape doesn't end a drag that began in a GTK 3 program of X11. In KDE it does. A GTK window as the target wasn't tried.
- Mutter takes the answer of the window that was left before for that of the new one when it comes late. So we answer again whenever the pointer moves.

*Input methods.* GNOME: libpinyin, kkc, m17n and the test's own engine. KDE: pinyin and anthy of fcitx5. The list of candidates was at the right place at 1, 1.25, 1.5 and 2.

- Mozc stayed in its mode for Latin letters in GNOME, and nobody looked for the reason.
- Twice letters came uncomposed in KDE: once "wo" after the focus had changed quickly, once right after `fcitx5-remote -r`. More than 100 syllables afterwards were right, so it could not be looked at.
- X11 programs in GNOME compose with ibus, too (`XMODIFIERS=@im=ibus`), tried with m17n. So do X11 programs in KDE with fcitx5 (`XMODIFIERS=@im=fcitx`), tried with anthy.

*Dialogs.* The real back ends of GNOME and KDE: opening one and several, a folder, saving, filters, a parent, Escape. The real kdialog: several, a folder, saving, Escape. The real zenity: a folder, Escape.

- The one of KDE 5.27 doesn't look at the folder for opening files, only for saving.
- kdialog 5.27 doesn't take the folder that it shows: "Open" does nothing until a name is typed. It does so without us, too.
- zenity shows the folder to start in from outside, selected in the folder above.
- A portal that hangs for 25 s is given up, and zenity or kdialog asks instead. By hand, because a test would take that long. zenity asks the same portal for its settings, so it needs its own time then.

*Screen reader.* Orca 46 reads our windows in GNOME. Its log says "Probe frame", "Press me push button", "Text entry h", "2 letters" for a text that speaks for itself. It says nothing for single keys, because GNOME 46 doesn't tell it about keys of Wayland programs. GNOME's magnifier follows the focus and the caret exactly at 1.5. In KDE it says the same. Nobody has heard it, because there is no sound here. In X11 places are still counted in pixels of the display. GNOME's magnifier multiplies them there with the scale of the desktop, so with 2 it would look at a wrong place. That comes from its code, not from a try.

*Sleep, locking, logging out.*

- When the display server ends, `run` returns an error in Wayland and in X11, tested with sway and Xvfb, and by hand with KWin. Nothing connects again, though KWin 6 can start again below Qt programs.
- When the message bus ends, everything else goes on and the program doesn't wake up for it.
- Times come from `CLOCK_MONOTONIC`, which stands still during sleep, as in GTK and Qt: a timer of ten minutes counts only the minutes awake. Read in the code: a container can't sleep.
- Locking wasn't tried: GNOME's lock needs its login manager. A window that can't be seen gets no frames, which has a test.

*Notifications, badges, the primary selection, pictures on the clipboard, starting a drag*: the crate has none of them. See question 1.

**The harness**

- GNOME gives screenshots only to a few programs, so the script takes the name of the one that does it for the key.
- Wheels can't be played in KWin: it always says that a trackpad scrolls. The end of a movement on the trackpad can't be played in GNOME.
- KWin 6 takes no pictures without a graphics device, and 6.8.4 crashes when it is asked (`CaptureScreen` of its screenshot interface). So KWin 6.4 to 6.7 run as a window in sway, which takes them. Before 6.4 KWin has no fractional scales there, and 6.8 doesn't paint there without a graphics device. With one, those versions should run as 5.27 does, which nobody has tried.
- Plasma's panel and desktop never ran. `plasma-workspace` is installed here, but not tried.

## Questions

1. The board names notifications and sleep. The crate has neither, and both would be new in its interface on all systems, so nothing is built. This is what an interface could be, the first ones first:
   - `Backend::write_clipboard` and `read_clipboard` with a list of `(type, bytes)` besides text, for pictures and files.
   - The primary selection: `write_selection(text)` when text is selected, and an event for a click with the middle button that brings its text. Users of Linux expect it from text fields, and other systems do nothing.
   - `start_drag(window, content, picture)`, with an event that says how it ended.
   - `notify(id, title, text, actions)` and `Notice::Notification(id, action)`, through `org.freedesktop.portal.Notification`, else `org.freedesktop.Notifications`. A badge is only possible for docks that know `com.canonical.Unity.LauncherEntry`.
   - `Notice::Sleep` and `Notice::Wake` from `PrepareForSleep` of logind, and `Notice::Ending` from the session manager, so that a program can save.
2. **Accent color and text size** aren't in `Appearance`, so programs can't follow them. The portal has both (`accent-color` in `org.freedesktop.appearance`, `text-scaling-factor` of GNOME), Windows, macOS, iOS and Android have them, too. Proposal: `accent: Option<[u8; 3]>` and `text_scale: f32`. It changes the interface on all systems, so nothing is built until there is an answer.

**Jay has answered both with yes, "if requested by the programmer of course"**, and the board has the order. It comes on a branch of its own, `local/desktops-2`, so that this one can be merged before. What his condition means there:

- A program that doesn't use one of these pays nothing: no code in it, no connection, no thread, no other program that is started, and nobody is asked for a permission. The system asks the user about notifications when the program sends its first one, or when it says so, and never at the start.
- The accent color and the text size are told to programs, and change nothing by themselves. A program looks as its author made it until it uses them.
- Dragging out of a window is part of the yes. It waits for the language, as the board says.

## For others

- `.github/workflows/shell.yml`: the last two lines of the README's package list have to be added to the `apt-get install` there, or the new tests say `skipped`: `gnome-shell pipewire gir1.2-gdkpixbuf-2.0 gir1.2-gtk-4.0 dconf-service xwayland kwin-wayland kwin-wayland-backend-virtual breeze gir1.2-ibus-1.0 fcitx5 fcitx5-pinyin plasma-workspace`. Without the last four it takes about a minute and a half. The file isn't in the paths of this task, so it is unchanged.
- `tests/gpu.rs`: `windows_change_when_it_is_ready`, on X11 and in sway, fails on a machine without `/dev/dri`, because `Choice::Best` then doesn't look for a driver at all. It is so on the shared branch, too. The other 8 pass here with Mesa's software, once the probe is built with the feature: `cargo build -p mosaic_shell --features gpu --example probe`, then `cargo test -p mosaic_shell --features gpu --test gpu`. The two could say `skipped` there.
- `App::title`: an example for the documentation that cuts long titles would help. The bar gives the program the free width, and cuts what is longer without dots.
