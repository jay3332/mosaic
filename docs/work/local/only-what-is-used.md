# Packages have only what the program uses

Status: working
Updated: 2026-12-30 08:25 UTC
Paths: `crates/mosaic_secrets/src/system/apple.rs`, `crates/mosaic_rt/src/services/apple.rs`, `crates/mosaic_c/src/whole/library.rs`, `crates/mosaic_cli/tests/examples/only_used.py`, `.github/workflows/shell.yml`

## What reaches a package without being used

*Read* means from the source, on `fa5c6beb5`. *Seen* means in a package: only `counter` for Linux and Windows, both made on a Mac at `89e4d6984`, before `secrets`, `location`, `speech` and `gamepad` were there. No run has kept a package for a Mac or a phone, so `only_used.py` makes some in `shell.yml`.

| Service | macOS and iOS | Android | Linux | Windows |
| --- | --- | --- | --- | --- |
| `secrets` | **the framework `Security`** (read) | nothing | nothing | not known yet, see below |
| `notifications` | **the framework `UserNotifications`** (read) | **`Notes`, and a part of `Services`** (read). The permission and the receiver only with `notifications` in `mosaic.toml` | names on the bus (seen) | names of toasts (seen) |
| `location` | nothing: Core Location is loaded late | **`Position` with `LocationManager`** (read). The permission only with the service or a `location_reason` | nothing | not known yet |
| `speech` | nothing: loaded late | **a part of `Services` with `TextToSpeech`** (read). `<queries>` only with the service | nothing | not known yet |
| `gamepad` | nothing: loaded late | **`Gamepads` with `InputManager` and `Vibrator`** (read) | nothing | not known yet |
| sound, on its way | nothing: a feature of its own on `local/sound` | **`Media`** (read), already now, though nothing can call it. The service in the manifest only when it is used | nothing | nothing |
| `http`, sockets | nothing | **a part of `Services` with `HttpURLConnection`** (read). `INTERNET` only when it is used | nothing (seen) | **`winhttp.dll` with 22 functions** (seen) |
| `haptics` | nothing | one method of the activity. It needs no permission | nothing | nothing |
| pictures and files | nothing of the photo library | `Files`, which also opens files that the system gives to the program, and takes what is dropped | the portal for files (seen) | dialogs |
| `clipboard` | always there: text fields need it | `Clipboard`, always there. The provider only with `write_picture` | always there | always there |

- *Nothing* for macOS and iOS is what the source says: the code hangs on a function that only a program with the service calls, and `-dead_strip` leaves it out. The run has to confirm it.
- **Keys of `Info.plist` and permissions are right already.** `uses.rs` finds what is used. A reason in the `app` counts without the service, too, on purpose: for a function in Swift or Java (`docs/design/asks-the-system.md`).
- **`PrivacyInfo.xcprivacy`** is in every project for iOS, always with one entry: times of files, reasons `C617.1` and `3B52.1`. Nothing else of Apple's list is called in the source of this branch. `local/sound` calls `mach_absolute_time`, which is on the list (see *For others*).
- **Windows:** `counter` has the code for requests and sockets, and that for Linux doesn't. So the linker of MinGW seems to leave out less. That is a guess from one program, and says nothing about programs that are made on Windows.

## Done

- `Security` and `UserNotifications` are loaded with the first question, as the other three were already, and are off the linker's list. So no feature is needed on Apple systems. **Not compiled yet.**
- `only_used.py` builds a program with a text and 13 with one service each, and looks for the names. `shell.yml` runs it by hand for `linux`, `apple` and `phones`; with `look=true` it only writes down what is there.

## The plan

1. **Android:** `Services.java` is split into files for requests, messages and the voice. The activity doesn't name `Notes`, `Position`, `Gamepads` and `Media` any more: whoever is there tells it that they want to hear of answers and intents. A package gets the files for what `uses.rs` finds. That is a list in `mosaic_bundle` and no feature of the library. `Files` and `Clipboard` stay.
2. **Windows from another system:** first the numbers.
3. **Linux and Windows** otherwise stay as they are: no store asks about these names.
4. No new features of `mosaic_rt`, so there are no new sets that have to compile.

## How it was tested

- The 14 programs of `only_used.py` have no problems in `mosaic check`.
- *Shell* 52710176764 (`apple`, only looking) is made of a commit from before the change, for the sizes before.

## Not confirmed

- Everything for a Mac, iPhone and Android, until the runs are through. All sizes.

## Questions

- May development builds for Android keep all classes? Then they don't change when a service is added.

## For others

- `local/sound`: `mosaic_media/src/output/apple.rs` calls `mach_absolute_time`. Apple wants a reason for it in `PrivacyInfo.xcprivacy` (system boot time), and `privacy()` in `mosaic_bundle/src/macos/ios.rs` has only the times of files.
