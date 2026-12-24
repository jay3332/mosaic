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
    // Optional: wake (timers and other threads), notice (dialogs, clipboard, appearance, lifecycle), title, accessibility
}
```

- **Frames** are drawn only when asked for with `request_frame`, or when the system needs one. They come at the rhythm of the display, and
  `target.time` is when the picture will be seen. `target` is a buffer of premultiplied pixels that says how old its content is: `catch_up()`
  brings it up to date, then only what changed has to be painted, and the returned `Damage` says what to present.
- **GPU**: with `Presentation::External` the frame has no pixels, and `cx.raw_window(id)` gives the handles of `raw-window-handle`. The rhythm of
  frames is the same.
- **Our own GPU renderer**: with the feature `gpu`, `gpu::Graphics` decides whether `mosaic_gpu` can paint a window, does so, and lets it go on with pixels
  when it can't. The environment variable `MOSAIC_RENDERER` forces `cpu` or `gpu`. Linux, BSD and Windows only.
- **Text input**: tell `set_text_input` about the focused field. Text then arrives as `Ime` events or as the `text` of keys, never as both.
- **Waiting costs nothing**: a window without events doesn't wake the processor. The tests count that.

Features: `accessibility` (on), `x11` and `wayland` (on; Linux needs at least one), `gpu` (off).

## What it is made of

All backends are our own and thin. This is what they were compared with: an empty window that is filled with one color, `opt-level = "s"`, fat LTO,
one codegen unit, `panic = "abort"`, stripped.

| Size in bytes | empty Rust program | winit 0.30 + softbuffer 0.4 | mosaic_shell without accessibility | with accessibility |
| --- | ---: | ---: | ---: | ---: |
| Linux x86-64, X11 and Wayland | 289,544 | 2,074,944 | 639,016 | 818,288 |
| Linux x86-64, only X11 / only Wayland | | | 509,048 / 544,888 | |
| Windows x86-64 (gnu) | 245,760 | 461,824 | 311,808 | 502,272 |
| macOS arm64 | 285,888 | 425,280 | 389,168 | 527,952 |
| iOS arm64 | | | 387,648 | 556,164 |
| Android arm64 (`.so`) | | | 409,760 | 551,912 |

winit has no accessibility. On Linux its usual companion is accesskit_unix, a program with only that has 1,950,608 bytes and 112 crates. The numbers
for Apple and Android were linked without the SDKs, with every symbol of the system left open, so real ones may differ a little.

| Linux, start to first frame to end (median of 40) | winit + softbuffer | mosaic_shell |
| --- | ---: | ---: |
| X11 (Xvfb) | 20.3 ms, 13.6 ms of processor time | 10.2 ms, 4.0 ms |
| Wayland (weston) | 20.7 ms, 8.6 ms | 9.1 ms, 4.6 ms |
| Largest memory, X11 / Wayland | 8.0 / 7.1 MB | 6.2 / 5.6 MB |

Measured on a shared machine with 4 busy cores, so compare the columns and don't trust the absolute times. From `App::start` to the first `frame` it
takes 0.5 to 1.1 ms without a window manager on X11, 8 ms with openbox, and 0.2 to 1.9 ms on Wayland. In Wine it takes 26 ms and more, which says
little about Windows.

Why not winit: on Linux it is most of the size of a small program, and everywhere we would still have to add dialogs, file drops in Wayland, content
age, frame times, text fields for phones, and accessibility. What this costs is ours to maintain: about 29,000 lines of Rust with tests, and 1,300 of Java.

- **Linux, FreeBSD**: one thread that waits in `poll`. libX11, libwayland-client, libxkbcommon and the others are loaded when the program runs, so it
  starts everywhere, and falls back from Wayland to X11. Pixels go through shared memory, on X11 with Present for the rhythm. D-Bus for preferences,
  dialogs (portal, else zenity or kdialog) and accessibility is a small client of our own in `src/unix/bus.rs`, and `src/unix/access` is an adapter from
  accesskit_consumer to AT-SPI.
- **Windows** 10 and later: GDI bitmaps, and a layered window when it is transparent; UI Automation through accesskit_windows.
- **macOS** 11 and later: a pool of IOSurfaces shown by a layer, CADisplayLink from macOS 14 and a timer before; accesskit_macos.
- **iOS** 14 and later: the same surfaces and CADisplayLink; accesskit_ios.
- **Android** 6 (API 23) and later: an activity in `android/java` and `ANativeWindow`; accesskit_android.

## What was tested where

| | |
| --- | --- |
| X11 (Xvfb, openbox), Wayland (sway, weston, labwc) | Tests of everything below, run. Never with real screens, or in GNOME or KDE. |
| Windows | Run in Wine 9 with 100 % and 150 % scale. **Never on real Windows.** |
| macOS, iOS | **Only type-checked and linked against missing symbols. Never run.** |
| Android | Rust type-checked and linked, Java compiled, and the methods of both compared by a test. **Never run.** |
| Linux on arm64, riscv64, 32-bit x86, musl; FreeBSD | Type-checked. |

The tests on X11 and Wayland compare screenshots with exact pictures while windows are resized, moved and covered, at scales 1, 1.5, 2 and 3; count
wake-ups of a waiting window for 5 seconds (none); and play a user with mouse, trackpad, keys that repeat, dead keys, modifiers, an input method (ibus on
X11, the Wayland protocol on sway), long and short clipboards in both directions, files dragged from a GTK window, two windows that animate, dialogs and
preferences from a portal, and a screen reader. Those on Windows do the same as far as Wine does.

Not tested anywhere: touch and pens, more than one display, fractional scales on X11 that change while a window moves between displays, kdialog.

### To be tried on real machines

`examples/probe.rs` shows a gradient with a pattern, and prints all events. Its first lines list the environment variables that make it run by itself, and
its keys.

- **Windows**: `cargo test -p mosaic_shell`. Then by hand: touch and pen, the on-screen keyboard of a tablet, an input method for Chinese or Japanese,
  windows between displays with different scales, Narrator, resizing without flicker, sleep and wake.
- **macOS**: `cargo test -p mosaic_shell` runs `tests/macos.rs`, which takes a screenshot, looks for work while waiting, measures frames and copies text.
  Then by hand: is the picture upright and sharp, resizing without a lag between frame and content, Japanese input, accents by holding a key, two displays,
  full screen, Cmd+Q and logging out with a window that asks about unsaved changes, dragging files in, VoiceOver, macOS 11 to 13 for the older
  timer.
- **iOS**: everything. First whether pictures appear and are upright, also in the simulator, where IOSurface may behave differently; then rotation, the
  keyboard with its suggestions and languages, moving the caret, a hardware keyboard, a mouse on an iPad, dragging files, text and links in from another program, going to the background and back, VoiceOver.
- **Android**: everything, in the same order; also the back gesture, split screen, a folding screen, killing the activity in the background, TalkBack.

A machine without a person can do this, and look at the picture later:

```sh
PROBE_SECONDS=3 PROBE_ANIMATE=1 PROBE_LOG_FRAMES=1 PROBE_SAVE=drawn.png cargo run -p mosaic_shell --example probe > probe.log &
sleep 2; screencapture -x screen.png; wait
```

`drawn.png` is what the probe drew, `screen.png` what macOS showed, and the exit status is 0 if all went well.

### Running the tests

`cargo test -p mosaic_shell`, and with `--features gpu` also the GPU renderer in windows, for which Mesa's software is enough. Tests whose programs are
missing say `skipped` and pass. They start their own display servers and message buses and leave the desktop alone, except on Windows and macOS, where they
open windows and use the clipboard. On Debian or Ubuntu everything is there after

```sh
apt-get install xvfb xdotool imagemagick openbox xclip x11-utils x11-xserver-utils x11-xkb-utils sway swaybg grim labwc weston wl-clipboard \
    dbus libglib2.0-bin at-spi2-core python3-gi gir1.2-atspi-2.0 gir1.2-gtk-3.0 ibus ibus-m17n
```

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

**iOS.** `Info.plist` needs `UIApplicationSceneManifest` for scenes, `CADisableMinimumFrameDurationOnPhone` for 120 frames a second, and
`UIApplicationSupportsIndirectInputEvents` for a mouse. `run` doesn't return.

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

Code shrinkers need `-keep class dev.mosaic.** { *; }`. A transparent window needs a translucent theme. `run` returns at once, and the program starts with
the activity and ends with it, while the process may stay and start another. The back gesture arrives as `NamedKey::Back`, also when there is nothing to
go back to: then the program closes its window.

## What differs between systems

| | |
| --- | --- |
| Wayland | No position of windows, neither to ask nor to set, and no icon. Only the first seat is used. Where the desktop leaves title bars to programs (GNOME), one is drawn, and `App::title` draws its text. |
| X11 | Transparency needs a compositor. |
| macOS | Control and a click is a secondary click. The title bar becomes light and dark with the system. A hidden or covered window gets no frames. A click that starts a move, a dialog or a menu goes on after the call. |
| Phones | One window. Its size, limits, maximizing, focus and moving do nothing. `Suspended` means that the surface goes away, `Resumed` that it is back. |
| iOS | Keys that type arrive as text and as `Process` keys without a character, because the system's keyboards decide what they mean. Files that are dropped are copies. `quit` ends the process, which users take for a crash. |
| Android | Files that are chosen, dropped or opened are copies in the cache; a saved file is copied to its place when the program closes it. No folders can be chosen, the answer is empty. |
| AT-SPI | Text, value, selection, actions and components, but not the interfaces for documents, links and pictures. |

## Maintenance

`src/unix/wayland/protocol.rs` is generated: `python3 tools/wayland.py` reads the XML files of libwayland and wayland-protocols.
