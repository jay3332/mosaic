# What a program can ask the system for

Status: working
Updated: 2026-12-25 12:45 UTC
Paths: `crates/mosaic_shell`, `crates/mosaic_tui/src/app.rs` where it has an `Appearance`, `.github/workflows/shell.yml`, a small commit in `crates/mosaic_rt` (see *For others*), and this report

The answer of the board to `local/desktops`, in its order: `accent` and `text_scale` in `Appearance`; the primary selection; `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Each on all systems, or with nothing to do where a system has none. Jay: yes, "if requested by the programmer of course".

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

5. **Notifications with a number for each**: `Shell::show_notification`, `replace_notification`, `withdraw_notification`, and `Notice::Notification` with `Shown`, `Refused`, `Clicked`, `Action(place)` or `Closed`. All but the first are the last word for a number, and a number that is gone can come back with `replace_notification`.

   | | |
   | --- | --- |
   | Linux | `org.freedesktop.Notifications`, or the portal in a sandbox. Text that a server would read as markup is escaped. A click brings a token along with which `focus_window` may raise a window |
   | Windows | Toasts, through our own calls of the Windows Runtime on a thread that starts with the first one. The first one writes the name of the program into the registry of the user, because Windows shows none without it |
   | macOS, iOS | `UNUserNotificationCenter`, whose framework is loaded at the first one. On macOS a program outside of a bundle has `osascript`: no buttons, and nothing after `Shown` |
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

| `cargo clippy -p mosaic_shell --all-targets --no-deps -- -D warnings` | Clean, also with four other sets of features, and for Windows, macOS, iOS, Android, FreeBSD and 32-bit x86 |
| `MOSAIC_ALL_TESTS=1 cargo test -p mosaic_shell` here, with a load of 8 to 24 | All but **three** passed the first time: two tests looked at things in one order only and are corrected (`places_are_those_of_gnome`, and the new one in `rare`). The third is under *To go on* |
| GitHub's `Windows and input`, run 51776613669, on `18b88608` | All pass: Ubuntu 26.04 with GNOME 50.1 and KWin 6.6.4, macOS, Windows, iPhone, iPad, Android 24 and 35. On Linux two parts are skipped, as before: klipper isn't installed there, and KWin as a window can't turn off a display. After that commit only documentation, tests, and an `allow` for Android changed, and the shared branch of 11:35 UTC came in |
| `cargo check -p mosaic_rt -p mosaic_preview -p mosaic_tui` with the shared branch of 11:35 UTC | Compiles |

Nobody has tried: a real session of GNOME 47 and later with its own portal, and Plasma 6 with its portal.

## Questions

None.

## For others

- `mosaic_rt` and the language don't use any of this yet. A text field that wants the middle button sets `Options::primary_selection`, writes when the button of the mouse is released or a key has changed the selection, and reads when the middle button goes down. Whoever does that has to decide how a program asks for it.
- Point 7 under "What is still missing" in `docs/design/additions.md` lets `font.*` follow the user's text size by itself. That doesn't fit Jay's condition.

## To go on

- **The condition**: Jay said yes "if requested by the programmer of course". So a program that uses none of this pays nothing (no code, connection, thread or wake-up), and nobody is asked for a permission before the first notification.
- **Finished**: points 1 and 2.
- **Next**, in the order of the board: `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Nothing of them is begun.
- **For the clipboard with types**: both places have one kind of object now, `Board`, in `src/unix/wayland/board.rs` and `src/unix/x11/data.rs`. What we offer is one text in it (`Copy::text`, `Board::text`), and the names of the types are `TEXT` in the first and `answer` in the second.
- **Why an option, and not at the first use**: Mutter doesn't tell a program that connects late what is selected, so the first paste would be empty. sway and KWin do. The same may hold for other protocols.
- **Seen once, and not understood**: `mouse` in `tests/x11.rs` got no first frame within 20 s after its window was open. In about 2,500 more starts, most with a new Xvfb each and up to eight at the same time, it never happened again. Nothing of this work runs between the window and its first frame there.
- **When all is done**: the sizes in `crates/mosaic_shell/README.md` are older than this work.
- **Testing**: `cargo test --test …` doesn't build `examples/probe.rs`, so build that first (`cargo build -p mosaic_shell --example probe`). `gh api -X POST repos/jay3332/mosaic/actions/workflows/shell.yml/dispatches -f ref=local/desktops-2` runs the tests on Linux, macOS, Windows, iPhone, iPad and Android.
