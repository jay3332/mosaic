# What a program can ask the system for

Status: ready
Updated: 2026-12-25 19:09 UTC
Paths: `crates/mosaic_shell`, `crates/mosaic_tui/src/app.rs` where it has an `Appearance`, `.github/workflows/shell.yml`, a small commit each in `crates/mosaic_rt` and `crates/mosaic_preview` (see *For others*), and this report

**Run 51831738636 on GitHub is green on all systems** for the last commit with code, `1f3d5f0a2`: Linux, macOS, Windows, Android 7 and 15, iPhone and iPad. Where something below says that the iPhone, the iPad or the shortened `testClipboard` haven't passed, this is newer. What stays: a picture on the clipboard that is promised and never given holds up a program with a text field on iOS, and the test no longer does that. The shared branch is in it as of `603096592`.

The answer of the board to `local/desktops`, in its order: `accent` and `text_scale` in `Appearance`; the primary selection; `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Each on all systems, or with nothing to do where a system has none. The owner: yes, "if requested by the programmer of course".

## Handed over

All five points are written for all systems and pushed. The shared branch is in it as of `603096592`; newer commits of it merged without a conflict at 18:35 UTC, but nobody has tried that. It is not `ready` for one reason: **since point 4 no run on the iOS simulators has been green as a whole**, and none has run on the last commit. Before it, with the other four points, all systems were green (run 51807322665 on `9a1e895d`).

| System | Last run of its tests, run 51826036287 on `00ac88caa` |
| --- | --- |
| Linux (Ubuntu 26.04), macOS 26, Windows Server 2025, Android 7 and 15 | Green. After it only the test of iOS, the README and this report have changed |
| iPhone, iPad | **Stopped after 25 minutes, the limit**, so there is no list of what passed. `testClipboard`, `testKeyboard` and `testKeys` hung, see below. `testWindow` didn't run, and on the iPad `testNotifications`, `testPictures` and `testTurning` didn't either |

**What was red on iOS, and why.** The last part of `testClipboard` let another program promise a picture and never give it. The program that read it got its answer, none, at once (seen on the iPhone). But this stayed on the clipboard, and every program with a text field that started after it got no first frame, so `testKeyboard` and `testKeys` failed, too (run 51823302806, both devices). A sample of the hanging program shows the place: `TextView::set_field` calls `becomeFirstResponder`, and there the keyboard of UIKit asks the clipboard whether it has a picture (`_supportsImagePaste`), and waits: on both devices for four minutes, until the test ended the program. So the system waits, not our code. Whether a program with a field of UIKit hangs in the same way was not tried.

That part of the test is taken out, because it spoils the tests after it. **The test without it has not run**, and Swift could not be compiled where it was written. All the rest of `testClipboard` passed on both devices in run 51823302806. `testKeyboard` and `testKeys` passed on the iPhone in run 51820901716, where the test ended before that part.

**The next three steps**

1. Run `shell.yml` on this branch and look at iPhone and iPad. If they are green, this is `ready`.
2. Text alone can still hold up the window on phones, as before this work. iOS: `read_clipboard` in `src/apple/ios/mod.rs` calls `UIPasteboard.string` on the thread of the window, so it waits for the question of the system and for the other program. Android: `paste` in `MosaicActivity.java` calls `coerceToText` there, which opens the address of another program. Both can go through `forms::read` with `Form::Text` and answer with `Notice::Clipboard`.
3. Find out whether `TextView` in `src/apple/ios/text.rs` can keep the keyboard from asking for pictures, for example with an own `pasteConfiguration` or `canPerformAction`. Nobody has tried either. To see the hang, put this into the test, start a program with `PROBE_TEXT=1` after it, and take `ios.sh` from `00ac88caa`, which samples programs that stand still:

   ```swift
   let silent = NSItemProvider()
   silent.registerDataRepresentation(forTypeIdentifier: "public.png", visibility: .all) { _ in nil }
   UIPasteboard.general.itemProviders = [silent]
   ```

   Empty the clipboard at the end, or the tests after it hang, too. In `00ac88caa` the line for that comes after the start that hangs.

**How to test it**: under *Testing* at the end.

## Done

1. **`Appearance::accent` and `text_scale`** on all systems: Linux from here, the others from `system-look`. They are only told, and change nothing.

   | | Accent | Size of text |
   | --- | --- | --- |
   | GNOME | the color of the portal, or the names from 47 on in libadwaita's colors | `text-scaling-factor`. In X11 it is a part of the scale already, so it is 1 there |
   | KDE | the color of the portal, or `[Colors:Selection]` in `kdeglobals`, which are the same | the size of the font, compared with KDE's usual 10 points |
   | Others | the color of the portal | as GNOME, if somebody answers for it |

2. **What is selected with the mouse and pasted with the middle button**, in Wayland (`zwp_primary_selection_v1`) and X11 (`PRIMARY`):
   - `Options::primary_selection`: the program takes part in it. Without this, nothing is bound and nothing is offered.
   - `Shell::write_primary_selection(text)` and `Shell::read_primary_selection()`. The answer is `Notice::Clipboard` with the number of the request.
   - On Windows, macOS, iOS and Android the first does nothing, and the second answers with none.
   - It follows GNOME's switch `gtk-enable-primary-paste`. In GNOME 50 that is off until the user turns it on.

3. **`Notice::Sleep`, `Wake` and `Ending`**, after `Shell::watch_session()`. Before that nothing listens, and nobody waits for the program. The program saves in the call, and the system waits until it returns.

   | | Sleep and wake | End of the session |
   | --- | --- | --- |
   | Linux | logind, with an inhibitor of the kind "delay": 5 s if nobody has set another time | The same inhibitor for switching off; the session managers of GNOME and Xfce; the portal's monitor in a sandbox; SIGTERM and SIGHUP; the end of the display server |
   | Windows | `WM_POWERBROADCAST`, about 2 s | `WM_ENDSESSION`. The question before it is always answered with yes. Installers that end programs say the same, so the program ends after it |
   | macOS | `NSWorkspace`, 30 s | `applicationShouldTerminate` with the reason of a logout. Windows aren't asked with `CloseRequested` then |
   | iOS, Android | Nothing: they say `Suspended` | Nothing |

   Not there: KDE in Wayland has no word of its own for the end. It closes the windows, so `CloseRequested` comes first. A sandbox hears nothing of sleep.

4. **The clipboard with types**: the same thing in several forms at once, on all systems.
   - `Form` is `Text`, `Html`, `Png`, `Files` or `Other(name)`, and `Content` is the same with what is in it.
   - `Shell::offer_clipboard(Vec<Offer>)`: an `Offer` is a `Content` that is there, or `Offer::later(form, make)`, which is made when somebody pastes it.
   - `Shell::clipboard_forms()` is answered with `Notice::ClipboardForms`, and `Shell::read_clipboard_as(form)` with `Notice::ClipboardContent`.
   - `write_clipboard` and `read_clipboard` are as before, for text alone.
   - `Event::Drop` still has `files` and `text`. Inside, drops and the clipboard share how types are named and how files, text and HTML are read.

   | | |
   | --- | --- |
   | Wayland, X11 | In X11 what is long goes in pieces (INCR), both ways, also with `MULTIPLE` |
   | Windows | `CF_UNICODETEXT`, `HTML Format`, `PNG` with `CF_DIBV5`, `CF_HDROP` and registered names. The other way, a PNG is made from the bitmap of a program that knows nothing else. A hidden window on a thread of its own, from the first use on |
   | macOS | `NSPasteboard` with the system's types; TIFF is read as PNG. A thread from the first use on |
   | iOS | `NSItemProvider` |
   | Android | `ClipData`. Text and HTML are in it, everything else has an address of our `ContentProvider`, which programs name in their manifest |

   Against programs that are slow or mean harm: nothing of the new calls blocks the thread of the windows (but see *Handed over* for text alone on phones), lengths are checked and not believed, at most 256 MB (64 MB on phones), and a limit for the time. Reading what others have copied happens only in `read_clipboard` and `read_clipboard_as`. `clipboard_forms` shows nothing to the user on phones.

5. **Notifications with a number for each**: `Shell::show_notification`, `replace_notification`, `withdraw_notification`, and `Notice::Notification` with `Shown`, `Refused`, `Clicked`, `Action(place)` or `Closed`. All but the first are the last word for a number, and a number that is gone can come back with `replace_notification`.

   | | |
   | --- | --- |
   | Linux | `org.freedesktop.Notifications`, or the portal in a sandbox. Text that a server would read as markup is escaped. A click brings a token along with which `focus_window` may raise a window |
   | Windows | Toasts, through our own calls of the Windows Runtime on a thread that starts with the first one. The first one writes the name of the program into the registry of the user, because Windows shows none without it |
   | macOS, iOS | `UNUserNotificationCenter`, whose framework is loaded at the first one. On macOS a program outside of a bundle has `osascript`: no buttons, and nothing after `Shown`. A bundle in a temporary folder is refused without a question |
   | Android | `NotificationManager`. The manifest has to name `POST_NOTIFICATIONS` |

   The system asks for the permission at the first one and never before (macOS, iOS, Android 13 and later). `mosaic_rt` had messages without numbers already, see *For others*.

## How it was tested

On Ubuntu 24.04 in a container with 4 cores, while others compiled.

| | |
| --- | --- |
| The accent and the text size | From a portal that the tests play, in X11 and sway; from `gsettings` in GNOME 46 and 50.6 (with an accent color only there); from `kdeglobals` in KWin 5.27 and 6.6.6 |
| The real portals of KDE 5.27 and GTK 1.15, by hand | KDE's portal says the color and the font that we read from its files. The one of GTK gives `text-scaling-factor` and `gtk-enable-primary-paste` |
| What is selected | Both directions, long and short, with real clicks of the middle button: X11 with `xclip`, sway, GNOME 46 and 50.6, KWin 5.27 and 6.6.6 with `wl-copy --primary`. In GNOME and KDE also a click into a window that hasn't the keyboard yet |
| A program that doesn't ask for it | A server that the tests play sees that it never binds the protocol, also when it calls the two methods. In X11 nobody owns `PRIMARY` then. There is no other code that runs. The file is larger: `hello` built as in `tools/measure.py` has 902,176 bytes instead of 897,184, only for Wayland 630,464 instead of 626,384, only for X11 554,816 instead of 554,000 |

Points 3 and 5. Each test clicks as a user does, and looks at what the program hears.

| | |
| --- | --- |
| Sleep and the end, on Linux | The tests play logind, the session managers and the portal: sleep waits until the program has saved, and only the real services are believed. By hand: the real logind 255 (its list shows our inhibitor, suspending waits for it, switching off says `Ending`) and the real gnome-session 46 (logging out says `Ending`, the program saves, and its answer is accepted) |
| Sleep and the end, on Windows and macOS | Messages of the system that the tests send, and on Windows also the real Restart Manager of installers. On macOS the notices of the system and the event of a logout, both sent by the program itself |
| Notifications on Linux | GNOME 46 and 50.1, dunst 1.9 and 1.12, mako 1.8 and 1.10, and a portal that the tests play. In GNOME the click brings the window to the front, and buttons work. By hand: the notifications of Plasma 5.27, with click, button and withdrawing; and the real portal 1.18 with the part of GTK 1.15, with click, replacing and withdrawing, for a program that says that it is in a Flatpak |
| Notifications on Windows Server 2025 | Showing, replacing and withdrawing, with pictures, and a click in the list of the system. The user of these machines doesn't want to be disturbed, so no toast was on the screen, and nobody has clicked a button |
| Notifications on macOS 26 | A program in a bundle in `/Applications`, started as from the Finder: the question comes at the first one. Click, button, closing, replacing and withdrawing. Some that came soon after another one were not on the screen, only in the list, although the log of the system says otherwise; the test looks into the list then |
| Notifications on iOS 26 | The question comes at the first one. Click, button, replacing and withdrawing |
| A program that uses none of it | It connects to nothing and starts nothing (`nothing_happens_when_nobody_asks`). `hello` has 906,496 bytes instead of 902,176, and 934,608 when all of it was linked: the code stays out if nobody calls it. On Windows and macOS it has as many bytes as before, 363,008 and 579,120, on iOS and Android at most about 1,000 more |
| Notifications on Android 7 and 15 | Click, button, replacing, closing and withdrawing, in the real list of the system. On 15 the question comes at the first one, and another one that is withdrawn before the answer never comes |

Point 4. In each test another program pastes all forms of what the probe has copied, and the other way round, and the bytes are compared.

| | |
| --- | --- |
| X11, sway, GNOME, KDE | With `xclip`, `wl-copy` and `wl-paste`; GNOME 46 and KWin 5.27 here, GNOME 50.1 and KWin 6.6 on GitHub. In X11 also a program of ours that never answers, stops in the middle, never ends, or says nonsense, and `MULTIPLE`. GNOME keeps a picture after the program has ended. By hand with GTK 3 in X11: text, HTML, files, a picture of 1200 x 900 that is made later, and one of 1.9 MB from there |
| Windows Server 2025 | With .NET (`System.Windows.Forms.Clipboard`), and with calls of the system, also from a program that promises something and hangs. Tests of the functions give them broken pictures and lists of files. The answer comes after 30 s then, because Windows itself gives up, and meanwhile the window works |
| macOS 26 | With `NSPasteboard` in JavaScript of `osascript`, also a program that promises something and never gives it: the answer comes after 20 s. What is promised is made on the main thread, because the system asks there |
| iOS 26 | With `UIPasteboard` in the tests. Looking at the forms asks nobody, reading may ask the user (the tests press "Allow Paste" if it comes, and don't say whether it came). iOS asks for everything right after the copy, so nothing is made later there. A program that never gives what it has promised: the answer was none, but see *Handed over* |
| Android 7 and 15 | With `ClipboardManager` and `ContentResolver` in the tests: pictures without an end, that never come, or that are none. On Android 7 the system gives nobody the right to read what was copied, so the program gives it to all |
| Not used | `hello` has 929,440 bytes on Linux instead of 906,496: text alone goes through the same code, with its limits and with pieces in X11. On Windows it has 365,568 instead of 363,008, on Android 580,952 instead of 579,640, on macOS and iOS the same but for 20 bytes. Nothing of it runs |

| | |
| --- | --- |
| `cargo clippy -p mosaic_shell --all-targets --no-deps -- -D warnings` | Clean with the shared branch of 17:41 UTC, for Linux, Windows, macOS, iOS and Android. FreeBSD, 32-bit x86, only X11 and only Wayland were checked before that, with the one of 15:51 |
| `MOSAIC_ALL_TESTS=1 cargo test -p mosaic_shell` here | All pass: in two parts, because it takes more than ten minutes, with the shared branch of 15:51 and of 17:05. With the shared branch of 17:41 only `--lib`, `--test forms` and `--test android` ran again, and pass. The last merge changed only how tests say what they leave out |
| `cargo test -p mosaic_rt --lib`, `cargo test -p mosaic_bundle --lib` | All pass, 31 and 73, with the shared branch of 17:05 and 15:51. The other tests of `mosaic_rt` didn't run after point 4 |
| `cargo check -p mosaic_preview -p mosaic_tui -p mosaic_rt -p mosaic_bundle --all-targets` | Clean, with the shared branch of 17:41 |
| Left out on GitHub | `text_is_copied_in_kde` (no klipper there; it passes here), a display that goes away in KWin 6.6, and on Windows the Japanese input method in the first round and `compositions`, which is for Wine |

Nobody has tried: the clipboard with programs of Microsoft, Apple or Google, with a real phone, and on Windows 10; what a program on macOS older than 26 gets; a real session of GNOME 47 and later with its own portal, and Plasma 6 with its portal; notifications from a real Flatpak and with the portal of GNOME; a computer that really sleeps; a real logout in KDE, Xfce, Windows and macOS; `Closed` on iOS; a toast on the screen of Windows, and its buttons.

## Questions

None.

## For others

- `mosaic_rt` and the language don't use points 1, 2 and 4 yet. A text field that wants the middle button sets `Options::primary_selection`, writes when the button of the mouse is released or a key has changed the selection, and reads when the middle button goes down. Whoever does that has to decide how a program asks for it.
- Point 7 under "What is still missing" in `docs/design/additions.md` lets `font.*` follow the user's text size by itself. That doesn't fit the condition of the owner.
- `mosaic_rt` has a small commit of its own: programs with windows show notifications with `mosaic_shell` now, because its match over `Notice` had to know the new ones, and two ways to show one from the same program would ask for the permission twice. The operation of the language is the same. The old code, a tool of the system for each message, is left for programs in terminals.
- `mosaic_preview` has a small commit of its own, too: its `Options` take the rest from `Options::default()`, because they have a field more now.
- The language has no way yet to hear of sleep or the end, or to give a notification a button, or to replace one. Whoever adds it calls `Shell::watch_session` only for programs that ask for it.
- `mosaic_rt` has another small commit of its own: its match over `Notice` knows `ClipboardForms` and `ClipboardContent`, and does nothing with them, because the language has no way to ask for them yet.
- `mosaic_bundle` has a small commit of its own: `Notes.java` of the notifications was missing in what it compiles for Android, and `Clipboard.java` is new there. `every_java_file_of_mosaic_is_compiled` there finds such gaps, so run it after a new Java file.
- Whoever gives the language the clipboard in several forms: an Android app needs the `<provider>` in its manifest that the README of the crate shows. `mosaic_bundle` writes none yet, because with one Android runs a part of the program at each start, also for programs that don't need it.
- An Android app that shows notifications names `POST_NOTIFICATIONS` in its manifest. `mosaic_bundle` can write it already (`Permission::Notifications`).

## To go on

- **The condition**: the owner said yes "if requested by the programmer of course". So a program that uses none of this pays nothing (no code that runs, connection, thread or wake-up), and nobody is asked for a permission before the first notification.
- **The clipboard, where to look**: `src/clipboard.rs` has what a program sees. Behind it are `src/unix/forms.rs` and `exchange.rs` for Linux, `forms.rs` in `src/windows`, `src/apple/macos`, `src/apple/ios` and `src/android`, `src/apple/types.rs` for the names of types, and `Clipboard.java`.
- **What systems do differently**: GNOME turns the order of the forms around. On Apple's systems a type of a program gets a made-up name that has to conform to `public.data`, or programs in Swift don't find it. On macOS the system takes the second and later files from a program only when somebody asks. Android 7 can only make its clipboard manager on the main thread. libX11 1.8.7 loses answers after `XGetAtomNames` with an unknown atom, so names are asked for one by one.
- **Why an option, and not at the first use**: Mutter doesn't tell a program that connects late what is selected, so the first paste would be empty. sway and KWin do. The same may hold for other protocols.
- **Seen once, and not understood**: `mouse` in `tests/x11.rs` got no first frame within 20 s after its window was open. In about 2,500 more starts, most with a new Xvfb each and up to eight at the same time, it never happened again. Nothing of this work runs between the window and its first frame there.
- **Seen once, and not understood, too**: in `testDialogs` on the simulator of an iPad, the window stayed black for 6 s after its first frame was drawn (run 51787847254). Nothing of points 3 and 5 runs there.
- **Tests that needed more than one try on GitHub's machines**: the notifications on the iPad, where a long press doesn't always open the buttons (the test pulls it down then, and says "skipped" if that doesn't help either; in the last run it wasn't needed), and on Android 7, whose list sometimes shuts again while it opens.
- **Testing**: `cargo test --test …` doesn't build `examples/probe.rs`, so build that first (`cargo build -p mosaic_shell --example probe`). `gh api -X POST repos/jay3332/mosaic/actions/workflows/shell.yml/dispatches -f ref=local/desktops-2` runs the tests on Linux, macOS, Windows, iPhone, iPad and Android.
