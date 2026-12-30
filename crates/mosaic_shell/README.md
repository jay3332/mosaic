# mosaic_shell

Windows, input and presentation for a program that draws its own pixels: Linux and FreeBSD (Wayland and X11), Windows, macOS, iOS and Android. It
depends on nothing else in this workspace, unless its feature `gpu` is on.

A program implements `App` and calls `run(options, app)`. The documentation of the crate has a complete example, and `examples/probe.rs` uses
everything.

```rust
impl App for Program {
    fn start(&mut self, cx: &mut Shell);                                  // open windows
    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event);  // pointer, wheel, key, IME, resize, focus, close, drop …
    fn frame(&mut self, cx: &mut Shell, window: WindowId, target: Target<'_>) -> Damage;
    // Optional: wake (timers and other threads), notice (dialogs, clipboard, appearance, lifecycle, notifications), title, accessibility
}
```

- **Frames** are drawn only when asked for with `request_frame`, or when the system needs one. They come at the rhythm of the display, and
  `target.time` is when the picture will be seen. `target` is a buffer of premultiplied pixels that says how old its content is: `catch_up()`
  brings it up to date, then only what changed has to be painted, and the returned `Damage` says what to present. `follow(shifts, painted)` does the
  same for a program that knows its frame already: it moves what has moved, and doesn't copy what will be painted anyway.
- **Metal at 144 Hz** shows a picture about 30 ms after its frame begins, measured on an M1 Max. Before the thread for display links it was about 20 ms.
- **GPU**: with `Presentation::External` the frame has no pixels, and `cx.raw_window(id)` gives the handles of `raw-window-handle`. The rhythm of
  frames is the same.
- **Our own GPU renderer**: with the feature `gpu`, `gpu::Graphics` decides whether `mosaic_gpu` can paint a window, does so, and lets it go on with pixels
  when it can't. The environment variable `MOSAIC_RENDERER` forces `cpu` or `gpu`. Windows open with pixels
  and change to it when another thread has got it ready, so the first frame never waits for a driver. Metal on macOS and
  iOS, OpenGL on Linux, BSD and Windows.
- **Text input**: tell `set_text_input` about the focused field. Text then arrives as `Ime` events or as the `text` of keys, never as both.
- **Only when asked for**: after `watch_session` the program hears `Notice::Sleep`, `Wake` and `Ending`, and the system waits a few seconds until it has
  saved. `show_notification` gives each notification a number, to replace or withdraw it, and to hear that it was clicked, which button, or that it was
  closed. The system asks the user for the permission at the first one. `plan_notification` has the system show one at a time, or says `Unplanned` where
  only the program can do that. `keep_awake` keeps the screen on, and `Notice::NotAwake` says when that doesn't work. `ask_location` and `locate` tell where the device is. A program that calls none of them has
  nothing of their code in it.
- **The clipboard** has text (`write_clipboard`, `read_clipboard`), or for programs that want more the same thing in several forms at once:
  `offer_clipboard` takes text, HTML, a PNG, files, and types of the program's own by their name. What is large can be an `Offer::later`, which is only made when somebody pastes it (iOS asks for it right after the copy). `clipboard_forms` says what is there without reading it, and `read_clipboard_as` asks for one form.
- **Waiting costs nothing**: a window without events doesn't wake the processor. The tests count that.

Features: `accessibility` (on), `x11` and `wayland` (on; Linux needs at least one), `gpu` (off).

## What it is made of

All backends are our own and thin. This is what they were compared with: an empty window that is filled with one color, `opt-level = "s"`, fat LTO,
one codegen unit, `panic = "abort"`, stripped.

| Size in bytes | empty Rust program | winit 0.30 + softbuffer 0.4 | mosaic_shell without accessibility | with accessibility |
| --- | ---: | ---: | ---: | ---: |
| Linux x86-64, X11 and Wayland | 289,544 | 2,074,944 | 751,240 | 929,440 |
| Linux x86-64, only X11 / only Wayland | | | 577,608 / 644,680 | |
| Windows x86-64 (gnu) | 245,760 | 461,824 | 314,880 | 504,320 |
| macOS arm64 | 285,888 | 425,280 | 389,168 | 527,952 |
| iOS arm64 | | | 387,648 | 556,164 |
| Android arm64 (`.so`) | | | 409,760 | 551,912 |

winit has no accessibility. On Linux its usual companion is accesskit_unix, a program with only that has 1,950,608 bytes and 112 crates. These numbers
were made on Linux, those for Apple and Android without the SDKs, with every symbol of the system left open. Those for Apple and Android are from before the clipboard in several forms, which
adds 1 kB on Android and nothing on Apple's. The same program built where it runs, by
`tools/measure.py` on machines of GitHub with Rust 1.100:

| | empty | without accessibility | with accessibility | start to first frame to end | bare window | memory, its own part |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ubuntu 24.04, X11 (Xvfb) | 278,776 | 752,120 | 930,176 | 5.6 ms | | 6.6 MB, 3.0 |
| Windows Server 2025 (msvc) | 103,936 | 181,248 | 365,568 | 58 ms | 77 ms | 23.3 MB, 5.4 |
| macOS 26, arm64 | 285,904 | 423,936 | 579,136 | 302 ms | 267 ms | 82.0 MB, 17.6 |
| iOS, arm64 | | 404,144 | 556,320 | | | |
| Android, arm64 (`.so`) | | 440,424 | 580,952 | | | |

What nobody calls isn't in a program: one that shows notifications and hears of sleep is 28 kB larger on Linux. The start is the median of 20, with
accessibility, and "bare window" is `tools/window.m` or `tools/window.c`, which does the same with nothing but the system. These are small virtual machines without a GPU, so times are longer than on a computer of today, and the same program can take two or three
times as long in the next run; both times in a row are from one run. From `App::start` to the first frame it takes 70 to 150 ms in the iOS simulator.
An Android app of only this has 332,289 bytes for one processor, 34,120 of them Java; in the emulator it takes 0.5 to 1.0 s (Android 7) and 1.1 to 1.9
s (Android 15) from the launcher's intent to the first frame, and 36 and 27 MB of memory (PSS). Ten seconds of waiting cost 0.00 ms of processor time
on Linux, Windows and Android, and 0 to 2.3 ms with 0 to 3 wake-ups on macOS.

| Linux, start to first frame to end (median of 40) | winit + softbuffer | mosaic_shell |
| --- | ---: | ---: |
| X11 (Xvfb) | 20.3 ms, 13.6 ms of processor time | 10.2 ms, 4.0 ms |
| Wayland (weston) | 20.7 ms, 8.6 ms | 9.1 ms, 4.6 ms |
| Largest memory, X11 / Wayland | 8.0 / 7.1 MB | 6.2 / 5.6 MB |

Measured on a shared machine with 4 busy cores, so compare the columns and don't trust the absolute times. From `App::start` to the first `frame` it
takes 0.5 to 1.1 ms without a window manager on X11, 8 ms with openbox, and 0.2 to 1.9 ms on Wayland. In Wine it takes 26 ms and more, which says
little about Windows.

Why not winit: on Linux it is most of the size of a small program, and everywhere we would still have to add dialogs, file drops in Wayland, content
age, frame times, text fields for phones, and accessibility. What this costs is ours to maintain: about 47,000 lines of Rust with tests, and 1,600 of Java.

- **Linux, FreeBSD**: one thread that waits in `ppoll`. libX11, libwayland-client, libxkbcommon and the others are loaded when the program runs, so it
  starts everywhere, and falls back from Wayland to X11. Pixels go through shared memory, on X11 with Present for the rhythm. D-Bus for preferences,
  dialogs (portal, else zenity or kdialog), notifications, sleep and accessibility is a small client of our own in `src/unix/bus.rs`, and `src/unix/access` is an adapter from
  accesskit_consumer to AT-SPI. Preferences come from the portal, and without one from `gsettings` in GNOME and `kdeglobals` in KDE, and change while
  a program runs in both cases. Title bars are KDE's own there. In GNOME they are ours, with the buttons, their order and the clicks that the user has
  set. `MOSAIC_TITLE_BAR=own` shows ours everywhere, and `MOSAIC_DISPLAY=x11` or `wayland` chooses the system.
- **Windows** 10 and later: GDI bitmaps, and a layered window when it is transparent; UI Automation through accesskit_windows.
- **macOS** 11 and later: up to three IOSurfaces that take turns in a layer, of which only the shown one keeps its memory while nothing moves, CADisplayLink from macOS 14 and a timer before; accesskit_macos.
- **iOS** 14 and later: the same surfaces and CADisplayLink; accesskit_ios.
- **Android** 6 (API 23) and later: an activity in `android/java` and `ANativeWindow`; accesskit_android.

## What was tested where

`.github/workflows/shell.yml` runs all of this for every change, on machines of GitHub. They have
GNOME 50.1 and KWin 6.6.4. GNOME 46.0 and KWin 5.27.11 ran in a container with Ubuntu 24.04, and other versions came from NixOS.

| | |
| --- | --- |
| X11 (Xvfb, openbox), Wayland (sway, weston, labwc) | Tests of everything below. Never with real screens. |
| GNOME 46 and 50 | Its real shell without a display, with the tests of everything that this list names. Pictures are exact at scales 1, 1.25, 1.5 and 2, and at 3 by hand, also for odd sizes, while a window lies on two displays with different scales, and after its display was turned off and on. Our title bar: buttons, their order, clicks, menu, dragging by mouse and finger, all edges and corners with their pointers, maximized, half of the screen, full screen, minimized, displays smaller than the window. Pointers have the size of the desktop. Clipboard, files, links and text dragged from GTK programs, ibus, the places that a screen reader gets, links that raise the browser, preferences with and without a portal, programs of X11 at scale 1. By hand only in 46: high contrast in pictures, another workspace, file dialogs, Qt programs, Chinese and Japanese input, what Orca would say, the magnifier, ibus in programs of X11. 47 to 49 and 51 have only run the first three tests. |
| KDE's KWin 5.27 and 6.6 | The same without a display, with KWin's title bar and with ours, Chinese input with fcitx5, keyboard layouts, colors that change while a program runs, and programs of X11 at scale 1.5. KWin 6.6 runs as a window in sway there, which can't turn off a display, and the klipper of Plasma 5, which keeps the text of programs that end, does nothing with it. By hand only in 5.27: windows without a title bar, another desktop, file dialogs, Qt programs, what Orca would say, fcitx5 in programs of X11. 6.5 has only run the first three tests. Never with Plasma's panel, and never in KWin 6.7 or later. |
| Windows Server 2025, which has the desktop of Windows 11 | Everything below. Also in Wine 9 with 100 % and 150 % scale. Never on Windows 10. |
| macOS 26 on arm64 | Everything below. Never on Intel or on older versions, so the timer for macOS 11 to 13 has not run. |
| iOS 26 simulators, an iPhone and an iPad | Pictures, fingers, both kinds of keyboards, corrections, rotation, appearance, background, addresses, files that are saved and chosen, accessibility. Never on real ones. |
| Android 7 and 15 emulators (API 24 and 35) | The same, and a pen, a mouse, sizes and scales that change, the back gesture, a process that the system ends, exploring by touch. Never on a real phone. |
| Linux on arm64, riscv64, 32-bit x86, musl; FreeBSD | Type-checked. |

The tests compare screenshots with exact pictures while windows are resized, moved and covered, at scales 1, 1.25, 1.5, 2 and 3; count the work of a
waiting window (none); and play a user with mouse, trackpad, keys that repeat, dead keys, modifiers, an input method (ibus and fcitx5 on X11, the Wayland
protocol on sway, the Japanese ones of Windows and macOS), clipboards in all their forms in both directions, long and short, and with programs that never answer or never end, what is selected and pasted with the
middle button on Linux, files dragged from a GTK window, two windows that
animate, dialogs and preferences, light and dark, notifications that are clicked, replaced and closed, sleep and the end of a session, and a screen reader: AT-SPI, UI Automation, the accessibility API of macOS, and those of the phones.
Windows also has fingers and pens that the system plays and a display whose scale changes, macOS a second one with 2
pixels in a point, and the iPad a window that the user makes smaller.

### What still needs a person

Machines can't tell whether these are right, so try them with `examples/probe.rs`. It shows a gradient with a pattern, and prints all events. Its first
lines list the environment variables that make it run by itself, and its keys.

- **Everywhere**: a real display with 120 Hz or more, because the second one of the Mac says that it has 120 and shows 60, and the emulator of Android
  gets to 70; a computer that really sleeps and wakes, a user who really logs out while a program saves, displays that are plugged in and out, dragging files in, and listening to the screen reader: the tests
  only read what it would.
- **Linux**: GNOME and KDE with a graphics card and real displays, KWin 6.7 and later, fingers, pens, wheels with fine steps and trackpads of real
  devices (the end of a movement on a trackpad in GNOME can't be played), Plasma's panel, fractional scales on X11 that change while a window moves
  between displays, locking the screen, logging out.
- **Windows**: the on-screen keyboard of a tablet, pens and fingers of real devices, flicker while resizing, two displays with different scales.
- **macOS**: accents by holding a key, a trackpad with its phases, logging out with a window that asks about unsaved changes, macOS 11 to 13.
- **iOS**: a real phone with its speed and its keyboard languages, moving the caret with the space bar, an iPad with several windows, a mouse and
  files, text and links dragged in.
- **Android**: a real phone with its speed and its vendor's changes, dragging files in, split screen, a folding screen (the tests only change the size).

### Running the tests

`cargo test -p mosaic_shell`. Tests whose programs are missing say `left out: …` and pass, or fail on Linux with `MOSAIC_ALL_TESTS=1`. They start their own
display servers and message buses and leave the desktop alone, except on Windows and macOS, where they open windows, move the mouse, type, and use the clipboard. On macOS the terminal needs the
permission to control the computer (System Settings, Privacy & Security, Accessibility) and to record the screen, or most tests are skipped. With
`MOSAIC_SCREEN=folder` they leave pictures there.

The tests of GNOME and KDE run the real `gnome-shell` and `kwin_wayland`, each with its own message buses, settings and folders, and without systemd.
`MOSAIC_GNOME_SHELL=/path/to/gnome-shell` and `MOSAIC_KWIN=/path/to/kwin_wayland` name other versions. `KEEP=1` leaves their folders in `/tmp`, with what
each program said in a file `.log`. `tests/support/desk.py` plays the user and takes the pictures. KWin 6 can't take any without a graphics device, so
KWin 6.4 to 6.7 run as a window in sway, and others say `skipped`. Desktops from NixOS also need its Mesa: `LIBGL_DRIVERS_PATH`,
`GBM_BACKENDS_PATH` and `__EGL_VENDOR_LIBRARY_FILENAMES` have to point to it.

Phones need a simulator or emulator, and what builds apps for them. These build the probe as an app, play its user (`tests/phones/ios` with XCUITest,
`tests/phones/android` with UiAutomation), and leave pictures and logs in the folder:

```sh
crates/mosaic_shell/tests/phones/ios.sh screen iPhone
crates/mosaic_shell/tests/phones/emulator.sh 35 emulator.log && crates/mosaic_shell/tests/phones/android.sh screen
```

Emulators of Android stop answering now and then. `android.sh` then ends with 75, and the workflow starts a new one, once. Each time it says so in a
warning; a test that fails is never repeated. Once in more than twenty runs the iPad simulator showed all of the probe and its dialog in black for more
than a minute, while the keys still arrived. The cause isn't known. If a test of iOS fails, `system.log` has what the system said about the program,
and `work.log` how much it worked.

In the workflow, the Japanese input method of Windows takes ten minutes to install, so its test only runs there when the workflow is started by hand, or
when the message of the commit has the words "input method".

On Debian or Ubuntu everything is there after

```sh
apt-get install xvfb xdotool imagemagick openbox xclip x11-utils x11-xserver-utils x11-xkb-utils sway swaybg grim labwc weston wl-clipboard \
    dbus libglib2.0-bin at-spi2-core python3-gi gir1.2-atspi-2.0 gir1.2-gtk-3.0 ibus ibus-m17n \
    gnome-shell pipewire gir1.2-gdkpixbuf-2.0 gir1.2-gtk-4.0 dconf-service xwayland kwin-wayland breeze \
    gir1.2-ibus-1.0 fcitx5 fcitx5-pinyin plasma-workspace dunst mako-notifier gjs
```

The last two lines are for GNOME and KDE, and for notifications. `plasma-workspace` is only there for Klipper, KDE's clipboard manager.

In Wine, with an X server of its own:

```sh
LC_ALL=C.UTF-8 CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test -p mosaic_shell --target x86_64-pc-windows-gnu
```

Without the locale Wine can't create files with names beyond ASCII, and one test fails.

## For programs that ship

**Linux.** A program that is linked statically (musl by default) can't load libraries: build it with `-C target-feature=-crt-static`. It then needs the
musl loader where it runs, so prefer glibc. The icon and name of a window in Wayland come from the `.desktop` file named like `Options::id`.

| Variable | |
| --- | --- |
| `MOSAIC_DISPLAY=x11`, `wayland` | Use this one, even if the other is there. |
| `MOSAIC_SCALE=1.5` | Scale on X11, instead of that of the desktop. |
| `MOSAIC_TITLE_BAR=own` | Draw the title bar in Wayland even if the desktop would. |

**iOS.** `Info.plist` needs `UIApplicationSceneManifest` for scenes, `CADisableMinimumFrameDurationOnPhone` for 120 frames a second,
`UIApplicationSupportsIndirectInputEvents` for a mouse, and all four directions in `UISupportedInterfaceOrientations~ipad`: without them iPads scale a
window that the user makes smaller, instead of giving it another size. `tests/phones/ios.sh` has a complete one. `run` doesn't return.

**Android.** The program is a library (`crate-type = ["cdylib"]`) with `mosaic_shell::android_main!(main);`. The sources in `android/java` are part of the
app, and its manifest has

```xml
<activity
    android:name="dev.mosaic.MosaicActivity"
    android:exported="true"
    android:launchMode="singleTask"
    android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|navigation|uiMode|fontScale|locale|layoutDirection|touchscreen|mcc|mnc">
    <meta-data android:name="dev.mosaic.library" android:value="name_of_the_library" />
    …
</activity>
```

and, for programs that call `offer_clipboard` with more than text and HTML, beside the activity

```xml
<provider
    android:name="dev.mosaic.Clipboard"
    android:authorities="name.of.the.package.clipboard"
    android:exported="false"
    android:grantUriPermissions="true" />
```

with the name of the package in front of `.clipboard`. Without it only text and HTML are copied, and the log says so. For notifications from Android 13 on it has
`<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />` beside `<application>`. Without it nobody sees
them, and the program hears `Refused`. For notifications at a time there is `<receiver android:name="dev.mosaic.Notes$Alarm" android:exported="false" />`
inside of `<application>`. Without it the program hears `Unplanned`.

Code shrinkers need `-keep class dev.mosaic.** { *; }`. A transparent window needs a translucent theme. `run` returns at once, and the program starts with
the activity and ends with it, while the process may stay and start another. The back gesture arrives as `NamedKey::Back`, also when there is nothing to
go back to: then the program closes its window. iOS has none for the whole system. The finger arrives as any other, and `mosaic_rt` goes back with it.

## What differs between systems

| | |
| --- | --- |
| Wayland | No position of windows, neither to ask nor to set, and no icon. Only the first seat is used. Where the desktop leaves title bars to programs (GNOME), one is drawn, and `App::title` draws its text. |
| X11 | Transparency needs a compositor. |
| Linux | `run` returns an error when the display server ends, also when the user logs out. A copied text stays after the program ends if the desktop has a clipboard manager (KDE) or keeps it itself (GNOME). For that the program waits up to half a second at its end. |
| The middle button | On Linux it pastes what was selected last, in any program. A program takes part in that with `Options::primary_selection`: it gives what the user has selected to `write_primary_selection`, and calls `read_primary_selection` when the middle button is pressed over a text field. Without the option, nothing connects to it. The text goes when the program ends. GNOME has it turned off from version 50 on, and then there is nothing to read. Other systems don't have it. |
| `accent`, `text_scale` | The system only tells them, and nothing changes by itself. iOS, Android before 12 and GNOME before 47 have no accent color, and macOS has no text size for all programs. For GNOME in X11 the text size is a part of the scale already, so it is 1 there. |
| The clipboard in several forms | A program that only copies and pastes text starts nothing for it. **Windows** and **macOS** have one thread for it from the first use on, because other programs can hold up whoever reads. Another program has a limited time, 20 to 30 seconds without progress and at most two minutes, and may give 256 MB at most, on phones 64 MB. What is a picture is checked, but not whether HTML is harmless: that is for the program that shows it. On **Windows** a picture is also there as `CF_DIBV5` for older programs, and their bitmaps are read as PNG, as TIFF is on **macOS**. **After the program ends** the last system knows is there: on Windows and macOS what was promised is made then, for at most ten seconds, on Linux the desktop decides, and on Android only text and HTML stay. **Files** are the paths of the system. On phones they are copies when they come from others, of any size. There a copied file shows as its type, such as `image/png`, and reading `Files` gives it, too. **Reading** what another program has copied shows a notice on Android 12 and later, and a question on iOS 16 and later. `clipboard_forms` doesn't. **iOS** itself waits when a text field gets the focus while another program has promised a picture and never gives it, and the window waits with it. `read_clipboard` waits on the thread of the window on iOS, and on Android when no text is there but an address. |
| Sleep and the end of the session | Only after `watch_session`: before that nothing listens. **Linux**: logind, whose sleep and shutdown wait for the program, for 5 seconds if nobody has set another time; the session managers of GNOME and Xfce; the portal in a sandbox, which knows nothing of sleep; SIGTERM and SIGHUP; and the end of the display server. KDE in Wayland has no word of its own for logging out: it closes the windows, so `CloseRequested` comes first. **Windows** waits about 2 seconds at sleep and 5 at the end, and installers that end programs say the same. **macOS** waits 30 seconds at sleep. A program that watches is not asked with `CloseRequested` when the user logs out. **Phones** say `Suspended`, which is all that they have. |
| Notifications | Nothing is connected, loaded or asked before the first one. Text is never markup: what a server on **Linux** would take for some is escaped. Linux has the service of the desktop, or the portal in a sandbox, which doesn't tell that a notification was closed. Some services there show no buttons; then a click is all that comes. **Windows** has toasts. The first one writes the name of the program into the registry, under `HKEY_CURRENT_USER\Software\Classes\AppUserModelId`, because without it Windows shows none, and only five buttons fit. When a toast goes to the list by itself, nothing is told. **macOS** shows those of a program that isn't in a bundle with `osascript`: no buttons, and nothing comes after `Shown`. From a bundle it asks the user, as **iOS** and **Android** 13 do, but a bundle in a temporary folder is refused without a question. One that comes soon after another one may be only in the list of macOS, and not on the screen. On phones a click on a button brings the program to the front, too. A click on a notification of an earlier run only starts the program. |
| Notifications at a time | They are the system's from then on, and a click on one only brings the program to the front or starts it. **Windows** has them for programs with a name in the registry, too, which the first one writes. **macOS** only for a program in a bundle, and otherwise `Unplanned`. **Android** shows them some minutes late when the phone sleeps, because more exact alarms need a permission of their own, and forgets them when it starts again. **Linux** has nothing for it: `Unplanned` if there is a service for notifications, and else `Refused`. |
| The screen stays on | **Linux** asks `org.freedesktop.ScreenSaver`, and then the portal, which is the only one in a sandbox. Desktops that have only the protocol of Wayland for it, such as Sway, get `NotAwake`. **Windows** has `SetThreadExecutionState`, **macOS** an activity of `NSProcessInfo`, **iOS** `idleTimerDisabled` and **Android** a flag of the window. |
| Where the device is | Nothing prints a `Place`: its `Debug` is `Place(•••)`. **Linux** asks GeoClue, or the portal in a sandbox. GeoClue leaves the question to the desktop, and GNOME refuses programs without an installed desktop file whose name is `Options::id`. **Windows** has its `Geolocator`, **macOS** and **iOS** Core Location: only for a program in a bundle that has `NSLocationWhenInUseUsageDescription`, and `Unsupported` otherwise. **Android** has its `LocationManager`, without the services of Google. The manifest needs `ACCESS_COARSE_LOCATION`, and `ACCESS_FINE_LOCATION` for an exact place. The program shows the reason itself there, to somebody who has said no before. |
| macOS | Control and a click is a secondary click. The title bar becomes light and dark with the system. A hidden or covered window gets no frames. A click that starts a move, a dialog or a menu goes on after the call. |
| Phones | One window. Its size, limits, maximizing, focus and moving do nothing. `Suspended` means that the surface goes away, `Resumed` that it is back. |
| iOS | Keys that type arrive as text and as `Process` keys without a character, because the system's keyboards decide what they mean. Files that are dropped are copies. `quit` ends the process, which users take for a crash. |
| Android | Files that are chosen, dropped or opened are copies in the cache; a saved file is copied to its place when the program closes it. No folders can be chosen, the answer is empty. |
| Snap | Files that are dropped into a strict one may arrive with paths that it can't open. It is not taken for a sandbox as Flatpak is, where the portal gives other paths. Nobody has tried it. |
| AT-SPI | Text, value, selection, actions and components, but not the interfaces for documents, links and pictures. |

## Maintenance

`src/unix/wayland/protocol.rs` is generated: `python3 tools/wayland.py` reads the XML files of libwayland and wayland-protocols.
